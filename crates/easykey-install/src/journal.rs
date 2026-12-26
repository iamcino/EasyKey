//! `update.log`: what the updater did, for the person and for a bug report.
//! It stays on the PC and holds no typed text.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

pub const MAX_BYTES: u64 = 256 * 1024;

/// Adds a line. A full log first loses its older half.
pub fn add(path: &Path, line: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::metadata(path).is_ok_and(|log| log.len() + line.len() as u64 >= MAX_BYTES) {
        let log = std::fs::read(path)?;
        let newer = &log[log.len() / 2..];
        let start = newer
            .iter()
            .position(|b| *b == b'\n')
            .map_or(0, |at| at + 1);
        std::fs::write(path, &newer[start..])?;
    }
    // One write, as the shell and the setup program may both be at it.
    let line = format!("{}\n", line.replace(['\r', '\n'], " "));
    let mut log = OpenOptions::new().create(true).append(true).open(path)?;
    log.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_keeps_its_newer_half_in_whole_lines() {
        let folder = std::env::temp_dir().join(format!("ek-journal-{}", std::process::id()));
        let path = folder.join("update.log");
        let _ = std::fs::remove_dir_all(&folder);
        add(&path, "first\nof all").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first of all\n");
        let many = "0123456789\n".repeat(MAX_BYTES as usize / 11);
        std::fs::write(&path, many).unwrap();
        add(&path, "last").unwrap();
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.len() as u64 <= MAX_BYTES / 2 + 11);
        assert!(log.starts_with("0123456789\n") && log.ends_with("0123456789\nlast\n"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
