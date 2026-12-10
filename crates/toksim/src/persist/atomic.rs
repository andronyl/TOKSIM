//! Crash-safe file writes: write a temporary file, flush it to disk, keep the
//! previous versions as numbered backups, then rename into place.
use std::io::Write;
use std::path::{Path, PathBuf};

/// How many previous versions of a file to keep (`name.1` newest).
pub const BACKUPS: usize = 3;

fn backup_path(path: &Path, n: usize) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

/// The backups of `path`, newest first, that exist.
pub fn backups(path: &Path) -> Vec<PathBuf> {
    (1..=BACKUPS).map(|n| backup_path(path, n)).filter(|p| p.exists()).collect()
}

/// Write `bytes` to `path` atomically, rotating the previous contents into
/// `path.1` .. `path.N`. A crash at any point leaves either the old or the new
/// file in place, never a torn one.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if path.exists() {
        for n in (1..BACKUPS).rev() {
            let from = backup_path(path, n);
            if from.exists() {
                std::fs::rename(&from, backup_path(path, n + 1))?;
            }
        }
        // a copy, not a rename: the live file stays in place until the new one replaces it
        std::fs::copy(path, backup_path(path, 1))?;
    }
    std::fs::rename(&tmp, path)?;
    sync_dir(path);
    Ok(())
}

/// Flush the directory entry so the rename itself survives a power cut.
fn sync_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(d) = path.parent()
        && let Ok(f) = std::fs::File::open(d)
    {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_rotate_backups() {
        let dir = std::env::temp_dir().join(format!("toksim-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("x.toksim");
        for i in 0..6 {
            write(&p, format!("v{i}").as_bytes()).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "v5");
        let b = backups(&p);
        assert_eq!(b.len(), BACKUPS);
        assert_eq!(std::fs::read_to_string(&b[0]).unwrap(), "v4");
        assert_eq!(std::fs::read_to_string(&b[2]).unwrap(), "v2");
        assert!(!dir.join("x.toksim.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
