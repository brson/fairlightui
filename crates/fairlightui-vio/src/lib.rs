//! The file I/O interface fairlightui reads and writes through.
//!
//! Documents, the components they use and the prelude are read through an
//! [`Fs`]. A host makes one and hands it to the language: usually a
//! [`MountFs`] over a [`HostFs`], with the files the crates carry, as a
//! [`StaticFs`], mounted beside it. A host with no file system, a page or an
//! app, uses a [`MemFs`] where the [`HostFs`] would be. See
//! `botdocs/plan-vio.md`.
//!
//! This is datalove's `datalove-vio`, with the same names and signatures for
//! what the two share, so that they can become one crate. What is new here is
//! [`Fs::modified`], [`Fs::canonicalize`], [`MountFs`], [`DraftFs`], a [`StaticFs`] over
//! more than one table, and [`embed`], which writes those tables.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// A filesystem shared between the parts of a host that use it.
pub type DynFs = Arc<dyn Fs>;

/// A table of files compiled into a binary, each by its path from the root
/// of a [`StaticFs`], as [`embed::write_table`] writes one.
pub type Table = &'static [(&'static str, &'static [u8])];

/// What a path names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryKind {
    File,
    Dir,
    /// Neither a file nor a directory: a device, a socket or a fifo.
    Other,
}

/// Filesystem operations.
///
/// A relative path is relative to [`current_dir`](Fs::current_dir).
/// Symbolic links are followed.
pub trait Fs: Send + Sync + fmt::Debug + 'static {
    /// The directory relative paths are taken from.
    fn current_dir(&self) -> &Path;

    /// What `path` names, or `None` if it names nothing.
    ///
    /// An error is a failure to find out, such as a denied permission, and
    /// not the absence of the path.
    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>>;

    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn read_to_string(&self, path: &Path) -> io::Result<String>;

    /// The entries of a directory, each as `path` joined with its name.
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;

    /// Create or replace a file. Its directory must exist.
    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()>;

    fn create_dir_all(&self, path: &Path) -> io::Result<()>;

    /// When the file at `path` last changed, or `None` for a filesystem
    /// whose files do not change, which a host need never look at again.
    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>>;

    /// A path naming what `path` names, the same for every path that names
    /// it, through this filesystem.
    ///
    /// How two names for one file are told to be one. Fails if `path` names
    /// nothing.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;

    /// Whether `path` is a file, as `Path::is_file` answers it.
    ///
    /// A path that cannot be looked at is not a file.
    fn is_file(&self, path: &Path) -> bool {
        matches!(self.kind(path), Ok(Some(EntryKind::File)))
    }

    /// Whether `path` is a directory, as `Path::is_dir` answers it.
    fn is_dir(&self, path: &Path) -> bool {
        matches!(self.kind(path), Ok(Some(EntryKind::Dir)))
    }
}

/// The host's filesystem, through `std::fs`.
///
/// Its working directory is its own, fixed when it is made, rather than the
/// process's. That way two of them can be at two places at once, and nothing
/// that changes the process's working directory later moves one.
#[derive(Debug)]
pub struct HostFs {
    cwd: PathBuf,
}

impl HostFs {
    /// The host's filesystem, at the process's working directory.
    pub fn new() -> io::Result<HostFs> {
        Ok(HostFs { cwd: std::env::current_dir()? })
    }

    /// The host's filesystem, at `cwd`.
    pub fn at(cwd: impl Into<PathBuf>) -> HostFs {
        HostFs { cwd: cwd.into() }
    }

    fn resolve(&self, path: &Path) -> PathBuf {
        self.cwd.join(path)
    }
}

impl Fs for HostFs {
    fn current_dir(&self) -> &Path {
        &self.cwd
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        match std::fs::metadata(self.resolve(path)) {
            Ok(meta) if meta.is_file() => Ok(Some(EntryKind::File)),
            Ok(meta) if meta.is_dir() => Ok(Some(EntryKind::Dir)),
            Ok(_) => Ok(Some(EntryKind::Other)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(self.resolve(path))
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(self.resolve(path))
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(self.resolve(path))? {
            entries.push(path.join(entry?.file_name()));
        }
        Ok(entries)
    }

    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        std::fs::write(self.resolve(path), data)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(self.resolve(path))
    }

    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>> {
        std::fs::metadata(self.resolve(path))?.modified().map(Some)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(self.resolve(path))
    }
}

/// A filesystem in memory.
///
/// Paths are taken apart lexically: `a/../b` is `b` whether or not `a` is
/// there, there being no links to make it otherwise. The root always exists.
/// Nothing records when a file changed, so [`Fs::modified`] is `None`.
#[derive(Debug)]
pub struct MemFs {
    cwd: PathBuf,
    tree: Mutex<Tree>,
}

#[derive(Debug, Default)]
struct Tree {
    dirs: BTreeSet<PathBuf>,
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Tree {
    fn kind(&self, path: &Path) -> Option<EntryKind> {
        if self.dirs.contains(path) {
            Some(EntryKind::Dir)
        } else if self.files.contains_key(path) {
            Some(EntryKind::File)
        } else {
            None
        }
    }
}

impl MemFs {
    /// An empty filesystem, at the root.
    pub fn new() -> MemFs {
        MemFs::with_current_dir("/")
    }

