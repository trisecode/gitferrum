//! A new repository: `git init` in a folder (made if missing), optionally
//! with a first commit holding a README, so the graph has a start.

use crate::error::AppError;
use std::path::Path;
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) -> Result<Output, AppError> {
    Ok(Command::new("git").current_dir(dir).args(args).output()?)
}

fn failed(out: &Output) -> AppError {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    AppError::Git(if err.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        err
    })
}

/// Whether `dir` is itself the top of a repository (not just inside one).
fn is_repo_root(dir: &Path) -> bool {
    dir.join(".git").exists()
}

pub struct InitOptions<'a> {
    /// The first branch.
    pub branch: &'a str,
    /// Make a first commit with a README (left as is if one exists).
    pub readme: bool,
}

/// Make `dir` a repository. Errs if it already is one, or the branch name
/// is not valid. When the first commit cannot be made (no name or email
/// set, say), the repository stays: the answer is why there is no commit.
pub fn init(dir: &Path, o: &InitOptions) -> Result<Option<String>, AppError> {
    let branch = o.branch.trim();
    if branch.is_empty() || branch.starts_with('-') {
        return Err(AppError::Other("Invalid branch name".into()));
    }
    if is_repo_root(dir) {
        return Err(AppError::Other(
            "This folder is a repository already".into(),
        ));
    }
    std::fs::create_dir_all(dir)?;
    let check = git(dir, &["check-ref-format", "--branch", branch])?;
    if !check.status.success() {
        return Err(AppError::Other("Invalid branch name".into()));
    }
    // -c init.defaultBranch works with every git; -b needs 2.28.
    let out = git(
        dir,
        &["-c", &format!("init.defaultBranch={branch}"), "init", "-q"],
    )?;
    if !out.status.success() {
        return Err(failed(&out));
    }
    Ok(o.readme
        .then(|| first_commit(dir).err().map(|e| e.to_string()))
        .flatten())
}

/// A README (kept if there is one) committed as "Initial commit".
fn first_commit(dir: &Path) -> Result<(), AppError> {
    let readme = dir.join("README.md");
    if !readme.exists() {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        std::fs::write(&readme, format!("# {name}\n"))?;
    }
    let add = git(dir, &["add", "--", "README.md"])?;
    if !add.status.success() {
        return Err(failed(&add));
    }
    let commit = git(dir, &["commit", "-q", "-m", "Initial commit"])?;
    if !commit.status.success() {
        return Err(failed(&commit));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::graph::{build_filtered_graph, GraphFilter};
    use crate::git::operation::tests::run;
    use std::fs;

    /// Commits in tests need a name and email whatever the machine has.
    fn identity(dir: &Path) {
        run(dir, &["config", "user.name", "Test User"]);
        run(dir, &["config", "user.email", "test@test.com"]);
        run(dir, &["config", "commit.gpgsign", "false"]);
    }

    #[test]
    fn makes_a_folder_a_repository_with_a_first_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("new project");
        init(
            &dir,
            &InitOptions {
                branch: "trunk",
                readme: false,
            },
        )
        .unwrap();
        identity(&dir);
        first_commit(&dir).unwrap();
        assert_eq!(run(&dir, &["branch", "--show-current"]), "trunk");
        assert_eq!(run(&dir, &["log", "--format=%s"]), "Initial commit");
        assert_eq!(
            fs::read_to_string(dir.join("README.md")).unwrap(),
            "# new project\n"
        );
        let graph = build_filtered_graph(&dir, 0, 50, &GraphFilter::default()).unwrap();
        assert_eq!(graph.nodes.len(), 1);

        // A second time: it is a repository already.
        let again = init(
            &dir,
            &InitOptions {
                branch: "main",
                readme: false,
            },
        );
        assert!(again.is_err());
    }

    #[test]
    fn an_empty_repository_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("notes.txt"), "kept\n").unwrap();
        init(
            dir,
            &InitOptions {
                branch: "main",
                readme: false,
            },
        )
        .unwrap();
        assert!(!dir.join("README.md").exists());
        let status = crate::git::status::get_status(dir).unwrap();
        assert!(status.untracked.iter().any(|f| f == "notes.txt"));
        let graph = build_filtered_graph(dir, 0, 50, &GraphFilter::default()).unwrap();
        assert!(graph.nodes.is_empty());
    }

    #[test]
    fn refuses_bad_branch_names() {
        let tmp = tempfile::tempdir().unwrap();
        for bad in ["", "-x", "a..b", "has space"] {
            let r = init(
                tmp.path(),
                &InitOptions {
                    branch: bad,
                    readme: false,
                },
            );
            assert!(r.is_err(), "{bad:?}");
        }
        assert!(!tmp.path().join(".git").exists());
    }
}
