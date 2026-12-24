//! Copies of files put aside before Diffwright saves over, replaces or deletes them.
//!
//! Each copy gets its own folder, named for the time, holding the item under its own name and
//! `where.txt` with the path it came from. Nothing here is ever deleted by Diffwright.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder backups go to: the chosen one (a full path), or "backups" in the settings folder.
pub fn root(chosen: &str) -> Option<PathBuf> {
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return Some(crate::settings::config_dir()?.join("backups"));
    }
    Some(PathBuf::from(chosen)).filter(|p| p.is_absolute())
}

/// Puts aside what is at `path`, when `on`. The caller must leave `path` alone if this fails.
/// Returns where the copy went, or `None` when there was nothing to keep.
pub fn before(path: &Path, on: bool, chosen: &str) -> Result<Option<PathBuf>, String> {
    if !on {
        return Ok(None);
    }
    let root = root(chosen).ok_or("the backup folder in Options must be a full path")?;
    keep(path, &root).map_err(|e| format!("could not back up: {e}"))
}

fn keep(path: &Path, root: &Path) -> io::Result<Option<PathBuf>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(m) if m.is_dir() && inside(root, path) => return Err(io::Error::other("the backup folder is inside this folder")),
        Ok(_) => {}
    }
    let name = path.file_name().ok_or_else(|| io::Error::other("no file name"))?;
    fs::create_dir_all(root)?;
    let stamp = crate::settings::now_secs();
    let mut n = 1;
    let dir = loop {
        let dir = root.join(if n == 1 { stamp.to_string() } else { format!("{stamp}-{n}") });
        match fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    };
    let to = dir.join(name);
    crate::foldercmp::copy_recursive(path, &to)?;
    // an item that is itself called where.txt keeps its name
    let note = if name.eq_ignore_ascii_case("where.txt") { "came-from.txt" } else { "where.txt" };
    fs::write(dir.join(note), path.display().to_string())?;
    Ok(Some(to))
}

/// Whether `child` is `parent` or somewhere under it, following what exists on disk.
fn inside(child: &Path, parent: &Path) -> bool {
    let real = |p: &Path| {
        p.ancestors()
            .find_map(|d| fs::canonicalize(d).ok().map(|c| c.join(p.strip_prefix(d).unwrap_or(Path::new("")))))
            .unwrap_or_else(|| p.to_path_buf())
    };
    real(child).starts_with(real(parent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_files_and_folders_without_overwriting_earlier_copies() {
        let dir = std::env::temp_dir().join(format!("dw-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("work/sub")).unwrap();
        let file = dir.join("work/sub/a.txt");
        fs::write(&file, "one").unwrap();
        let store = dir.join("store").display().to_string();

        assert_eq!(before(&file, false, &store).unwrap(), None);
        let first = before(&file, true, &store).unwrap().unwrap();
        fs::write(&file, "two").unwrap();
        let second = before(&file, true, &store).unwrap().unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(fs::read_to_string(&second).unwrap(), "two");

        let whole = before(&dir.join("work"), true, &store).unwrap().unwrap();
        assert_eq!(fs::read_to_string(whole.join("sub/a.txt")).unwrap(), "two");
        assert_eq!(before(&dir.join("missing"), true, &store).unwrap(), None);

        // a backup folder inside what is being kept, or not a full path, stops the change
        assert!(before(&dir.join("work"), true, &dir.join("work/store").display().to_string()).is_err());
        assert!(before(&file, true, "relative/folder").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
