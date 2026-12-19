//! Finding fonts by name and keeping the ones in use loaded.
//!
//! The font folders are scanned once, reading only each file's name and
//! OS/2 tables; a font's file is loaded the first time text uses it.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub struct Font {
    pub face: rustybuzz::Face<'static>,
    pub upem: f32,
    /// Above and below the baseline, as fractions of the size.
    pub ascent: f32,
    pub descent: f32,
    pub gap: f32,
    pub name: String,
}

impl Font {
    pub fn has(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }
}

#[derive(Clone, Debug)]
struct FaceInfo {
    path: PathBuf,
    index: u32,
    /// Lower-cased family names in every language the font gives.
    names: Vec<String>,
    /// The name to show in menus, as the font writes it (Korean when it has one).
    display: String,
    /// Has Hangul syllables (OS/2 Unicode range bit 56) or a Korean name.
    hangul: bool,
    class: FontClass,
    bold: bool,
    italic: bool,
    /// In the Windows font folder, so whoever gets a document most likely
    /// has it too; fonts that came with this program or that the user put
    /// in their own folder are the ones worth embedding.
    common: bool,
}

/// A face of a family, to embed in a document.
#[derive(Clone, Debug)]
pub struct FaceFile {
    pub path: PathBuf,
    pub index: u32,
    pub bold: bool,
    pub italic: bool,
}

/// A loaded font plus what has to be faked because the family has no such style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontRef {
    pub id: usize,
    pub fake_bold: bool,
    pub fake_italic: bool,
}

pub struct FontDb {
    faces: Vec<FaceInfo>,
    loaded: HashMap<(PathBuf, u32), usize>,
    pub fonts: Vec<Font>,
    cache: HashMap<(String, bool, bool), Option<FontRef>>,
    fallbacks: Vec<usize>,
}

/// Fonts HWP and Word documents often name that Windows does not have,
/// with what to draw them with instead.
const ALIASES: &[(&str, &[&str])] = &[
    ("함초롬바탕", &["나눔명조", "바탕", "noto serif kr"]),
    ("함초롬돋움", &["나눔고딕", "맑은 고딕", "noto sans kr"]),
    ("한컴바탕", &["나눔명조", "바탕"]),
    ("한컴돋움", &["나눔고딕", "맑은 고딕"]),
    ("새바탕", &["바탕", "나눔명조"]),
    ("새돋움", &["돋움", "나눔고딕"]),
    ("새굴림", &["굴림", "나눔고딕"]),
    ("신명조", &["나눔명조", "바탕"]),
    ("중고딕", &["나눔고딕", "돋움"]),
    ("hy신명조", &["나눔명조", "바탕"]),
    ("hy견명조", &["나눔명조", "바탕"]),
    ("hy중고딕", &["나눔고딕", "돋움"]),
    ("hy견고딕", &["나눔고딕", "맑은 고딕"]),
    ("hy헤드라인m", &["검은고딕", "black han sans", "나눔고딕"]),
    ("휴먼명조", &["나눔명조", "바탕"]),
    ("휴먼고딕", &["나눔고딕", "맑은 고딕"]),
    ("나눔바른고딕", &["나눔고딕"]),
    ("본고딕", &["noto sans kr"]),
    ("본명조", &["noto serif kr"]),
    ("source han sans kr", &["noto sans kr"]),
    ("source han serif kr", &["noto serif kr"]),
    ("바탕", &["나눔명조", "noto serif kr"]),
    ("바탕체", &["나눔명조", "바탕"]),
    ("돋움", &["나눔고딕", "맑은 고딕"]),
    ("돋움체", &["나눔고딕코딩", "돋움"]),
    ("굴림", &["나눔고딕", "맑은 고딕"]),
    ("굴림체", &["나눔고딕코딩", "굴림"]),
    ("궁서", &["나눔명조"]),
    ("맑은 고딕", &["나눔고딕", "noto sans kr"]),
    ("batang", &["바탕", "나눔명조"]),
    ("dotum", &["돋움", "나눔고딕"]),
    ("gulim", &["굴림", "나눔고딕"]),
    ("malgun gothic", &["맑은 고딕", "나눔고딕"]),
    // Metric-compatible stand-ins: lines break where Word breaks them.
    ("calibri", &["carlito", "arial"]),
    ("cambria", &["caladea", "times new roman"]),
    ("times new roman", &["tinos"]),
    ("courier new", &["cousine"]),
    ("arial", &["arimo", "liberation sans", "맑은 고딕"]),
    ("helvetica", &["arial", "arimo"]),
    ("times", &["times new roman", "tinos"]),
    ("courier", &["courier new", "cousine"]),
];

