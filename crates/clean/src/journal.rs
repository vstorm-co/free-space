//! What was removed, one JSON line per event. Every line is on disk before the step
//! it announces, so an interrupted removal can be undone or finished later.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use freespace_rules::WorktreeOrigin;
use freespace_verdict::Restore;
use serde::{Deserialize, Serialize};

const FILE: &str = "history.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub started: i64,
    pub name: String,
    /// `None` for space managed by Docker.
    pub path: Option<PathBuf>,
    pub allocated: u64,
    pub exclusive: Option<u64>,
    pub restore: Restore,
    pub worktree: Option<WorktreeOrigin>,
    /// Relative paths moved to the kept folder before removal.
    pub saved: Vec<PathBuf>,
    /// Moved to the Trash instead of being deleted.
    #[serde(default)]
    pub to_trash: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Set aside and still whole, so it can be put back.
    Started,
    PutBack,
    /// Deletion has begun; the only way is forward.
    Deleting,
    Done,
    /// In the Trash, unless the user has emptied it.
    Trashed,
    /// Docker was asked and the answer was lost.
    Interrupted,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // Written and read one line at a time, never kept in bulk.
enum Event {
    Start(Entry),
    Stage { id: String, stage: Stage },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub entry: Entry,
    pub stage: Stage,
}

pub(crate) struct Journal {
    file: File,
}

impl Journal {
    pub(crate) fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FILE);
        // Not `append`: Windows then refuses to cut the file. The removal lock keeps
        // other writers away.
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        // A crash may leave half of the last line. Its step had not begun yet.
        let bytes = fs::read(&path)?;
        let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        file.set_len(whole as u64)?;
        file.seek(SeekFrom::End(0))?;
        Ok(Self { file })
    }

    pub(crate) fn start(&mut self, entry: &Entry) -> io::Result<()> {
        self.append(&Event::Start(entry.clone()))
    }

    pub(crate) fn stage(&mut self, id: &str, stage: Stage) -> io::Result<()> {
        self.append(&Event::Stage {
            id: id.to_owned(),
            stage,
        })
    }

    fn append(&mut self, event: &Event) -> io::Result<()> {
        let mut line = serde_json::to_vec(event)?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        self.file.sync_all()
    }
}

pub(crate) fn read(dir: &Path) -> io::Result<Vec<Record>> {
    let bytes = match fs::read(dir.join(FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut records: Vec<Record> = vec![];
    for line in bytes
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
    {
        match serde_json::from_slice(line)? {
            Event::Start(entry) => records.push(Record {
                entry,
                stage: Stage::Started,
            }),
            Event::Stage { id, stage } => {
                let record = records.iter_mut().rfind(|r| r.entry.id == id);
                record
                    .ok_or_else(|| io::Error::other(format!("history names unknown entry {id}")))?
                    .stage = stage;
            }
        }
    }
    Ok(records)
}
