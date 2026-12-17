//! Reading and writing files: a size limit on the way in, and no half-written files on the way out.

use crate::model::MAX_FILE_BYTES;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// Read a text file, refusing anything too large to be a plan or a gallery.
pub fn read_limited(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|e| format!("Could not open the file: {e}"))?;
    let mut text = String::new();
    // Counted while reading, so a file that grows or does not report its size is caught too.
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text).map_err(|e| format!("Could not read the file: {e}"))?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err("The file is too large to open.".into());
    }
    Ok(text)
}

/// Write a file by filling a temporary one beside it and swapping that in, so a crash or a full
/// disk part way through leaves the old file as it was.
pub fn write_safely(path: &Path, bytes: impl AsRef<[u8]>) -> Result<(), String> {
    let bytes = bytes.as_ref();
    // Follow a link to the real file, so the swap does not replace the link itself.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let existing = fs::metadata(&target).ok();
    if existing.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err("the file is read-only".into());
    }
    if existing.as_ref().is_some_and(|m| !m.is_file()) {
        // Not a regular file (a pipe or a device, say): there is nothing to swap.
        return fs::write(&target, bytes).map_err(|e| e.to_string());
    }
    let (mut file, temp) = match temp_beside(&target) {
        Ok(t) => t,
        // A folder may allow changing its files but not adding new ones.
        Err(e) if e.kind() == ErrorKind::PermissionDenied && existing.is_some() => {
            return fs::write(&target, bytes).map_err(|e| e.to_string());
        }
        Err(e) => return Err(e.to_string()),
    };
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if let Some(m) = &existing {
            fs::set_permissions(&temp, m.permissions())?;
        }
        fs::rename(&temp, &target)
    })();
    result.map_err(|e| {
        let _ = fs::remove_file(&temp);
        e.to_string()
    })
}

/// A new, empty file in the same folder. It never opens one that is already there.
fn temp_beside(target: &Path) -> std::io::Result<(File, PathBuf)> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    for n in 0..100 {
        let temp = target.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(f) => return Ok((f, temp)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Rename a file that could not be read, so that nothing overwrites it. Returns its new place.
pub fn set_aside(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for n in 0..100 {
        let extra = if n == 0 { String::new() } else { format!("-{n}") };
        let to = path.with_file_name(format!("{stem}-damaged-{stamp}{extra}.json"));
        if !to.exists() {
            return fs::rename(path, &to).map(|()| to).map_err(|e| e.to_string());
        }
    }
    Err("no free name for the copy".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An empty folder of its own for one test.
    pub(crate) fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fplanbuilder-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a test folder");
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        fs::read_dir(dir).expect("lists").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn writing_creates_and_replaces_and_leaves_nothing_behind() {
        let dir = folder("write");
        let path = dir.join("plan.fplan");
        write_safely(&path, "a much longer first version").expect("creates");
        write_safely(&path, "second").expect("replaces");
        assert_eq!(fs::read_to_string(&path).expect("reads"), "second");
        assert_eq!(names(&dir), ["plan.fplan"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_read_only_file_is_not_replaced() {
        let dir = folder("readonly");
        let path = dir.join("plan.fplan");
        fs::write(&path, "keep").expect("writes");
        let writable = fs::metadata(&path).expect("metadata").permissions();
        let mut locked = writable.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).expect("locks");
        assert!(write_safely(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).expect("reads"), "keep");
        assert_eq!(names(&dir), ["plan.fplan"]);
        fs::set_permissions(&path, writable).expect("unlocks");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let dir = folder("large");
        let path = dir.join("huge.fplan");
        File::create(&path).and_then(|f| f.set_len(MAX_FILE_BYTES + 1)).expect("makes a large file");
        assert!(read_limited(&path).is_err_and(|e| e.contains("too large")));
        let _ = fs::remove_dir_all(dir);
    }
}