const FALLBACK: &[&str] = &["맑은 고딕", "malgun gothic", "나눔고딕", "noto sans kr", "segoe ui", "segoe ui symbol", "arial", "gulim", "굴림", "nirmala ui", "segoe ui emoji"];

impl FontDb {
    pub fn system() -> FontDb {
        let mut dirs = Vec::new();
        // The fonts that come with the program: next to the exe when
        // installed, third_party in the source tree when run from cargo.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                dirs.push(d.join("fonts"));
            }
        }
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("third_party").join("fonts"));
        // 뚝딱체 and its italic, kept in the repository (packaged into the
        // same fonts folder next to the exe).
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("fonts"));
        if let Some(w) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(w).join("Fonts"));
        } else {
            dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join(r"Microsoft\Windows\Fonts"));
        }
        if let Some(a) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(a).join("ttukttak-doc").join("fonts"));
        }
        for d in ["/usr/share/fonts", "/System/Library/Fonts", "/Library/Fonts"] {
            dirs.push(PathBuf::from(d));
        }
        let windows = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"));
        let mut faces = Vec::new();
        for d in dirs {
            let from = faces.len();
            scan_dir(&d, &mut faces, 0);
            if d == windows {
                for f in &mut faces[from..] {
                    f.common = true;
                }
            }
        }
        let mut db = FontDb { faces, loaded: HashMap::new(), fonts: Vec::new(), cache: HashMap::new(), fallbacks: Vec::new() };
        for name in FALLBACK {
            if let Some(r) = db.find_exact(name, false, false) {
                if !db.fallbacks.contains(&r.id) {
                    db.fallbacks.push(r.id);
                }
            }
        }
        db
    }

    /// The file and face index of a regular face of `name`.
    pub fn file_of(&self, name: &str) -> Option<(PathBuf, u32)> {
        let n = name.trim().to_lowercase();
        let f = self.faces.iter().filter(|f| f.names.contains(&n)).min_by_key(|f| f.bold as u8 + f.italic as u8)?;
        Some((f.path.clone(), f.index))
    }

    /// The faces of `name` that are not Windows' own, so a document using
    /// them should carry them: regular, bold, italic and bold italic, each
    /// once. Empty when the family is a Windows font or not here at all.
    pub fn faces_to_embed(&self, name: &str) -> Vec<FaceFile> {
        let n = name.trim().to_lowercase();
        let all: Vec<&FaceInfo> = self.faces.iter().filter(|f| f.names.contains(&n)).collect();
        if all.is_empty() || all.iter().any(|f| f.common) {
            return Vec::new();
        }
        let mut out: Vec<FaceFile> = Vec::new();
        for f in all {
            if !out.iter().any(|o| o.bold == f.bold && o.italic == f.italic) {
                out.push(FaceFile { path: f.path.clone(), index: f.index, bold: f.bold, italic: f.italic });
            }
        }
        out
    }

    pub fn has_family(&self, name: &str) -> bool {
        let n = name.trim().to_lowercase();
        self.faces.iter().any(|f| f.names.contains(&n))
    }

    /// Family names for a font menu, sorted (Korean names first), as the fonts write them.
    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for f in &self.faces {
            if !v.iter().any(|n| n.eq_ignore_ascii_case(&f.display)) {
                v.push(f.display.clone());
            }
        }
        let korean = |n: &String| n.chars().any(|c| crate::shared::lib::script::Script::of(c) == crate::shared::lib::script::Script::Hangul);
        v.sort_by(|a, b| korean(b).cmp(&korean(a)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())));
        v
    }

    /// Whether the family shown as `display` has Hangul, and its kind.
    pub fn meta(&self, display: &str) -> (bool, FontClass) {
        let mut faces = self.faces.iter().filter(|f| f.display == display);
        let first = faces.next();
        let hangul = first.is_some_and(|f| f.hangul) || faces.any(|f| f.hangul);
        (hangul, first.map(|f| f.class).unwrap_or(FontClass::Sans))
    }

    /// Every name (any language, lower case) of the family shown as `display`, for searching.
    pub fn all_names(&self, display: &str) -> Vec<String> {
        let mut v = Vec::new();
        for f in self.faces.iter().filter(|f| f.display == display) {
            for n in &f.names {
                if !v.contains(n) {
                    v.push(n.clone());
                }
            }
        }
        v
    }

    /// The font for `name` with the wanted style, through aliases and finally
    /// the fallback list, so it always gives something if any font exists.
    pub fn get(&mut self, name: &str, bold: bool, italic: bool) -> Option<FontRef> {
        let key = (name.trim().to_lowercase(), bold, italic);
        if let Some(r) = self.cache.get(&key) {
            return *r;
        }
        let mut r = self.find_exact(&key.0, bold, italic);
        if r.is_none() {
            if let Some((_, alts)) = ALIASES.iter().find(|(n, _)| *n == key.0) {
                for a in alts.iter() {
                    r = self.find_exact(a, bold, italic);
                    if r.is_some() {
                        break;
                    }
                }
            }
        }
        if r.is_none() {
            // A name with a weight word on it, like "HY헤드라인M": try the
            // usual Korean stand-ins by look.
            let serif = ["명조", "바탕", "serif", "times", "batang", "myeongjo"].iter().any(|w| key.0.contains(w));
            let alts: &[&str] = if serif { &["바탕", "batang", "times new roman"] } else { &["맑은 고딕", "malgun gothic", "arial"] };
            for a in alts {
                r = self.find_exact(a, bold, italic);
                if r.is_some() {
                    break;
                }
            }
        }
        if r.is_none() {
            r = self.fallbacks.first().map(|&id| FontRef { id, fake_bold: bold, fake_italic: italic });
        }
        self.cache.insert(key, r);
        r
    }

    fn find_exact(&mut self, name: &str, bold: bool, italic: bool) -> Option<FontRef> {
        let name = name.to_lowercase();
        let cands: Vec<usize> = (0..self.faces.len()).filter(|&i| self.faces[i].names.contains(&name)).collect();
        if cands.is_empty() {
            return None;
        }
        let score = |f: &FaceInfo| (f.bold == bold) as i32 * 2 + (f.italic == italic) as i32;
        let best = *cands.iter().max_by_key(|&&i| (score(&self.faces[i]), -(i as i32)))?;
        let f = self.faces[best].clone();
        let id = self.load(&f)?;
        Some(FontRef { id, fake_bold: bold && !f.bold, fake_italic: italic && !f.italic })
    }

    fn load(&mut self, f: &FaceInfo) -> Option<usize> {
        if let Some(&id) = self.loaded.get(&(f.path.clone(), f.index)) {
            return Some(id);
        }
        let data = std::fs::read(&f.path).ok()?;
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        let face = rustybuzz::Face::from_slice(data, f.index)?;
        let upem = face.units_per_em() as f32;
        let (mut asc, mut desc, mut gap) = (face.ascender() as f32, -(face.descender() as f32), face.line_gap() as f32);
        if let Some(os2) = face.tables().os2 {
            let (wa, wd) = (os2.windows_ascender() as f32, os2.windows_descender() as f32);
            if wa > 0.0 {
                asc = wa;
                desc = wd.abs();
                gap = 0.0;
            }
        }
        let name = f.names.first().cloned().unwrap_or_default();
        self.fonts.push(Font { face, upem, ascent: asc / upem, descent: desc / upem, gap: gap / upem, name });
        let id = self.fonts.len() - 1;
        self.loaded.insert((f.path.clone(), f.index), id);
        Some(id)
    }

    /// A loaded font that has `c`, preferring `first`.
    pub fn for_char(&mut self, first: usize, c: char) -> usize {
        if self.fonts[first].has(c) || c.is_control() || c == ' ' {
            return first;
        }
        for &f in &self.fallbacks {
            if self.fonts[f].has(c) {
                return f;
            }
        }
        first
    }
}

