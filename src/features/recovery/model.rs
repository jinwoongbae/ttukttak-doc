//! Autosave for recovery: while a document has unsaved changes, a copy is
//! written every so often to `%APPDATA%\ttukttak-doc\recovery`. A clean exit
//! removes the copies; copies left behind by a crash are offered back at
//! the next start.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::entities::document::model::Document;

/// How often unsaved documents are copied.
pub const EVERY: Duration = Duration::from_secs(30);
/// Copies not touched for this long belong to no running program.
const STALE: Duration = Duration::from_secs(90);

pub fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("ttukttak-doc").join("recovery"))
}

/// A number for this run of the program, so runs side by side keep apart.
pub fn session() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn copy_path(session: u64, uid: u64) -> Option<PathBuf> {
    Some(dir()?.join(format!("{session}-{uid}.hwpx")))
}

/// Writes a copy of `doc` (and where it came from, if anywhere).
pub fn write(doc: &Document, session: u64, uid: u64) -> Result<(), String> {
    let p = copy_path(session, uid).ok_or("no folder for recovery copies")?;
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::entities::document::api::save(doc, &p)?;
    let from = doc.path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::write(p.with_extension("from"), from).map_err(|e| e.to_string())
}

pub fn remove(session: u64, uid: u64) {
    if let Some(p) = copy_path(session, uid) {
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("from"));
    }
}

/// Removes every copy this run made.
pub fn remove_session(session: u64) {
    let Some(d) = dir() else { return };
    let Ok(rd) = std::fs::read_dir(&d) else { return };
    let prefix = format!("{session}-");
    for e in rd.flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Copies left by runs that ended without cleaning up: the copy and the
/// file it was a copy of (none for a new document).
pub fn leftovers() -> Vec<(PathBuf, Option<PathBuf>)> {
    let Some(d) = dir() else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(&d) else { return Vec::new() };
    let now = SystemTime::now();
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "hwpx") {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age > STALE);
        if !old {
            continue;
        }
        let from = std::fs::read_to_string(p.with_extension("from")).ok().filter(|s| !s.is_empty()).map(PathBuf::from);
        out.push((p, from));
    }
    out.sort();
    out
}

/// Removes one leftover copy.
pub fn discard(p: &Path) {
    let _ = std::fs::remove_file(p);
    let _ = std::fs::remove_file(p.with_extension("from"));
}

/// This run's recovery copies: its number, when they were last written, and
/// the copies an earlier run left behind (to offer back). Dropping it at a
/// clean end removes this run's copies.
pub struct Recovery {
    session: u64,
    last: Instant,
    pub leftovers: Vec<(PathBuf, Option<PathBuf>)>,
}

impl Recovery {
    pub fn start() -> Recovery {
        Recovery { session: session(), last: Instant::now(), leftovers: leftovers() }
    }

    /// Every so often: a copy of each document with unsaved edits, none for
    /// the others. `docs` are (document, has unsaved edits, tab id).
    pub fn tick<'a>(&mut self, docs: impl IntoIterator<Item = (&'a Document, bool, u64)>) {
        if self.last.elapsed() < EVERY {
            return;
        }
        self.last = Instant::now();
        for (doc, dirty, uid) in docs {
            if dirty {
                let _ = write(doc, self.session, uid);
            } else {
                remove(self.session, uid);
            }
        }
    }

    /// The tab `uid` was saved or closed: its copy is not needed.
    pub fn forget(&self, uid: u64) {
        remove(self.session, uid);
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        // A clean end: this run's recovery copies are not needed.
        remove_session(self.session);
    }
}
