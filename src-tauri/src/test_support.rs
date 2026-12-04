//! Shared fixture for tests that need a repository with some history.
//!
//! Built once per test process in a temporary directory, so `cargo test`
//! works on a fresh checkout with no setup step. The history:
//!   initial -> file1 -> (feature-branch: feature) -> file2 -> merge -> post-merge
//! plus tag v0.1.0, an unstaged change to file1.txt and an untracked
//! unstaged.txt. Timestamps are fixed so commit order is deterministic.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// Path of the fixture repository. Read-only: tests that change it must
/// clone it first.
pub fn fixture_repo() -> &'static Path {
    // A static is never dropped, so the directory outlives every test; it is
    // left for the OS to clean like any other temp file.
    static FIXTURE: OnceLock<tempfile::TempDir> = OnceLock::new();
    FIXTURE.get_or_init(build).path()
}

fn git(repo: &Path, args: &[&str], at: Option<u64>) {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo).args(args);
    for (k, v) in [
        ("GIT_AUTHOR_NAME", "Test User"),
        ("GIT_AUTHOR_EMAIL", "test@test.com"),
        ("GIT_COMMITTER_NAME", "Test User"),
        ("GIT_COMMITTER_EMAIL", "test@test.com"),
    ] {
        cmd.env(k, v);
    }
    if let Some(ts) = at {
        let date = format!("@{ts} +0000");
        cmd.env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date);
    }
    let out = cmd.output().expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write(repo: &Path, name: &str, content: &str) {
    std::fs::write(repo.join(name), content).unwrap();
}

fn commit(repo: &Path, file: &str, content: &str, msg: &str, at: u64) {
    write(repo, file, content);
    git(repo, &["add", file], None);
    git(repo, &["commit", "-q", "-m", msg], Some(at));
}

fn build() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("gitferrum-fixture-")
        .tempdir()
        .unwrap();
    let r = dir.path();
    git(r, &["init", "-q", "-b", "main"], None);
    for (k, v) in [
        ("user.name", "Test User"),
        ("user.email", "test@test.com"),
        ("commit.gpgsign", "false"),
        ("tag.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(r, &["config", k, v], None);
    }

    commit(
        r,
        "README.md",
        "# Test repo\n",
        "Initial commit",
        1_700_000_000,
    );
    commit(r, "file1.txt", "line 1\n", "Add file1", 1_700_000_100);
    git(r, &["checkout", "-q", "-b", "feature-branch"], None);
    commit(
        r,
        "feature.txt",
        "feature work\n",
        "Add feature",
        1_700_000_200,
    );
    git(r, &["checkout", "-q", "main"], None);
    commit(r, "file2.txt", "line 2\n", "Add file2", 1_700_000_300);
    git(
        r,
        &[
            "merge",
            "-q",
            "--no-ff",
            "feature-branch",
            "-m",
            "Merge feature-branch",
        ],
        Some(1_700_000_400),
    );
    git(r, &["tag", "v0.1.0"], None);
    commit(
        r,
        "file3.txt",
        "after merge\n",
        "Post-merge commit",
        1_700_000_500,
    );

    // Working tree state expected by the status/diff tests.
    write(r, "file1.txt", "line 1\nmodified line\n");
    write(r, "unstaged.txt", "untracked\n");
    dir
}
