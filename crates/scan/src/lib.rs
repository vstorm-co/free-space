//! Parallel, read-only disk walk. It never follows symlinks, never leaves the
//! starting volume and never downloads cloud-only folders.

mod class;
mod disk;
mod list;
mod tree;
mod walk;

pub use class::Class;
pub use disk::{Space, knows_shared_space, space};
pub use tree::{Dir, DirId, LargeFile, Markers, Tree};
pub use walk::{Exclusive, Progress, ScanOptions, SkipReason, Skipped, scan, scan_with};
