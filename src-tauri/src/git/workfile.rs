//! Files of the working copy, read and written by the in-app editor.

use crate::error::AppError;
use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// Files larger than this open in an external editor instead.
const MAX_SIZE: u64 = 5 * 1024 * 1024;

#[derive(Debug, Serialize, PartialEq)]
pub struct WorkFile {
    /// The text, when the file exists and can be edited here.
    pub content: Option<String>,
    pub exists: bool,
    /// Not UTF-8 text (or holds NUL bytes).
    pub binary: bool,
    pub too_large: bool,
    pub size: u64,
    /// Changes whenever the file on disk does; a save checks it is unchanged.
    pub stamp: String,
}

/// `path` inside the working copy, refused when it leaves it or goes into `.git`.
fn resolve(repo: &Path, path: &str) -> Result<PathBuf, AppError> {
    let rel = Path::new(path);
    let bad = path.is_empty()
        || rel.is_absolute()
        || rel.components().any(|c| !matches!(c, Component::Normal(_)))
        || rel
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == ".git");
    if bad {
        return Err(AppError::Other("bad-path".into()));
    }
    let full = repo.join(rel);
    // A link in the way must not lead out of the repository.
    let root = repo.canonicalize()?;
    let mut probe = full.as_path();
    while !probe.exists() {
        match probe.parent() {
            Some(p) => probe = p,
            None => break,
        }
    }
    if probe.exists() && !probe.canonicalize()?.starts_with(&root) {
        return Err(AppError::Other("bad-path".into()));
    }
    Ok(full)
}

fn stamp_of(path: &Path) -> String {
    match path.metadata() {
        Ok(m) => {
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("{modified}-{}", m.len())
        }
        Err(_) => "missing".into(),
    }
}

/// The file as the editor needs it. A path that does not exist yet reads as
/// an empty new file.
pub fn read(repo: &Path, path: &str) -> Result<WorkFile, AppError> {
    let full = resolve(repo, path)?;
    if !full.exists() {
        return Ok(WorkFile {
            content: Some(String::new()),
            exists: false,
            binary: false,
            too_large: false,
            size: 0,
            stamp: stamp_of(&full),
        });
    }
    if full.is_dir() {
        return Err(AppError::Other("is-directory".into()));
    }
    let size = full.metadata()?.len();
    let stamp = stamp_of(&full);
    if size > MAX_SIZE {
        return Ok(WorkFile {
            content: None,
            exists: true,
            binary: false,
            too_large: true,
            size,
            stamp,
        });
    }
    let bytes = std::fs::read(&full)?;
    let text = (!bytes.contains(&0))
        .then(|| String::from_utf8(bytes).ok())
        .flatten();
    Ok(WorkFile {
        binary: text.is_none(),
        content: text,
        exists: true,
        too_large: false,
        size,
        stamp,
    })
}

/// Save `content`. With `expected`, refuses with `changed-on-disk` when the
/// file is no longer the one that was read. Returns the new stamp.
pub fn write(
    repo: &Path,
    path: &str,
    content: &str,
    expected: Option<&str>,
) -> Result<String, AppError> {
    let full = resolve(repo, path)?;
    if expected.is_some_and(|e| e != stamp_of(&full)) {
        return Err(AppError::Other("changed-on-disk".into()));
    }
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // In place, so the file keeps its permissions (an executable script stays one).
    std::fs::write(&full, content)?;
    Ok(stamp_of(&full))
}

/// Files to open: tracked, and untracked but not ignored.
pub fn list(repo: &Path) -> Result<Vec<String>, AppError> {
    let out = Command::new("git")
        .current_dir(repo)
        .args([
            "-c",
            "core.quotePath=false",
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    files.sort();
    files.dedup();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        Command::new("git")
            .current_dir(tmp.path())
            .args(["init", "-q"])
            .output()
            .unwrap();
        tmp
    }

    #[test]
    fn reads_writes_and_creates() {
        let tmp = repo();
        let r = tmp.path();
        std::fs::write(r.join("a.txt"), "uno\r\ndos\r\n").unwrap();
        let f = read(r, "a.txt").unwrap();
        assert_eq!(f.content.as_deref(), Some("uno\r\ndos\r\n"));
        assert!(f.exists && !f.binary);

        let stamp = write(r, "a.txt", "tres\n", Some(&f.stamp)).unwrap();
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "tres\n");
        assert_eq!(read(r, "a.txt").unwrap().stamp, stamp);

        let new = read(r, "src/new.rs").unwrap();
        assert!(!new.exists);
        write(r, "src/new.rs", "fn main() {}\n", Some(&new.stamp)).unwrap();
        assert!(r.join("src/new.rs").is_file());
        assert_eq!(list(r).unwrap(), vec!["a.txt", "src/new.rs"]);
    }

    #[test]
    fn refuses_to_overwrite_a_file_changed_on_disk() {
        let tmp = repo();
        let r = tmp.path();
        std::fs::write(r.join("a.txt"), "1\n").unwrap();
        let f = read(r, "a.txt").unwrap();
        std::fs::write(r.join("a.txt"), "changed elsewhere\n").unwrap();
        let err = write(r, "a.txt", "mine\n", Some(&f.stamp)).unwrap_err();
        assert_eq!(err.to_string(), "changed-on-disk");
        // Overwriting on purpose.
        write(r, "a.txt", "mine\n", None).unwrap();
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "mine\n");
    }

    #[test]
    fn binary_and_paths_outside() {
        let tmp = repo();
        let r = tmp.path();
        std::fs::write(r.join("img.bin"), [0u8, 159, 146, 150]).unwrap();
        let f = read(r, "img.bin").unwrap();
        assert!(f.binary && f.content.is_none());
        for bad in ["../x", "/etc/passwd", ".git/config", "a/../../x", ""] {
            assert_eq!(read(r, bad).unwrap_err().to_string(), "bad-path", "{bad}");
        }
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(outside.path(), r.join("out")).unwrap();
            assert_eq!(
                write(r, "out/x.txt", "no", None).unwrap_err().to_string(),
                "bad-path"
            );
        }
    }
}
