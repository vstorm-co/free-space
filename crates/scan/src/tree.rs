use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use crate::{class::Class, walk::Skipped};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DirId(pub(crate) u32);

impl DirId {
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// Files directly inside a directory that detectors look for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Markers(u16);

impl Markers {
    /// `.git` file: a linked worktree or a submodule.
    pub const GIT_FILE: Self = Self(1);
    /// `.git` directory: a main checkout.
    pub const GIT_DIR: Self = Self(1 << 1);
    pub const PYVENV: Self = Self(1 << 2);
    /// A name that commonly holds keys or logins, such as `.env` or `auth.json`.
    pub const SECRET: Self = Self(1 << 3);

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub(crate) fn of(name: &OsStr, is_dir: bool) -> Self {
        let Some(name) = name.to_str() else {
            return Self::default();
        };
        match (name, is_dir) {
            (".git", true) => Self::GIT_DIR,
            (".git", false) => Self::GIT_FILE,
            ("pyvenv.cfg", false) => Self::PYVENV,
            (name, false) if looks_secret(name) => Self::SECRET,
            _ => Self::default(),
        }
    }
}

fn looks_secret(name: &str) -> bool {
    let template = [".example", ".sample", ".template"]
        .iter()
        .any(|s| name.ends_with(s));
    !template
        && (name == ".env"
            || name.starts_with(".env.")
            || name.starts_with("credentials")
            || matches!(name, "auth.json" | "token" | "id_rsa" | "id_ed25519")
            || [".pem", ".key", ".p12", ".p8", ".keystore"]
                .iter()
                .any(|s| name.ends_with(s)))
}

#[derive(Debug, Clone)]
pub struct Dir {
    pub name: OsString,
    pub parent: Option<DirId>,
    pub markers: Markers,
    /// Space taken by everything below. A hard-linked file counts once per scan.
    pub allocated: u64,
    /// Space that deleting the files below one by one is certain to give back.
    /// `None` where [`crate::ScanOptions::exclusive`] did not ask for it.
    pub exclusive: Option<u64>,
    pub files: u64,
    /// Newest file write below, in seconds since the Unix epoch.
    pub modified: Option<i64>,
    /// Number of files below whose names suggest keys or logins.
    pub secrets: u32,
    /// Some content below could not be read, so the sizes are too low.
    pub incomplete: bool,
    pub(crate) classes: [u64; Class::COUNT],
}

impl Dir {
    /// What at least half of the space below is taken by.
    pub fn class(&self) -> Option<Class> {
        Class::main(&self.classes, self.allocated)
    }
}

/// A single file big enough to be worth showing on its own.
#[derive(Debug, Clone)]
pub struct LargeFile {
    pub dir: DirId,
    pub name: OsString,
    pub allocated: u64,
    pub modified: i64,
}

#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    dirs: Vec<Dir>,
    children: HashMap<DirId, Vec<DirId>>,
    /// Newest file directly inside each directory.
    own_modified: Vec<Option<i64>>,
    pub large_files: Vec<LargeFile>,
    pub skipped: Vec<Skipped>,
}

impl Tree {
    /// `dirs` must list every parent before its children.
    pub(crate) fn new(
        root: PathBuf,
        mut dirs: Vec<Dir>,
        large_files: Vec<LargeFile>,
        skipped: Vec<Skipped>,
    ) -> Self {
        let own_modified = dirs.iter().map(|d| d.modified).collect();
        let mut children: HashMap<DirId, Vec<DirId>> = HashMap::new();
        for i in (0..dirs.len()).rev() {
            let Some(parent) = dirs[i].parent else {
                continue;
            };
            children.entry(parent).or_default().push(DirId(i as u32));
            let (head, tail) = dirs.split_at_mut(i);
            let (up, child) = (&mut head[parent.index()], &tail[0]);
            up.allocated += child.allocated;
            // Measuring always covers everything below, so only complete sums are kept.
            up.exclusive = up.exclusive.map(|sum| sum + child.exclusive.unwrap_or(0));
            up.files += child.files;
            up.modified = up.modified.max(child.modified);
            up.secrets += child.secrets;
            up.incomplete |= child.incomplete;
            for (sum, bytes) in up.classes.iter_mut().zip(child.classes) {
                *sum += bytes;
            }
        }
        Self {
            root,
            dirs,
            children,
            own_modified,
            large_files,
            skipped,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn total(&self) -> &Dir {
        &self.dirs[0]
    }

    pub fn dir(&self, id: DirId) -> &Dir {
        &self.dirs[id.index()]
    }

    pub fn iter(&self) -> impl Iterator<Item = (DirId, &Dir)> {
        self.dirs
            .iter()
            .enumerate()
            .map(|(i, d)| (DirId(i as u32), d))
    }

    pub fn children(&self, id: DirId) -> &[DirId] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn child(&self, id: DirId, name: impl AsRef<OsStr>) -> Option<DirId> {
        self.children(id)
            .iter()
            .copied()
            .find(|c| self.dir(*c).name == name.as_ref())
    }

    /// The scanned directory at `path`, or `None` when it is absent or was skipped.
    pub fn find(&self, path: &Path) -> Option<DirId> {
        path.strip_prefix(&self.root)
            .ok()?
            .components()
            .try_fold(DirId(0), |id, part| self.child(id, part))
    }

    pub fn path(&self, id: DirId) -> PathBuf {
        let mut names: Vec<&OsStr> = self
            .up(id)
            .filter(|a| self.dir(*a).parent.is_some())
            .map(|a| self.dir(a).name.as_os_str())
            .collect();
        names.reverse();
        let mut path = self.root.clone();
        path.extend(names);
        path
    }

    /// `id` and then each of its ancestors.
    pub fn up(&self, id: DirId) -> impl Iterator<Item = DirId> {
        std::iter::successors(Some(id), |i| self.dir(*i).parent)
    }

    /// Newest write below `id`, ignoring the subtrees for which `skip` is true.
    pub fn modified_except(&self, id: DirId, skip: &dyn Fn(&Dir) -> bool) -> Option<i64> {
        let mut newest = self.own_modified[id.index()];
        for child in self.children(id) {
            if !skip(self.dir(*child)) {
                newest = newest.max(self.modified_except(*child, skip));
            }
        }
        newest
    }
}
