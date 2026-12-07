//! Where a document and the files it uses are read from.
//!
//! A document names its components by path, relative to itself, and every
//! document starts from the prelude. On a desktop those are files on disk,
//! which is [`Disk`]. A browser has no disk, so a page hands the document
//! every file it needs up front, as a [`Bundle`].

use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// The prelude as it was when this crate was built.
///
/// `uilib/` in this crate is a link to the repository's, which cargo follows
/// when it packages the crate, so a published crate carries the prelude too.
///
/// What a [`Bundle`] starts from. [`Disk`] reads the prelude from its file
/// instead, so that an edit to it is seen without a rebuild.
pub const PRELUDE: &str = include_str!("../uilib/prelude.fui");

/// A set of files a document can be read from.
pub trait Files {
    /// What names the same file as `path`, however `path` was written.
    ///
    /// Two `use`s are one module when their keys are equal, and a cycle is
    /// found by comparing keys. An error means there is no such file.
    fn key(&self, path: &Path) -> io::Result<PathBuf>;

    /// The text of the file at `path`.
    fn read(&self, path: &Path) -> io::Result<String>;

    /// When the file at `path` last changed, for a host deciding whether to
    /// reload. `None` where that cannot be known, which compares equal to
    /// itself, so a file that never says is never reloaded.
    fn modified(&self, path: &Path) -> Option<SystemTime>;

    /// Whether a file can change after it is read, which is whether a host
    /// has any reason to look.
    fn can_change(&self) -> bool;

    /// Where the prelude is in these files.
    fn prelude(&self) -> PathBuf;
}

/// The file system, with the prelude where [`prelude_path`] says it is.
pub struct Disk;

impl Files for Disk {
    fn key(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    fn read(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn modified(&self, path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    fn can_change(&self) -> bool {
        true
    }

    fn prelude(&self) -> PathBuf {
        prelude_path()
    }
}

/// Where [`Disk`] reads the prelude from: `FAIRLIGHTUI_PRELUDE`, or
/// `uilib/prelude.fui` in the source tree this crate was built from, which
/// is the repository's own through this crate's link to it, or the copy in
/// a packaged crate.
///
/// The prelude is every document's starting point -- its materials, theme,
/// palette and rig. Read from disk it is a file like any other, watched and
/// reloaded with the document; a host with no checkout reads it from a
/// [`Bundle`], which embeds it.
pub fn prelude_path() -> PathBuf {
    match std::env::var_os("FAIRLIGHTUI_PRELUDE") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/uilib/prelude.fui")),
    }
}

/// Files held in memory, for a host with no file system.
///
/// Paths are compared as written, after `.` and `..` are resolved, so a
/// document at `swatches/controls.fui` that uses `../uilib/button.fui` finds
/// the file inserted as `uilib/button.fui`. Nothing in a bundle changes once
/// it is made, so nothing read from one is ever reloaded.
pub struct Bundle {
    files: HashMap<PathBuf, String>,
}

impl Bundle {
    /// The path the embedded prelude is at.
    pub const PRELUDE_PATH: &str = "prelude.fui";

    /// A bundle holding only the prelude, [`PRELUDE`], at
    /// [`PRELUDE_PATH`](Bundle::PRELUDE_PATH).
    pub fn new() -> Bundle {
        let mut b = Bundle { files: HashMap::new() };
        b.insert(Self::PRELUDE_PATH, PRELUDE);
        b
    }

    /// Add the file at `path`, replacing any already there.
    pub fn insert(&mut self, path: impl AsRef<Path>, src: impl Into<String>) {
        self.files.insert(normal(path.as_ref()), src.into());
    }
}

impl Default for Bundle {
    fn default() -> Bundle {
        Bundle::new()
    }
}

impl Files for Bundle {
    fn key(&self, path: &Path) -> io::Result<PathBuf> {
        let key = normal(path);
        match self.files.contains_key(&key) {
            true => Ok(key),
            false => Err(not_bundled()),
        }
    }

    fn read(&self, path: &Path) -> io::Result<String> {
        self.files.get(&normal(path)).cloned().ok_or_else(not_bundled)
    }

    fn modified(&self, _path: &Path) -> Option<SystemTime> {
        None
    }

    fn can_change(&self) -> bool {
        false
    }

    fn prelude(&self) -> PathBuf {
        PathBuf::from(Self::PRELUDE_PATH)
    }
}

fn not_bundled() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "not in the bundle")
}

/// `path` with `.` dropped and each `..` taking the name before it.
///
/// Lexical, which is all a bundle can be: it has no links to follow. A `..`
/// with no name before it is kept, so a path out of the bundle's root stays
/// distinct from one inside it.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                Some(Component::ParentDir | Component::CurDir) | None => out.push(".."),
            },
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_resolved_as_written() {
        for (written, normalised) in [
            ("swatches/../uilib/button.fui", "uilib/button.fui"),
            ("./uilib/./button.fui", "uilib/button.fui"),
            ("../button.fui", "../button.fui"),
            ("a/../../b.fui", "../b.fui"),
            ("/../b.fui", "/b.fui"),
        ] {
            assert_eq!(normal(Path::new(written)), PathBuf::from(normalised), "{written}");
        }
    }

    #[test]
    fn a_bundle_finds_a_file_however_it_is_named() {
        let mut b = Bundle::new();
        b.insert("./uilib/button.fui", "x");
        assert_eq!(b.read(Path::new("swatches/../uilib/button.fui")).unwrap(), "x");
        assert_eq!(b.key(Path::new("uilib/button.fui")).unwrap(), b.key(Path::new("a/../uilib/button.fui")).unwrap());
        assert_eq!(b.key(Path::new("uilib/knob.fui")).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(b.read(&b.prelude()).unwrap(), PRELUDE);
    }
}
