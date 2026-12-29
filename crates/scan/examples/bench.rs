//! `cargo run --release --example bench -- <folder>`: time of the walk alone.
use std::{env, path::Path, time::Instant};

fn main() -> std::io::Result<()> {
    let root = env::args().nth(1).unwrap_or_else(|| ".".into());
    let start = Instant::now();
    let tree = freespace_scan::scan(Path::new(&root), &freespace_scan::ScanOptions::default())?;
    println!(
        "{} files, {} folders, {} bytes in {:.2?}",
        tree.total().files,
        tree.iter().count(),
        tree.total().allocated,
        start.elapsed()
    );
    Ok(())
}