    /// An empty filesystem at `cwd`, which is created.
    ///
    /// `cwd` is taken from the root.
    pub fn with_current_dir(cwd: impl AsRef<Path>) -> MemFs {
        let cwd = normalize(&Path::new("/").join(cwd));
        let fs = MemFs {
            cwd,
            tree: Mutex::new(Tree::default()),
        };
        {
            let mut tree = fs.tree.lock().unwrap();
            tree.dirs.extend(fs.cwd.ancestors().map(Path::to_path_buf));
        }
        fs
    }

    /// Write a file, creating any directories it is in.
    ///
    /// For laying out a filesystem to test against.
    pub fn add_file(&self, path: impl AsRef<Path>, data: impl AsRef<[u8]>) {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            self.create_dir_all(parent).expect("creating the directories of a file");
        }
        self.write(path, data.as_ref()).expect("writing a file");
    }

    fn resolve(&self, path: &Path) -> PathBuf {
        normalize(&self.cwd.join(path))
    }
}

impl Default for MemFs {
    fn default() -> MemFs {
        MemFs::new()
    }
}

/// An absolute path with its `.` and `..` taken out.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => out.push(name),
        }
    }
    out
}

/// A read-only filesystem over files compiled into the binary.
///
/// Each file is named by its path from the root, as `uilib/knob.fui`; the
/// directories are whatever those paths pass through. The working directory
/// is the root. Nothing in it changes, so [`Fs::modified`] is `None`.
pub struct StaticFs {
    files: Vec<(&'static str, &'static [u8])>,
}

impl fmt::Debug for StaticFs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticFs").field("files", &self.files.len()).finish()
    }
}

impl StaticFs {
    pub fn new(files: Table) -> StaticFs {
        StaticFs::from_tables(&[files])
    }

    /// The files of every table, as one tree.
    ///
    /// A path in two tables is the first's.
    pub fn from_tables(tables: &[Table]) -> StaticFs {
        StaticFs { files: tables.iter().flat_map(|t| t.iter().copied()).collect() }
    }

    /// `path` from the root, as the files are named.
    fn resolve(path: &Path) -> PathBuf {
        let full = normalize(&Path::new("/").join(path));
        full.strip_prefix("/").expect("a path from the root").to_path_buf()
    }

    fn file(&self, path: &Path) -> Option<&'static [u8]> {
        self.files.iter()
            .find(|(name, _)| Path::new(name) == path)
            .map(|(_, data)| *data)
    }
}

impl Fs for StaticFs {
    fn current_dir(&self) -> &Path {
        Path::new("/")
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        let full = StaticFs::resolve(path);
        if self.file(&full).is_some() {
            return Ok(Some(EntryKind::File));
        }
        let is_dir = self.files.iter().any(|(name, _)| Path::new(name).starts_with(&full));
        Ok(is_dir.then_some(EntryKind::Dir))
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.file(&StaticFs::resolve(path)) {
            Some(data) => Ok(data.to_vec()),
            None if self.is_dir(path) => Err(is_a_directory(path)),
            None => Err(not_found(path)),
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        match self.kind(path)? {
            Some(EntryKind::Dir) => {}
            Some(_) => return Err(not_a_directory(path)),
            None => return Err(not_found(path)),
        }
        let full = StaticFs::resolve(path);
        let children = self.files.iter()
            .filter_map(|(name, _)| Path::new(name).strip_prefix(&full).ok())
            .filter_map(|rest| rest.components().next())
            .map(|child| path.join(child))
            .collect::<BTreeSet<_>>();
        Ok(children.into_iter().collect())
    }

    fn write(&self, path: &Path, _data: &[u8]) -> io::Result<()> {
        Err(read_only(path))
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        Err(read_only(path))
    }

    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>> {
        match self.kind(path)? {
            Some(_) => Ok(None),
            None => Err(not_found(path)),
        }
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        match self.kind(path)? {
            Some(_) => Ok(Path::new("/").join(StaticFs::resolve(path))),
            None => Err(not_found(path)),
        }
    }
}

fn read_only(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::ReadOnlyFilesystem, format!("{}: read-only filesystem", path.display()))
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{}: no such file or directory", path.display()))
}