fn scan_dir(dir: &Path, out: &mut Vec<FaceInfo>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 3 {
                scan_dir(&p, out, depth + 1);
            }
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc") {
            let _ = scan_file(&p, out);
        }
    }
}

fn be16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map(|s| u16::from_be_bytes([s[0], s[1]])).unwrap_or(0)
}
fn be32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]])).unwrap_or(0)
}

fn read_at(f: &mut File, off: u64, len: usize) -> std::io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut v = vec![0; len];
    f.read_exact(&mut v)?;
    Ok(v)
}

fn scan_file(p: &Path, out: &mut Vec<FaceInfo>) -> std::io::Result<()> {
    let mut f = File::open(p)?;
    let head = read_at(&mut f, 0, 12)?;
    let offsets: Vec<u32> = if &head[0..4] == b"ttcf" {
        let n = be32(&head, 8).min(64) as usize;
        let v = read_at(&mut f, 12, n * 4)?;
        (0..n).map(|i| be32(&v, i * 4)).collect()
    } else {
        vec![0]
    };
    for (index, off) in offsets.into_iter().enumerate() {
        let h = read_at(&mut f, off as u64, 12)?;
        let n = be16(&h, 4) as usize;
        let dir = read_at(&mut f, off as u64 + 12, n * 16)?;
        let (mut name, mut os2) = (None, None);
        for i in 0..n {
            let r = &dir[i * 16..i * 16 + 16];
            let (o, l) = (be32(r, 8) as u64, be32(r, 12) as usize);
            match &r[0..4] {
                b"name" => name = Some((o, l)),
                b"OS/2" => os2 = Some((o, l)),
                _ => {}
            }
        }
        let Some((no, nl)) = name else { continue };
        let nt = read_at(&mut f, no, nl.min(1 << 20))?;
        let (mut names, mut sub) = (Vec::new(), String::new());
        let (mut hangul, mut typo, mut fam) = (None, None, None);
        let count = be16(&nt, 2) as usize;
        let store = be16(&nt, 4) as usize;
        for i in 0..count {
            let r = 6 + i * 12;
            let (plat, _enc, lang, id) = (be16(&nt, r), be16(&nt, r + 2), be16(&nt, r + 4), be16(&nt, r + 6));
            let (len, o) = (be16(&nt, r + 8) as usize, be16(&nt, r + 10) as usize);
            if !(plat == 3 || plat == 0) {
                continue;
            }
            let Some(raw) = nt.get(store + o..store + o + len) else { continue };
            let u: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            let s = String::from_utf16_lossy(&u);
            match id {
                1 | 16 => {
                    let o = s.trim().to_string();
                    if o.is_empty() {
                    } else if o.chars().any(|c| crate::shared::lib::script::Script::of(c) == crate::shared::lib::script::Script::Hangul) {
                        hangul.get_or_insert(o.clone());
                    } else if id == 16 {
                        typo.get_or_insert(o.clone());
                    } else {
                        fam.get_or_insert(o.clone());
                    }
                    let s = s.trim().to_lowercase();
                    if !s.is_empty() && !names.contains(&s) {
                        names.push(s);
                    }
                }
                2 if lang == 0x409 || sub.is_empty() => sub = s.to_lowercase(),
                _ => {}
            }
        }
        let (mut bold, mut italic) = (sub.contains("bold"), sub.contains("italic") || sub.contains("oblique"));
        let (mut has_hangul, mut panose) = (hangul.is_some(), [0u8; 10]);
        if let Some((oo, ol)) = os2 {
            if let Ok(t) = read_at(&mut f, oo, ol.min(100)) {
                if t.len() >= 58 {
                    panose.copy_from_slice(&t[32..42]);
                    has_hangul |= be32(&t, 46) & (1 << 24) != 0;
                }
                let weight = be16(&t, 4);
                let sel = be16(&t, 62);
                bold = sel & 0x20 != 0 || weight >= 600;
                italic = sel & 0x01 != 0;
            }
        }
        if !names.is_empty() {
            let display = hangul.or(typo).or(fam).unwrap_or_else(|| names[0].clone());
            let class = classify(&names, &panose);
            out.push(FaceInfo { path: p.to_path_buf(), index: index as u32, names, display, hangul: has_hangul, class, bold, italic, common: false });
        }
    }
    Ok(())
}

