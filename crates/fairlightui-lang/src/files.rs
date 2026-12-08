//! Where a document and the files it uses are read from.
//!
//! A document names its components by path, relative to itself, and every
//! document starts from the prelude. All of them are read through a
//! [`DynFs`]: on a desktop, [`standard`], the host's files with the files
//! the crates carry mounted beside them at [`RES`]. A browser has no disk,
//! so a page hands the document every file it needs up front, as a
//! [`Bundle`].
//!
//! # The resources
//!
//! `@res` is a tree laid out as the repository is: `@res/uilib/knob.fui` is
//! the knob, and the viewer's own documents are at
//! `@res/crates/fairlightui-view/src/`. So a resource using `../uilib/` from
//! where it sits finds the library, embedded or not.
//!
//! Where the tree comes from is [`Resources`]: a checkout's files when the
//! crates were built from one, so that an edit is seen and reloaded, and the
//! files embedded in the crates when not. `FAIRLIGHTUI_RESOURCES` overrides
//! both, with a directory or with `embedded`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, io};

use fairlightui_vio::{DynFs, HostFs, MemFs, MountFs, StaticFs, Table};

/// The name the resources are mounted at.
pub const RES: &str = "@res";

/// Where the prelude is among the resources.
pub const PRELUDE_PATH: &str = "@res/uilib/prelude.fui";

/// The libraries a `use` can name, and where each is among the files.
///
/// `use uilib/knob as lib_knob` is `@res/uilib/knob.fui`, wherever the
/// document using it is.
pub const LIBRARIES: &[(&str, &str)] = &[("uilib", "@res/uilib")];

/// The modules a `use` may name in the library at `dir`: its `.fui` files
/// but the prelude, which no document uses, by name without the extension,
/// in order.
pub fn library_modules(files: &dyn fairlightui_vio::Fs, dir: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = files
        .list_dir(dir)?
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "fui"))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .filter(|n| n != "prelude")
        .collect();
    names.sort();
    Ok(names)
}

/// The prelude as it was when this crate was built.
pub use fairlightui_uilib::PRELUDE;

/// Where the prelude is read from: `FAIRLIGHTUI_PRELUDE`, a path on the
/// host, or [`PRELUDE_PATH`].
///
/// The prelude is every document's starting point -- its materials, theme,
/// palette and rig. Read from the checkout it is a file like any other,
/// watched and reloaded with the document.
pub fn prelude_path() -> PathBuf {
    match env::var_os("FAIRLIGHTUI_PRELUDE") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(PRELUDE_PATH),
    }
}

/// The prelude's text, from where [`prelude_path`] says it is, through
/// [`standard`].
pub fn read_prelude() -> io::Result<String> {
    standard()?.read_to_string(&prelude_path())
}

/// Where [`RES`] is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resources {
    /// The files the crates carry.
    Embedded,
    /// A directory laid out as the repository is.
    Dir(PathBuf),
}

impl Resources {
    /// What `FAIRLIGHTUI_RESOURCES` says: `embedded`, or a directory. When
    /// it is unset or empty, the checkout the crates were built from, or the
    /// embedded files if they were not built from one.
    pub fn from_env() -> Resources {
        match env::var_os("FAIRLIGHTUI_RESOURCES") {
            Some(v) if v == "embedded" => Resources::Embedded,
            Some(v) if !v.is_empty() => Resources::Dir(PathBuf::from(v)),
            _ => match fairlightui_uilib::CHECKOUT {
                Some(root) => Resources::Dir(PathBuf::from(root)),
                None => Resources::Embedded,
            },
        }
    }

    /// The resources as a filesystem: uilib and `tables`, when embedded.
    ///
    /// A directory has whatever is in it, `tables`' files included, since a
    /// table is named as its files are in the repository.
    pub fn fs(&self, tables: &[Table]) -> DynFs {
        match self {
            Resources::Embedded => embedded(tables),
            Resources::Dir(dir) => Arc::new(HostFs::at(dir)),
        }
    }
}

fn embedded(tables: &[Table]) -> DynFs {
    let all: Vec<Table> = [fairlightui_uilib::FILES].into_iter().chain(tables.iter().copied()).collect();
    Arc::new(StaticFs::from_tables(&all))
}

/// The host's files, at the working directory, with the resources at
/// [`RES`] from [`Resources::from_env`].
pub fn standard() -> io::Result<DynFs> {
    standard_with(&[])
}

/// The same, with `tables` among the resources when they are embedded: a
/// host's own documents, as the viewer's panels.
pub fn standard_with(tables: &[Table]) -> io::Result<DynFs> {
    let host: DynFs = Arc::new(HostFs::new()?);
    Ok(Arc::new(MountFs::new(host).mount(RES, Resources::from_env().fs(tables))))
}

/// Files held in memory, for a host with no file system.
///
/// Paths are taken apart lexically, after `.` and `..` are resolved, so a
/// document at `swatches/controls.fui` that uses `../uilib/button.fui` finds
/// the file inserted as `uilib/button.fui`. The embedded resources are at
/// [`RES`], so the prelude is there whatever is inserted. Nothing in a
/// bundle changes once it is made, so nothing read from one is ever
/// reloaded.
pub struct Bundle {
    files: MemFs,
}

impl Bundle {
    /// The path the prelude is at.
    pub const PRELUDE_PATH: &str = PRELUDE_PATH;

    /// A bundle holding only the resources.
    pub fn new() -> Bundle {
        Bundle { files: MemFs::new() }
    }

    /// Add the file at `path`, replacing any already there.
    pub fn insert(&mut self, path: impl AsRef<Path>, src: impl Into<String>) {
        self.files.add_file(path, src.into());
    }

    /// The bundle as a filesystem to open documents in.
    pub fn fs(self) -> DynFs {
        Arc::new(MountFs::new(Arc::new(self.files)).mount(RES, embedded(&[])))
    }
}

impl Default for Bundle {
    fn default() -> Bundle {
        Bundle::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_vio::Fs;

    #[test]
    fn a_bundle_finds_a_file_however_it_is_named() {
        let mut b = Bundle::new();
        b.insert("./uilib/button.fui", "x");
        let fs = b.fs();
        assert_eq!(fs.read_to_string(Path::new("swatches/../uilib/button.fui")).unwrap(), "x");
        assert_eq!(
            fs.canonicalize(Path::new("uilib/button.fui")).unwrap(),
            fs.canonicalize(Path::new("a/../uilib/button.fui")).unwrap()
        );
        assert_eq!(fs.canonicalize(Path::new("uilib/knob.fui")).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(fs.read_to_string(Path::new(Bundle::PRELUDE_PATH)).unwrap(), PRELUDE);
    }

    /// A resource's `../uilib/` finds the library, as it does in the
    /// repository.
    #[test]
    fn the_embedded_resources_are_laid_out_as_the_repository() {
        static VIEW: Table = &[("crates/view/src/panel.fui", b"use \"../../../uilib/knob.fui\" as knob")];
        let fs = MountFs::new(Arc::new(MemFs::new())).mount(RES, embedded(&[VIEW]));
        let used = Path::new("@res/crates/view/src").join("../../../uilib/knob.fui");
        assert_eq!(fs.canonicalize(&used).unwrap(), Path::new("@res/uilib/knob.fui"));
        assert!(fs.read_to_string(Path::new("@res/crates/view/src/panel.fui")).is_ok());
    }
}