fn is_a_directory(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::IsADirectory, format!("{}: is a directory", path.display()))
}

fn not_a_directory(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotADirectory, format!("{}: not a directory", path.display()))
}

impl Fs for MemFs {
    fn current_dir(&self) -> &Path {
        &self.cwd
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        Ok(self.tree.lock().unwrap().kind(&self.resolve(path)))
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let full = self.resolve(path);
        let tree = self.tree.lock().unwrap();
        match tree.kind(&full) {
            Some(EntryKind::File) => Ok(tree.files[&full].clone()),
            Some(_) => Err(is_a_directory(path)),
            None => Err(not_found(path)),
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let full = self.resolve(path);
        let tree = self.tree.lock().unwrap();
        match tree.kind(&full) {
            Some(EntryKind::Dir) => {}
            Some(_) => return Err(not_a_directory(path)),
            None => return Err(not_found(path)),
        }
        let children = tree.dirs.iter()
            .chain(tree.files.keys())
            .filter(|entry| entry.parent() == Some(full.as_path()))
            .map(|entry| path.join(entry.file_name().expect("a named entry")))
            .collect::<BTreeSet<_>>();
        Ok(children.into_iter().collect())
    }

    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let full = self.resolve(path);
        let mut tree = self.tree.lock().unwrap();
        let Some(parent) = full.parent() else {
            return Err(is_a_directory(path));
        };
        match tree.kind(parent) {
            Some(EntryKind::Dir) => {}
            Some(_) => return Err(not_a_directory(path)),
            None => return Err(not_found(path)),
        }
        if tree.kind(&full) == Some(EntryKind::Dir) {
            return Err(is_a_directory(path));
        }
        tree.files.insert(full, data.to_vec());
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        let full = self.resolve(path);
        let mut tree = self.tree.lock().unwrap();
        if let Some(file) = full.ancestors().find(|dir| tree.files.contains_key(*dir)) {
            return Err(not_a_directory(file));
        }
        tree.dirs.extend(full.ancestors().map(Path::to_path_buf));
        Ok(())
    }

    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>> {
        match self.kind(path)? {
            Some(_) => Ok(None),
            None => Err(not_found(path)),
        }
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        match self.kind(path)? {
            Some(_) => Ok(self.resolve(path)),
            None => Err(not_found(path)),
        }
    }
}

/// Filesystems mounted under names, beside one that has everything else.
///
/// A relative path whose first component is a mount's name, as `@res` in
/// `@res/uilib/knob.fui`, is that mount's, at the rest of the path. Every
/// other path is the fallback's, and so is the working directory. A name
/// that cannot be mistaken for a directory anyone has, with an `@`, keeps
/// the two apart.
///
/// A `..` is passed to the mount it is written under, which takes it as it
/// takes any path, so the mount is the one to keep it from climbing out.
#[derive(Debug)]
pub struct MountFs {
    fallback: DynFs,
    mounts: Vec<(String, DynFs)>,
}

impl MountFs {
    pub fn new(fallback: DynFs) -> MountFs {
        MountFs { fallback, mounts: Vec::new() }
    }

    /// `fs` at `name`, in place of any already there.
    pub fn mount(mut self, name: impl Into<String>, fs: DynFs) -> MountFs {
        let name = name.into();
        self.mounts.retain(|(n, _)| *n != name);
        self.mounts.push((name, fs));
        self
    }

    /// The filesystem `path` is in, the path in it, and the mount's name if
    /// it is mounted.
    fn route<'a, 'p>(&'a self, path: &'p Path) -> (&'a dyn Fs, &'p Path, Option<&'a str>) {
        let mut components = path.components();
        if let Some(Component::Normal(first)) = components.next()
            && let Some((name, fs)) = self.mounts.iter().find(|(name, _)| first == name.as_str())
        {
            return (&**fs, components.as_path(), Some(name));
        }
        (&*self.fallback, path, None)
    }
}

