//! Problem reports (ZapZap's `core/reporting`): everything stays on this
//! device until the user reviews it, copies it and opens a GitHub issue.

pub mod document;
pub mod sanitize;
pub mod session;
pub mod store;

use std::io::Write;
use std::path::Path;

/// Write a report file only its owner can read (Unix): reports carry logs
/// and system details.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}
