//! Patch files: commits written out as a patch (`git format-patch`), and a
//! patch read back in, either as commits (`git am`) or as changes to the
//! working copy (`git apply`).

use crate::error::AppError;
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Larger patch files are refused (a patch is text; this is a mistake).
const MAX_PATCH_BYTES: u64 = 50 * 1024 * 1024;

fn git(repo: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<Output, AppError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .env("GIT_EDITOR", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Some(input) = stdin else {
        return Ok(cmd.stdin(Stdio::null()).output()?);
    };
    let mut child = cmd.stdin(Stdio::piped()).spawn()?;
    // Written from another thread: git may answer before reading it all.
    let mut pipe = child.stdin.take().expect("stdin is piped");
    let input = input.to_vec();
    let writer = std::thread::spawn(move || pipe.write_all(&input));
    let out = child.wait_with_output()?;
    let _ = writer.join();
    Ok(out)
}

fn failed(out: &Output) -> AppError {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    AppError::Git(if err.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        err
    })
}

fn is_oid(s: &str) -> bool {
    (4..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The commits as one patch, in the order given (pass the oldest first, so
/// it applies from top to bottom). Each keeps its message and author.
pub fn format(repo: &Path, oids: &[String]) -> Result<String, AppError> {
    if oids.is_empty() || !oids.iter().all(|o| is_oid(o)) {
        return Err(AppError::Other("Invalid commits".into()));
    }
    let mut out = String::new();
    for oid in oids {
        let o = git(
            repo,
            &["format-patch", "--stdout", "--no-signature", "-1", oid],
            None,
        )?;
        if !o.status.success() {
            return Err(failed(&o));
        }
        out.push_str(&String::from_utf8_lossy(&o.stdout));
    }
    Ok(out)
}

/// Write the commits' patch to `dest`.
pub fn save(repo: &Path, oids: &[String], dest: &Path) -> Result<(), AppError> {
    let text = format(repo, oids)?;
    std::fs::write(dest, text)?;
    Ok(())
}

/// The patch to read: a file, or text (pasted).
pub fn read_source(path: Option<&str>, text: Option<&str>) -> Result<Vec<u8>, AppError> {
    let mut patch = read_raw(path, text)?;
    // Pasted text often loses the final newline; git needs it.
    if !patch.is_empty() && !patch.ends_with(b"\n") {
        patch.push(b'\n');
    }
    Ok(patch)
}

fn read_raw(path: Option<&str>, text: Option<&str>) -> Result<Vec<u8>, AppError> {
    match (path, text) {
        (Some(p), _) => {
            let meta = std::fs::metadata(p)?;
            if meta.len() > MAX_PATCH_BYTES {
                return Err(AppError::Other("The file is too large for a patch".into()));
            }
            Ok(std::fs::read(p)?)
        }
        (None, Some(t)) => Ok(t.as_bytes().to_vec()),
        (None, None) => Err(AppError::Other("No patch given".into())),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PatchFile {
    pub path: String,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatchInfo {
    /// Subjects of the commits inside (a `format-patch` file); empty for a
    /// plain diff, which can only be applied to the working copy.
    pub commits: Vec<String>,
    pub files: Vec<PatchFile>,
    /// Whether it applies to the working copy as it is now.
    pub applies: bool,
    /// Why it does not, as git says it.
    pub problem: Option<String>,
}

/// Subjects of the mails in a `format-patch` file, "[PATCH 1/2]" removed.
fn subjects(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    let mut in_headers = false;
    while let Some(line) = lines.next() {
        if line.starts_with("From ") && line.len() > 45 {
            in_headers = true;
            continue;
        }
        if in_headers && line.is_empty() {
            in_headers = false;
            continue;
        }
        if let Some(s) = line.strip_prefix("Subject: ").filter(|_| in_headers) {
            // Long subjects are folded onto indented lines.
            let mut subject = s.to_string();
            while let Some(next) = lines.peek().filter(|l| l.starts_with([' ', '\t'])) {
                subject.push(' ');
                subject.push_str(next.trim());
                lines.next();
            }
            let subject = match subject.strip_prefix('[') {
                Some(rest) if subject.starts_with("[PATCH") => {
                    rest.split_once("] ").map_or(rest, |(_, s)| s).to_string()
                }
                _ => subject,
            };
            out.push(subject);
        }
    }
    out
}

pub fn inspect(repo: &Path, patch: &[u8]) -> Result<PatchInfo, AppError> {
    let numstat = git(repo, &["apply", "--numstat", "-"], Some(patch))?;
    if !numstat.status.success() {
        return Err(AppError::Other(format!(
            "Not a patch git can read: {}",
            failed(&numstat)
        )));
    }
    let mut files: Vec<PatchFile> = Vec::new();
    for line in String::from_utf8_lossy(&numstat.stdout).lines() {
        let mut p = line.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (p.next(), p.next(), p.next()) else {
            continue;
        };
        // "-" for binary files.
        let (added, removed) = (a.parse().unwrap_or(0), r.parse().unwrap_or(0));
        match files.iter_mut().find(|f| f.path == path) {
            Some(f) => {
                f.added += added;
                f.removed += removed;
            }
            None => files.push(PatchFile {
                path: path.to_string(),
                added,
                removed,
            }),
        }
    }
    if files.is_empty() {
        return Err(AppError::Other("The patch changes no file".into()));
    }
    let check = git(repo, &["apply", "--check", "-"], Some(patch))?;
    Ok(PatchInfo {
        commits: subjects(&String::from_utf8_lossy(patch)),
        files,
        applies: check.status.success(),
        problem: (!check.status.success()).then(|| failed(&check).to_string()),
    })
}

/// Apply a patch: as commits (`git am --3way`, all or nothing) or to the
/// working copy (`git apply --3way`, which leaves conflict markers where it
/// cannot apply cleanly).
pub fn apply(repo: &Path, patch: &[u8], as_commits: bool) -> Result<(), AppError> {
    if as_commits {
        let out = git(repo, &["am", "--3way", "--keep-cr"], Some(patch))?;
        if !out.status.success() {
            let err = failed(&out);
            // Leave nothing half done.
            let _ = git(repo, &["am", "--abort"], None);
            return Err(err);
        }
        return Ok(());
    }
    // --3way needs the blobs the patch names; plain apply works without.
    let plain = git(repo, &["apply", "--check", "-"], Some(patch))?;
    let args: &[&str] = if plain.status.success() {
        &["apply", "-"]
    } else {
        &["apply", "--3way", "-"]
    };
    let out = git(repo, args, Some(patch))?;
    if !out.status.success() {
        return Err(failed(&out));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};
    use std::fs;

    #[test]
    fn writes_commits_and_reads_them_back_as_commits() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        commit_file(r, "a.txt", "1\n2\n", "feat: two");
        commit_file(
            r,
            "b.txt",
            "bee\n",
            "feat: a long subject that goes on and on and on past the folding width",
        );
        let two = run(r, &["rev-parse", "HEAD~1"]).trim().to_string();
        let bee = run(r, &["rev-parse", "HEAD"]).trim().to_string();
        let text = format(r, &[two.clone(), bee.clone()]).unwrap();
        let dest = r.join("../out.patch");
        save(r, &[two, bee], &dest).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), text);

        run(r, &["reset", "-q", "--hard", "HEAD~2"]);
        let info = inspect(r, text.as_bytes()).unwrap();
        assert_eq!(
            info.commits,
            [
                "feat: two",
                "feat: a long subject that goes on and on and on past the folding width"
            ]
        );
        let names: Vec<_> = info.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["a.txt", "b.txt"]);
        assert_eq!((info.files[0].added, info.files[0].removed), (1, 0));
        assert!(info.applies && info.problem.is_none());

        apply(r, text.as_bytes(), true).unwrap();
        let log = run(r, &["log", "--format=%s", "-3"]);
        assert!(log.starts_with("feat: a long subject"));
        assert!(log.contains("feat: two"));
        assert_eq!(fs::read_to_string(r.join("b.txt")).unwrap(), "bee\n");

        assert!(format(r, &[]).is_err());
        assert!(format(r, &["--output=x".into()]).is_err());
    }

    #[test]
    fn applies_a_plain_diff_to_the_working_copy() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "one\ntwo\n", "base");
        fs::write(r.join("a.txt"), "one\nTWO\n").unwrap();
        let diff = run(r, &["diff"]);
        run(r, &["checkout", "-q", "--", "a.txt"]);

        // As pasted: without its final newline.
        let diff = read_source(None, Some(diff.trim_end())).unwrap();
        let diff = String::from_utf8(diff).unwrap();
        let info = inspect(r, diff.as_bytes()).unwrap();
        assert!(info.commits.is_empty());
        assert!(info.applies);
        apply(r, diff.as_bytes(), false).unwrap();
        assert_eq!(fs::read_to_string(r.join("a.txt")).unwrap(), "one\nTWO\n");
        // Nothing committed: only the working copy changed.
        assert_eq!(run(r, &["log", "--format=%s"]).trim(), "base");

        // Applied already: it no longer applies, and says why.
        let again = inspect(r, diff.as_bytes()).unwrap();
        assert!(!again.applies && again.problem.is_some());
        assert!(inspect(r, b"hello, not a patch\n").is_err());
    }

    #[test]
    fn a_failed_am_leaves_nothing_behind() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        commit_file(r, "a.txt", "1\n2\n", "two");
        let text = format(r, &[run(r, &["rev-parse", "HEAD"]).trim().to_string()]).unwrap();
        run(r, &["reset", "-q", "--hard", "HEAD~1"]);
        commit_file(r, "a.txt", "something else\n", "diverge");

        assert!(apply(r, text.as_bytes(), true).is_err());
        assert!(!r.join(".git/rebase-apply").exists());
        assert_eq!(run(r, &["log", "--format=%s", "-1"]).trim(), "diverge");
        assert!(run(r, &["status", "--porcelain"]).trim().is_empty());
    }

    #[test]
    fn reads_a_file_or_text() {
        assert_eq!(read_source(None, Some("x")).unwrap(), b"x\n");
        assert_eq!(read_source(None, Some("x\n")).unwrap(), b"x\n");
        assert!(read_source(None, None).is_err());
        assert!(read_source(Some("/nonexistent/x.patch"), None).is_err());
    }
}