impl Fs for MountFs {
    fn current_dir(&self) -> &Path {
        self.fallback.current_dir()
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        let (fs, path, _) = self.route(path);
        fs.kind(path)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let (fs, path, _) = self.route(path);
        fs.read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        let (fs, path, _) = self.route(path);
        fs.read_to_string(path)
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let (fs, inner, name) = self.route(path);
        let entries = fs.list_dir(inner)?;
        Ok(match name {
            Some(name) => entries.into_iter().map(|e| Path::new(name).join(e)).collect(),
            None => entries,
        })
    }

    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let (fs, path, _) = self.route(path);
        fs.write(path, data)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        let (fs, path, _) = self.route(path);
        fs.create_dir_all(path)
    }

    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>> {
        let (fs, path, _) = self.route(path);
        fs.modified(path)
    }

    /// Under a mount, the mount's name and the path from the mount's root,
    /// so that the answer is a path through this filesystem too.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let (fs, inner, name) = self.route(path);
        let found = fs.canonicalize(inner)?;
        let Some(name) = name else {
            return Ok(found);
        };
        let root = fs.canonicalize(Path::new(""))?;
        match found.strip_prefix(&root) {
            Ok(rest) => Ok(Path::new(name).join(rest)),
            Err(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{}: leads out of `{name}`, to {}", path.display(), found.display()),
            )),
        }
    }
}

/// A filesystem whose writes are drafts, held in memory over another until
/// committed.
///
/// A file written is read back as written, and every other file is read
/// from beneath. Nothing reaches the filesystem beneath until
/// [`commit`](DraftFs::commit), which refuses if a drafted file was changed
/// there since it was first drafted. A draft is of a file that exists.
///
/// Drafts are keyed by the path beneath's [`canonicalize`](Fs::canonicalize),
/// so two names for one file share one draft. Directories are not drafted:
/// [`create_dir_all`](Fs::create_dir_all) is made beneath at once.
///
/// What a path canonicalizes to is asked beneath once and remembered, until
/// [`forget_paths`](DraftFs::forget_paths): a document read again after
/// every edit asks it of each of its files several times, and beneath may
/// be a network share, where each is a round trip.
#[derive(Debug)]
pub struct DraftFs {
    under: DynFs,
    drafts: Mutex<BTreeMap<PathBuf, Draft>>,
    canonical: Mutex<BTreeMap<PathBuf, PathBuf>>,
}

#[derive(Debug)]
struct Draft {
    /// The file beneath when first drafted, which a commit expects to find.
    base: Vec<u8>,
    now: Vec<u8>,
}

impl DraftFs {
    pub fn new(under: DynFs) -> DraftFs {
        DraftFs { under, drafts: Mutex::new(BTreeMap::new()), canonical: Mutex::new(BTreeMap::new()) }
    }

    /// Whether any file is drafted, even back to what it was.
    pub fn is_drafted(&self) -> bool {
        !self.drafts.lock().unwrap().is_empty()
    }

    /// The drafted files changed beneath since they were first drafted.
    pub fn changed_under(&self) -> Vec<PathBuf> {
        let drafts = self.drafts.lock().unwrap();
        drafts.iter().filter(|(path, d)| self.under.read(path).ok().as_ref() != Some(&d.base)).map(|(p, _)| p.clone()).collect()
    }

    /// Write every draft beneath, and drop them.
    ///
    /// Refused, with nothing written, if a drafted file was changed beneath
    /// since it was first drafted. A draft back to what it was is dropped
    /// without being written.
    pub fn commit(&self) -> io::Result<()> {
        let mut drafts = self.drafts.lock().unwrap();
        if let Some((path, _)) = drafts.iter().find(|(path, d)| self.under.read(path).ok().as_ref() != Some(&d.base)) {
            return Err(io::Error::other(format!("{}: changed since it was drafted; not written", path.display())));
        }
        for (path, d) in drafts.iter().filter(|(_, d)| d.now != d.base) {
            self.under.write(path, &d.now)?;
        }
        drafts.clear();
        Ok(())
    }

    /// Drop every draft, so files read as they are beneath.
    pub fn discard(&self) {
        self.drafts.lock().unwrap().clear();
    }

    /// What the drafts are over, which reads every file as last saved.
    pub fn under(&self) -> DynFs {
        self.under.clone()
    }

    /// Ask beneath again what each path canonicalizes to, as a file moved
    /// or linked elsewhere would have it.
    pub fn forget_paths(&self) {
        self.canonical.lock().unwrap().clear();
    }

    /// The draft of `path`, if it has one.
    fn drafted(&self, path: &Path) -> Option<Vec<u8>> {
        if self.drafts.lock().unwrap().is_empty() {
            return None;
        }
        let key = self.canonicalize(path).ok()?;
        self.drafts.lock().unwrap().get(&key).map(|d| d.now.clone())
    }
}