/// A rough kind of typeface, for sorting the font window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontClass {
    Sans,
    Serif,
    Mono,
    Fancy,
}

/// From the names first (Korean fonts rarely fill in PANOSE), then PANOSE.
fn classify(names: &[String], panose: &[u8; 10]) -> FontClass {
    let has = |words: &[&str]| names.iter().any(|n| words.iter().any(|w| n.contains(w)));
    if has(&["coding", "mono", "cousine", "courier", "consol", "fixed"]) || panose[3] == 9 || names.iter().any(|n| n.ends_with('체') && n.chars().count() <= 4) {
        return FontClass::Mono;
    }
    if has(&["손글씨", "펜", "nanum pen", "brush", "script", "hand", "궁서", "gungsuh", "black han", "검은고딕", "do hyeon", "도현", "jua", "주아", "poster", "headline", "헤드라인", "그래픽", "엽서", "symbol", "wingding", "webding", "emoji"]) || matches!(panose[0], 3..=5) {
        return FontClass::Fancy;
    }
    if has(&["명조", "바탕", "batang", "myeongjo", "times", "tinos", "caladea", "cambria", "georgia", "garamond", "book", "century", "palatino", "constantia", "sylfaen"]) || (has(&["serif"]) && !has(&["sans"])) || (panose[0] == 2 && (2..=10).contains(&panose[1])) {
        return FontClass::Serif;
    }
    FontClass::Sans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_korean_fonts_by_either_name() {
        let mut db = FontDb::system();
        if !db.has_family("맑은 고딕") {
            return; // not Windows
        }
        let a = db.get("맑은 고딕", false, false).unwrap();
        let b = db.get("Malgun Gothic", false, false).unwrap();
        assert_eq!(a.id, b.id);
        let bold = db.get("맑은 고딕", true, false).unwrap();
        assert_ne!(bold.id, a.id);
        assert!(!bold.fake_bold);
        // Not installed: the fonts that come with the program stand in.
        let h = db.get("함초롬바탕", false, false).unwrap();
        if db.has_family("나눔명조") {
            let n = db.get("나눔명조", false, false).unwrap();
            assert_eq!(h.id, n.id);
        }
        assert!(db.get("없는글꼴", false, false).is_some());
        let f = &db.fonts[a.id];
        assert!(f.has('가') && f.ascent > 0.5);
    }

    /// 뚝딱체 is there by either name, and italic text gets its own italic
    /// face instead of a slanted copy of the upright one.
    #[test]
    fn ttukttak_has_a_real_italic() {
        let mut db = FontDb::system();
        assert!(db.families().iter().any(|n| n == "뚝딱체"));
        let up = db.get("뚝딱체", false, false).unwrap();
        assert_eq!(up.id, db.get("Ttukttak", false, false).unwrap().id);
        let it = db.get("뚝딱체", false, true).unwrap();
        assert_ne!(it.id, up.id);
        assert!(!it.fake_italic && !up.fake_bold);
        let bi = db.get("뚝딱체", true, true).unwrap();
        assert_eq!((bi.id, bi.fake_bold, bi.fake_italic), (it.id, false, false));
        assert!(db.fonts[it.id].has('똠'));
    }
}
