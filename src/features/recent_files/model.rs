//! 최근 문서: files opened or saved lately, newest first, kept between runs.

use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct RecentFiles {
    list: Vec<PathBuf>,
}

impl RecentFiles {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> RecentFiles {
        let list = storage.and_then(|st| st.get_string("recent_files")).map(|v| v.split('\u{1f}').filter(|x| !x.is_empty()).map(PathBuf::from).collect()).unwrap_or_default();
        RecentFiles { list }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("recent_files", self.list.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\u{1f}"));
    }

    /// `p` was opened or saved: first in the list (at most 12).
    pub fn remember(&mut self, p: &Path) {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let p = PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        self.list.retain(|q| q != &p);
        self.list.insert(0, p);
        self.list.truncate(12);
    }

    /// The ones still there.
    pub fn existing(&self) -> Vec<PathBuf> {
        self.list.iter().filter(|p| p.exists()).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_twins() {
        let mut r = RecentFiles::default();
        for n in ["가.hwpx", "나.docx", "가.hwpx"] {
            r.remember(Path::new(n));
        }
        let names: Vec<String> = r.list.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["가.hwpx", "나.docx"]);
        for i in 0..20 {
            r.remember(Path::new(&format!("{i}.hwpx")));
        }
        assert_eq!(r.list.len(), 12);
    }
}
