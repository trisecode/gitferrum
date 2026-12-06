//! A pull request's title and description from the branch's commits and
//! diff against the base, following the repository's template if any.

use super::{check_size, language_name, Task, DIFF_ARGS};
use crate::error::AppError;
use crate::git::operation::git_ok;
use std::path::Path;

/// Commits listed in the prompt (their subjects and bodies).
const MAX_COMMITS: usize = 50;

/// Where forges look for a pull / merge request template.
const TEMPLATES: &[&str] = &[
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "pull_request_template.md",
    "PULL_REQUEST_TEMPLATE.md",
    "docs/pull_request_template.md",
    "docs/PULL_REQUEST_TEMPLATE.md",
    ".gitlab/merge_request_templates/Default.md",
    ".gitlab/merge_request_templates/default.md",
    ".bitbucket/pull_request_template.md",
];

fn system(language: Option<&str>) -> String {
    let lang = match language.and_then(language_name) {
        Some(name) => format!("Write in {name}."),
        None => "Write in the language the branch's commit messages use.".into(),
    };
    format!(
        "You write pull request titles and descriptions. Reply with the title on the first line \
(at most 72 characters, no prefix such as \"Title:\" and no Markdown heading), then a blank line, \
then the description in Markdown. The description says what the change does and why, what a \
reviewer should look at, and how it was or can be tested, in short paragraphs or lists; do not \
list every file or restate the diff line by line. When a template is given, fill in its sections \
instead and leave checkboxes you cannot know unchecked. No code fences around the reply. {lang}"
    )
}

/// The base to compare with: the remote's branch when it is known, else the local one.
fn base_ref(repo: &Path, remote: &str, base: &str) -> Result<String, AppError> {
    if base.starts_with('-') || remote.starts_with('-') {
        return Err(AppError::Other("Invalid branch".into()));
    }
    let remote_ref = format!("{remote}/{base}");
    for r in [remote_ref.as_str(), base] {
        if git_ok(
            repo,
            &["rev-parse", "--verify", "-q", &format!("{r}^{{commit}}")],
        )
        .is_ok()
        {
            return Ok(r.to_string());
        }
    }
    Err(AppError::Other(format!("Unknown base branch '{base}'")))
}

fn template(repo: &Path) -> Option<String> {
    TEMPLATES.iter().find_map(|t| {
        std::fs::read_to_string(repo.join(t))
            .ok()
            .filter(|s| !s.trim().is_empty())
    })
}

pub fn prompt(
    repo: &Path,
    remote: &str,
    base: &str,
    hint: Option<&str>,
    allow_large: bool,
) -> Result<String, AppError> {
    let base = base_ref(repo, remote, base)?;
    let range = format!("{base}..HEAD");
    let count = format!("-n{MAX_COMMITS}");
    let commits = git_ok(
        repo,
        &[
            "log",
            &count,
            "--no-merges",
            "--format=- %s%n%b",
            &range,
            "--",
        ],
    )?;
    if commits.trim().is_empty() {
        return Err(super::ai_err(
            "ai-nothing-staged",
            format!("No commits ahead of {base}"),
        ));
    }
    // Against the merge base: only what the branch itself changes.
    let three_dot = format!("{base}...HEAD");
    let mut args = vec!["diff"];
    args.extend(DIFF_ARGS);
    args.push(&three_dot);
    let mut stat_args = args.clone();
    stat_args.push("--stat");
    let stat = git_ok(repo, &stat_args)?;
    let diff = git_ok(repo, &args)?;
    check_size(&diff, allow_large)?;
    let branch = git_ok(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();

    let mut out = format!(
        "<branch>{}</branch>\n<base>{base}</base>\n<commits>\n{commits}</commits>\n",
        branch.trim()
    );
    out += &format!("<files>\n{stat}</files>\n<diff>\n{diff}</diff>\n");
    if let Some(t) = template(repo) {
        out += &format!("<template>\n{t}\n</template>\n");
    }
    if let Some(h) = hint.map(str::trim).filter(|h| !h.is_empty()) {
        out += &format!("<developer_note>{h}</developer_note>\n");
    }
    out += "Write the pull request title and description.";
    Ok(out)
}

pub struct PrOptions<'a> {
    pub remote: &'a str,
    pub base: &'a str,
    pub hint: Option<&'a str>,
    /// A language code; `None` follows the commits.
    pub language: Option<&'a str>,
    pub allow_large: bool,
}

pub fn task(repo: &Path, o: &PrOptions) -> Result<Task, AppError> {
    Ok(Task {
        system: system(o.language),
        prompt: prompt(repo, o.remote, o.base, o.hint, o.allow_large)?,
        short: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn describes_the_branch_against_its_base() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "one\n", "base work");
        git_run(repo, &["checkout", "-q", "-b", "feature"]);
        commit_file(repo, "a.txt", "one\ntwo\n", "feat: add two");
        commit_file(repo, "b.txt", "bee\n", "feat: add b");
        // main moves on: its change is not part of the branch.
        git_run(repo, &["checkout", "-q", "main"]);
        commit_file(repo, "c.txt", "sea\n", "main only");
        git_run(repo, &["checkout", "-q", "feature"]);

        let p = prompt(repo, "origin", "main", Some("closes #9"), false).unwrap();
        // No origin/main here: the local branch is the base.
        assert!(p.contains("<base>main</base>"));
        assert!(p.contains("<branch>feature</branch>"));
        assert!(p.contains("- feat: add two") && p.contains("- feat: add b"));
        assert!(!p.contains("base work") && !p.contains("main only"));
        assert!(p.contains("+two") && p.contains("+bee"));
        assert!(!p.contains("+sea"));
        assert!(p.contains("<developer_note>closes #9</developer_note>"));
        assert!(!p.contains("<template>"));

        std::fs::create_dir_all(repo.join(".github")).unwrap();
        std::fs::write(
            repo.join(".github/pull_request_template.md"),
            "## Summary\n\n## Testing\n- [ ] Tests\n",
        )
        .unwrap();
        let p = prompt(repo, "origin", "main", None, false).unwrap();
        assert!(p.contains("<template>\n## Summary"));

        assert!(prompt(repo, "origin", "nope", None, false).is_err());
        assert!(prompt(repo, "origin", "--output=x", None, false).is_err());
        // Nothing ahead of the base: nothing to describe.
        assert!(prompt(repo, "origin", "feature", None, false)
            .unwrap_err()
            .to_string()
            .starts_with("ai-nothing-staged"));

        let t = task(
            repo,
            &PrOptions {
                remote: "origin",
                base: "main",
                hint: None,
                language: Some("es"),
                allow_large: false,
            },
        )
        .unwrap();
        assert!(t.system.contains("Write in Spanish."));
        assert!(system(None).contains("commit messages use"));
    }
}
