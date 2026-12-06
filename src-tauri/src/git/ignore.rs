//! Ignoring files: a pattern added to the repository's `.gitignore`, and
//! optionally files git tracks taken out of the index (kept on disk).

use crate::error::AppError;
use std::path::Path;
use std::process::Command;

/// Add `pattern` as a line of `.gitignore` at the top of the working copy,
/// unless it is there already. Then stop tracking `untrack` (the files stay
/// on disk; their removal is staged). Returns whether the line was added.
pub fn ignore(repo: &Path, pattern: &str, untrack: &[String]) -> Result<bool, AppError> {
    let pattern = pattern.trim_start().trim_end_matches(['\r', '\n']);
    // Trailing spaces are dropped by git unless escaped: keep an escaped one.
    let pattern = if pattern.ends_with("\\ ") {
        pattern
    } else {
        pattern.trim_end()
    };
    if pattern.is_empty() || pattern.contains(['\n', '\r']) || pattern.starts_with('#') {
        return Err(AppError::Other("Invalid pattern".into()));
    }
    let file = repo.join(".gitignore");
    let current = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let added = !current.lines().any(|l| l.trim_end() == pattern);
    if added {
        let mut text = current;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(pattern);
        text.push('\n');
        std::fs::write(&file, text)?;
    }
    if !untrack.is_empty() {
        let out = Command::new("git")
            .current_dir(repo)
            .args(["rm", "-r", "-q", "--cached", "--ignore-unmatch", "--"])
            .args(untrack)
            .output()?;
        if !out.status.success() {
            return Err(AppError::Git(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};
    use std::fs;

    #[test]
    fn adds_a_pattern_once_and_hides_the_files() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "base");
        fs::write(r.join(".gitignore"), "node_modules/").unwrap();
        fs::write(r.join("debug.log"), "x\n").unwrap();
        fs::write(r.join("other.log"), "x\n").unwrap();

        assert!(ignore(r, "*.log\n", &[]).unwrap());
        assert!(!ignore(r, "*.log", &[]).unwrap());
        assert_eq!(
            fs::read_to_string(r.join(".gitignore")).unwrap(),
            "node_modules/\n*.log\n"
        );
        let status = run(r, &["status", "--porcelain", "--untracked-files=all"]);
        assert!(!status.contains(".log"), "{status}");

        assert!(ignore(r, "", &[]).is_err());
        assert!(ignore(r, "# note", &[]).is_err());
        assert!(ignore(r, "a\nb", &[]).is_err());
    }

    #[test]
    fn makes_a_gitignore_and_stops_tracking_a_file() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "base");
        commit_file(r, "secret.env", "KEY=1\n", "oops");

        assert!(ignore(r, "/secret.env", &["secret.env".into()]).unwrap());
        assert_eq!(
            fs::read_to_string(r.join(".gitignore")).unwrap(),
            "/secret.env\n"
        );
        // Kept on disk, its removal staged, and no longer listed as new.
        assert!(r.join("secret.env").exists());
        let status = run(r, &["status", "--porcelain", "--untracked-files=all"]);
        assert!(status.contains("D  secret.env"), "{status}");
        assert!(!status.contains("?? secret.env"), "{status}");
    }
}
