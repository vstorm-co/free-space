use std::{ffi::OsStr, path::Path};

/// Files people recognise, told apart by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Video,
    Photo,
    Audio,
    Document,
    /// Compressed files, installers and disk images.
    Archive,
}

impl Class {
    pub(crate) const COUNT: usize = 5;
    const ALL: [Self; Self::COUNT] = [
        Self::Video,
        Self::Photo,
        Self::Audio,
        Self::Document,
        Self::Archive,
    ];

    pub fn of(name: &OsStr) -> Option<Self> {
        let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" | "mts" | "braw" | "mxf" => Self::Video,
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "webp" | "tif" | "tiff" | "raw"
            | "dng" | "cr2" | "cr3" | "nef" | "arw" | "psd" => Self::Photo,
            "mp3" | "m4a" | "wav" | "aif" | "aiff" | "flac" | "ogg" | "opus" | "aac" => Self::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers"
            | "key" | "epub" | "odt" => Self::Document,
            "zip" | "7z" | "rar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "tar" | "dmg" | "pkg"
            | "iso" | "xip" | "ipsw" => Self::Archive,
            _ => return None,
        })
    }

    /// The class that makes up at least half of `total`.
    pub(crate) fn main(bytes: &[u64; Self::COUNT], total: u64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| total > 0 && bytes[*c as usize] >= total.div_ceil(2))
    }
}