impl Fs for DraftFs {
    fn current_dir(&self) -> &Path {
        self.under.current_dir()
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        self.under.kind(path)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.drafted(path) {
            Some(now) => Ok(now),
            None => self.under.read(path),
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        match self.drafted(path) {
            Some(now) => String::from_utf8(now).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            None => self.under.read_to_string(path),
        }
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.under.list_dir(path)
    }

    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let key = self.canonicalize(path)?;
        let mut drafts = self.drafts.lock().unwrap();
        match drafts.get_mut(&key) {
            Some(d) => d.now = data.to_vec(),
            None => {
                let base = self.under.read(&key)?;
                drafts.insert(key, Draft { base, now: data.to_vec() });
            }
        }
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.under.create_dir_all(path)
    }

    /// When the file beneath last changed: a draft is not a save.
    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>> {
        self.under.modified(path)
    }

    /// Remembered when found, so a path that names nothing is asked again.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        if let Some(key) = self.canonical.lock().unwrap().get(path) {
            return Ok(key.clone());
        }
        let key = self.under.canonicalize(path)?;
        self.canonical.lock().unwrap().insert(path.to_path_buf(), key.clone());
        Ok(key)
    }
}

/// Embedding a directory's files in a crate, for its build script.
///
/// The build script calls [`write_table`](embed::write_table); the crate
/// includes what it wrote as a [`Table`] and reads it through a
/// [`StaticFs`]:
///
/// ```ignore
/// pub static FILES: fairlightui_vio::Table = include!(concat!(env!("OUT_DIR"), "/files.rs"));
/// ```
///
/// Only files under the crate's own root survive `cargo package`, so the
/// directory is the crate's, or the crate is rooted at it.
pub mod embed {
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};

    /// Write `$OUT_DIR/{out}`: every file in `dir` with extension `ext`, not
    /// in subdirectories, named `{under}/{file name}`, as a [`Table`]
    /// expression.
    ///
    /// [`Table`]: crate::Table
    pub fn write_table(dir: &Path, under: &str, ext: &str, out: &str) {
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut table = String::from("&[\n");
        for file in files(dir, ext) {
            println!("cargo:rerun-if-changed={}", file.display());
            let name = file.file_name().and_then(|n| n.to_str()).expect("a UTF-8 file name");
            writeln!(table, "    ({:?}, include_bytes!({:?})),", format!("{under}/{name}"), file.display().to_string())
                .expect("writing to a string");
        }
        table.push(']');
        let dest = Path::new(&std::env::var_os("OUT_DIR").expect("OUT_DIR, as a build script has")).join(out);
        std::fs::write(&dest, table).unwrap_or_else(|e| panic!("writing {}: {e}", dest.display()));
    }

    /// Where `table` and the directory it was written from differ, each said
    /// as a line, for a test holding the two equal.
    pub fn differences(table: crate::Table, dir: &Path, under: &str, ext: &str) -> Vec<String> {
        let mut said = Vec::new();
        let on_disk = files(dir, ext);
        for file in &on_disk {
            let name = format!("{under}/{}", file.file_name().and_then(|n| n.to_str()).expect("a UTF-8 file name"));
            let text = std::fs::read(file).unwrap_or_else(|e| panic!("reading {}: {e}", file.display()));
            match table.iter().find(|(n, _)| *n == name) {
                None => said.push(format!("{name} is not embedded")),
                Some((_, data)) if *data != text.as_slice() => said.push(format!("{name} is not embedded as it is")),
                Some(_) => {}
            }
        }
        for (name, _) in table {
            if !on_disk.iter().any(|f| format!("{under}/{}", f.file_name().unwrap().to_string_lossy()) == *name) {
                said.push(format!("{name} is embedded and not in {}", dir.display()));
            }
        }
        said
    }

    /// The files of `dir` with extension `ext`, in order.
    fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
            .map(|entry| entry.expect("a readable directory entry").path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == ext))
            .collect();
        files.sort();
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two filesystems, laid out the same, for asking the same questions.
    fn both(f: impl Fn(&dyn Fs)) {
        let dir = rmx::tempfile::tempdir().unwrap();
        f(&HostFs::at(dir.path()));
        f(&MemFs::with_current_dir("/work"));
    }

    #[test]
    fn a_draft_is_read_back_and_written_only_when_committed() {
        let dir = rmx::tempfile::tempdir().unwrap();
        let host: DynFs = Arc::new(HostFs::at(dir.path()));
        host.write(Path::new("f"), b"one").unwrap();
        host.write(Path::new("g"), b"other").unwrap();
        let fs = DraftFs::new(host.clone());
        assert!(!fs.is_drafted());

        fs.write(Path::new("f"), b"two").unwrap();
        fs.write(Path::new("./f"), b"three").unwrap();
        assert_eq!(fs.read_to_string(Path::new("f")).unwrap(), "three");
        assert_eq!(fs.read_to_string(Path::new("g")).unwrap(), "other");
        assert_eq!(host.read_to_string(Path::new("f")).unwrap(), "one");

        fs.commit().unwrap();
        assert!(!fs.is_drafted());
        assert_eq!(host.read_to_string(Path::new("f")).unwrap(), "three");

        fs.write(Path::new("f"), b"four").unwrap();
        fs.discard();
        assert_eq!(fs.read_to_string(Path::new("f")).unwrap(), "three");
    }

    #[test]
    fn a_commit_refuses_a_file_changed_beneath_its_draft() {
        let dir = rmx::tempfile::tempdir().unwrap();
        let host: DynFs = Arc::new(HostFs::at(dir.path()));
        host.write(Path::new("f"), b"one").unwrap();
        let fs = DraftFs::new(host.clone());
        fs.write(Path::new("f"), b"two").unwrap();
        assert!(fs.changed_under().is_empty());

        host.write(Path::new("f"), b"saved elsewhere").unwrap();
        assert_eq!(fs.changed_under(), [host.canonicalize(Path::new("f")).unwrap()]);
        assert!(fs.commit().is_err());
        assert_eq!(host.read_to_string(Path::new("f")).unwrap(), "saved elsewhere");
        assert_eq!(fs.read_to_string(Path::new("f")).unwrap(), "two", "kept until discarded");
    }

    /// What a path names is asked beneath once, until forgotten; a path
    /// that names nothing is asked again.
    #[cfg(unix)]
    #[test]
    fn a_draft_remembers_what_a_path_names_until_told_to_forget() {
        let dir = rmx::tempfile::tempdir().unwrap();
        let host: DynFs = Arc::new(HostFs::at(dir.path()));
        host.write(Path::new("a"), b"a").unwrap();
        host.write(Path::new("b"), b"b").unwrap();
        let fs = DraftFs::new(host.clone());
        assert!(fs.canonicalize(Path::new("link")).is_err());
        std::os::unix::fs::symlink("a", dir.path().join("link")).unwrap();
        assert_eq!(fs.canonicalize(Path::new("link")).unwrap(), host.canonicalize(Path::new("a")).unwrap());

        std::fs::remove_file(dir.path().join("link")).unwrap();
        std::os::unix::fs::symlink("b", dir.path().join("link")).unwrap();
        assert_eq!(fs.canonicalize(Path::new("link")).unwrap(), host.canonicalize(Path::new("a")).unwrap());
        fs.forget_paths();
        assert_eq!(fs.canonicalize(Path::new("link")).unwrap(), host.canonicalize(Path::new("b")).unwrap());
    }

    #[test]
    fn a_written_file_reads_back() {
        both(|fs| {
            fs.create_dir_all(Path::new("a/b")).unwrap();
            fs.write(Path::new("a/b/f.txt"), b"hello").unwrap();
            assert_eq!(fs.read_to_string(Path::new("a/b/f.txt")).unwrap(), "hello");
            assert_eq!(fs.read(Path::new("a/b/f.txt")).unwrap(), b"hello");
        });
    }

    #[test]
    fn a_write_replaces() {
        both(|fs| {
            fs.write(Path::new("f"), b"one").unwrap();
            fs.write(Path::new("f"), b"two").unwrap();
            assert_eq!(fs.read_to_string(Path::new("f")).unwrap(), "two");
        });
    }

    #[test]
    fn kinds() {
        both(|fs| {
            fs.create_dir_all(Path::new("d")).unwrap();
            fs.write(Path::new("d/f"), b"").unwrap();
            assert_eq!(fs.kind(Path::new("d")).unwrap(), Some(EntryKind::Dir));
            assert_eq!(fs.kind(Path::new("d/f")).unwrap(), Some(EntryKind::File));
            assert_eq!(fs.kind(Path::new("d/g")).unwrap(), None);
            assert!(fs.is_dir(Path::new("d")) && !fs.is_file(Path::new("d")));
            assert!(fs.is_file(Path::new("d/f")) && !fs.is_dir(Path::new("d/f")));
            assert!(!fs.is_file(Path::new("d/g")) && !fs.is_dir(Path::new("d/g")));
        });
    }

    #[test]
    fn a_listing_joins_names_to_the_path_given() {
        both(|fs| {
            fs.create_dir_all(Path::new("d/sub")).unwrap();
            fs.write(Path::new("d/b"), b"").unwrap();
            fs.write(Path::new("d/a"), b"").unwrap();
            fs.write(Path::new("d/sub/deeper"), b"").unwrap();
            let mut entries = fs.list_dir(Path::new("d")).unwrap();
            entries.sort();
            assert_eq!(entries, [Path::new("d/a"), Path::new("d/b"), Path::new("d/sub")]);
        });
    }

    #[test]
    fn relative_and_absolute_paths_meet() {
        both(|fs| {
            fs.write(Path::new("f"), b"x").unwrap();
            let absolute = fs.current_dir().join("f");
            assert_eq!(fs.read_to_string(&absolute).unwrap(), "x");
        });
    }

    #[test]
    fn writing_into_a_missing_directory_fails() {
        both(|fs| {
            let e = fs.write(Path::new("nowhere/f"), b"").unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
        });
    }

    #[test]
    fn reading_what_is_not_there_fails() {
        both(|fs| {
            let e = fs.read_to_string(Path::new("missing")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
            let e = fs.list_dir(Path::new("missing")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
            assert_eq!(fs.modified(Path::new("missing")).unwrap_err().kind(), io::ErrorKind::NotFound);
            assert_eq!(fs.canonicalize(Path::new("missing")).unwrap_err().kind(), io::ErrorKind::NotFound);
        });
    }

    #[test]
    fn a_file_is_not_a_directory() {
        both(|fs| {
            fs.write(Path::new("f"), b"").unwrap();
            assert!(fs.list_dir(Path::new("f")).is_err());
            assert!(fs.create_dir_all(Path::new("f/g")).is_err());
            assert!(fs.write(Path::new("f/g"), b"").is_err());
        });
    }

    #[test]
    fn a_directory_is_not_a_file() {
        both(|fs| {
            fs.create_dir_all(Path::new("d")).unwrap();
            assert!(fs.read(Path::new("d")).is_err());
            assert!(fs.write(Path::new("d"), b"").is_err());
        });
    }

    #[test]
    fn invalid_utf8_is_invalid_data() {
        both(|fs| {
            fs.write(Path::new("f"), &[0xff, 0xfe]).unwrap();
            let e = fs.read_to_string(Path::new("f")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        });
    }

    #[test]
    fn two_names_for_a_file_canonicalize_alike() {
        both(|fs| {
            fs.create_dir_all(Path::new("d/e")).unwrap();
            fs.write(Path::new("d/f"), b"").unwrap();
            let plain = fs.canonicalize(Path::new("d/f")).unwrap();
            assert_eq!(fs.canonicalize(Path::new("d/e/../f")).unwrap(), plain);
            assert_eq!(fs.canonicalize(&fs.current_dir().join("./d/f")).unwrap(), plain);
        });
    }

    #[test]
    fn a_host_file_has_a_time_and_a_memory_one_does_not() {
        let dir = rmx::tempfile::tempdir().unwrap();
        let host = HostFs::at(dir.path());
        host.write(Path::new("f"), b"").unwrap();
        assert!(host.modified(Path::new("f")).unwrap().is_some());
        let mem = MemFs::new();
        mem.add_file("f", "");
        assert_eq!(mem.modified(Path::new("f")).unwrap(), None);
    }

    static FILES: &[(&str, &[u8])] = &[
        ("lib/pkg/a.dfm", b"a"),
        ("lib/pkg/b.dfm", b"b"),
        ("lib/pkg/sub/c.dli", b"c"),
        ("top", b"t"),
    ];

    #[test]
    fn static_files_read_and_list() {
        let fs = StaticFs::new(FILES);
        assert_eq!(fs.read_to_string(Path::new("lib/pkg/a.dfm")).unwrap(), "a");
        assert_eq!(fs.read_to_string(Path::new("/lib/./pkg/sub/../b.dfm")).unwrap(), "b");
        assert_eq!(
            fs.list_dir(Path::new("lib/pkg")).unwrap(),
            [Path::new("lib/pkg/a.dfm"), Path::new("lib/pkg/b.dfm"), Path::new("lib/pkg/sub")],
        );
        assert_eq!(fs.list_dir(Path::new("/")).unwrap(), [Path::new("/lib"), Path::new("/top")]);
    }

    #[test]
    fn static_directories_are_what_the_paths_pass_through() {
        let fs = StaticFs::new(FILES);
        assert_eq!(fs.kind(Path::new("lib")).unwrap(), Some(EntryKind::Dir));
        assert_eq!(fs.kind(Path::new("lib/pkg/sub")).unwrap(), Some(EntryKind::Dir));
        assert_eq!(fs.kind(Path::new("/")).unwrap(), Some(EntryKind::Dir));
        assert_eq!(fs.kind(Path::new("top")).unwrap(), Some(EntryKind::File));
        // A prefix of a name is not a directory.
        assert_eq!(fs.kind(Path::new("lib/pk")).unwrap(), None);
        assert!(fs.list_dir(Path::new("top")).is_err());
        assert_eq!(fs.read(Path::new("lib")).unwrap_err().kind(), io::ErrorKind::IsADirectory);
        assert_eq!(fs.read(Path::new("nope")).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn static_files_are_read_only_and_never_change() {
        let fs = StaticFs::new(FILES);
        assert_eq!(fs.write(Path::new("top"), b"").unwrap_err().kind(), io::ErrorKind::ReadOnlyFilesystem);
        assert_eq!(fs.create_dir_all(Path::new("d")).unwrap_err().kind(), io::ErrorKind::ReadOnlyFilesystem);
        assert_eq!(fs.modified(Path::new("top")).unwrap(), None);
    }

    #[test]
    fn static_tables_are_one_tree() {
        static MORE: &[(&str, &[u8])] = &[("lib/other/d.dfm", b"d"), ("top", b"shadowed")];
        let fs = StaticFs::from_tables(&[FILES, MORE]);
        assert_eq!(fs.list_dir(Path::new("lib")).unwrap(), [Path::new("lib/other"), Path::new("lib/pkg")]);
        assert_eq!(fs.read_to_string(Path::new("top")).unwrap(), "t");
    }

    #[test]
    fn mem_paths_are_taken_apart_lexically() {
        let fs = MemFs::with_current_dir("/work/here");
        fs.add_file("../there/f", "x");
        assert_eq!(fs.read_to_string(Path::new("/work/there/f")).unwrap(), "x");
        assert_eq!(fs.read_to_string(Path::new("/work/./there/../there/f")).unwrap(), "x");
        assert!(fs.is_dir(Path::new("/")));
    }

    /// A memory filesystem with `@lib` mounted, from a table or from a
    /// directory on the host holding the same files.
    fn mounted(lib: DynFs) -> MountFs {
        let mem = MemFs::new();
        mem.add_file("doc.fui", "doc");
        MountFs::new(Arc::new(mem)).mount("@lib", lib)
    }

    fn both_mounts(f: impl Fn(&MountFs)) {
        f(&mounted(Arc::new(StaticFs::new(FILES))));
        let dir = rmx::tempfile::tempdir().unwrap();
        let host = HostFs::at(dir.path());
        for (name, data) in FILES {
            let path = Path::new(name);
            host.create_dir_all(path.parent().unwrap()).unwrap();
            host.write(path, data).unwrap();
        }
        f(&mounted(Arc::new(host)));
    }

    #[test]
    fn a_mount_has_its_names_and_the_fallback_the_rest() {
        both_mounts(|fs| {
            assert_eq!(fs.read_to_string(Path::new("doc.fui")).unwrap(), "doc");
            assert_eq!(fs.read_to_string(Path::new("@lib/lib/pkg/a.dfm")).unwrap(), "a");
            assert_eq!(fs.read_to_string(Path::new("@lib/lib/pkg/sub/../b.dfm")).unwrap(), "b");
            assert!(fs.is_dir(Path::new("@lib/lib")));
            assert!(!fs.is_file(Path::new("lib/pkg/a.dfm")), "a mount's file is not the fallback's");
            assert!(!fs.is_file(Path::new("/@lib/top")), "an absolute path is not a mount's");
            let mut listed = fs.list_dir(Path::new("@lib/lib/pkg")).unwrap();
            listed.sort();
            assert_eq!(listed, [Path::new("@lib/lib/pkg/a.dfm"), Path::new("@lib/lib/pkg/b.dfm"), Path::new("@lib/lib/pkg/sub")]);
        });
    }

    #[test]
    fn a_mounted_file_canonicalizes_into_the_mount() {
        both_mounts(|fs| {
            let key = fs.canonicalize(Path::new("@lib/lib/pkg/sub/../a.dfm")).unwrap();
            assert_eq!(key, Path::new("@lib/lib/pkg/a.dfm"));
            assert_eq!(fs.canonicalize(Path::new("@lib/./lib/pkg/a.dfm")).unwrap(), key);
            assert_eq!(fs.read_to_string(&key).unwrap(), "a");
            assert_eq!(fs.canonicalize(Path::new("doc.fui")).unwrap(), Path::new("/doc.fui"));
        });
    }
}
