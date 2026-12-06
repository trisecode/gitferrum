//! One message for commits being squashed together in an interactive rebase.

use super::{check_size, commit_system, Task, DIFF_ARGS};
use crate::error::AppError;
use crate::git::operation::git_ok;
use std::path::Path;

/// `oids` in the order they are folded together (the first one receives
/// the others); `language` as for commit messages.
pub fn task(
    repo: &Path,
    oids: &[String],
    language: Option<&str>,
    allow_large: bool,
) -> Result<Task, AppError> {
    if oids.len() < 2 {
        return Err(AppError::Other(
            "Squashing needs at least two commits".into(),
        ));
    }
    let mut commits = String::new();
    for oid in oids {
        if oid.starts_with('-') || !oid.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(AppError::Other("Invalid commit".into()));
        }
        let mut args = vec![
            "show",
            "--format=<message>%n%B</message>",
            "--stat",
            "--patch",
        ];
        args.extend(DIFF_ARGS);
        args.push(oid);
        args.push("--");
        commits += &format!("<commit>\n{}</commit>\n", git_ok(repo, &args)?);
    }
    check_size(&commits, allow_large)?;
    let recent =
        git_ok(repo, &["log", "-n", "10", "--no-merges", "--format=%s"]).unwrap_or_default();
    let mut prompt = String::new();
    if !recent.trim().is_empty() {
        prompt += &format!("<recent_commit_subjects>\n{recent}</recent_commit_subjects>\n");
    }
    prompt += &commits;
    prompt += "These commits are being squashed into one. Write the commit message for their combined change.";
    Ok(Task {
        system: format!(
            "{} The changes come as several commits that are being squashed into one: \
write a single message for their combined effect, not a list of the commits; \
drop what a later commit undid and fixups' own messages (\"fix typo\", \"wip\").",
            commit_system(language)
        ),
        prompt,
        short: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn shows_each_commit_with_its_message() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "one\n", "feat: add a");
        commit_file(repo, "a.txt", "one\ntwo\n", "wip");
        let oids: Vec<String> = git_run(repo, &["log", "--reverse", "--format=%H", "-2"])
            .lines()
            .map(str::to_string)
            .collect();
        let t = task(repo, &oids, Some("es"), false).unwrap();
        assert!(t.prompt.contains("<message>\nfeat: add a"));
        assert!(t.prompt.contains("<message>\nwip"));
        assert!(t.prompt.contains("+two"));
        assert!(t.prompt.find("feat: add a").unwrap() < t.prompt.find("<message>\nwip").unwrap());
        assert!(t.system.contains("squashed into one") && t.system.contains("in Spanish"));
        assert!(task(repo, &oids[..1], None, false).is_err());
        assert!(task(repo, &["--output=x".into(), oids[0].clone()], None, false).is_err());
    }
}
