//! A review of what the next commit holds, before it is made: likely bugs,
//! leftovers such as debug output, and secrets about to be committed.

use super::{ai_err, language_name, pending_diff, Task};
use crate::error::AppError;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

fn system(language: &str) -> String {
    format!(
        "You review a change a developer is about to commit. Look only at the lines the diff adds \
or changes and report what is worth fixing before committing: likely bugs and broken logic, \
secrets or credentials (keys, tokens, passwords, private URLs), leftover debugging (print or \
console statements, commented-out code, focused or skipped tests), unfinished work (TODOs added, \
placeholder values) and risky changes a reviewer would question. Skip style and naming nitpicks \
and anything you are unsure of; a short list of real problems beats a long one. \
Reply only with one element per finding, most important first, in this form:\n\
<finding severity=\"high|medium|low\" file=\"path/as/in/the/diff\" line=\"line number in the new file\">\
what is wrong and how to fix it, in one or two sentences</finding>\n\
high: a bug, a secret or data loss; medium: should be fixed before committing; low: worth a look. \
Leave out file or line when they do not apply. When there is nothing worth reporting, reply with \
<no_findings/> only. Write the findings in {language}."
    )
}

pub fn task(
    repo: &Path,
    paths: &[String],
    locale: Option<&str>,
    allow_large: bool,
) -> Result<Task, AppError> {
    let (stat, diff) = pending_diff(repo, paths, allow_large)?;
    Ok(Task {
        system: system(locale.and_then(language_name).unwrap_or("English")),
        prompt: format!(
            "<files>\n{stat}</files>\n<diff>\n{diff}</diff>\nReview this change before it is committed."
        ),
        short: false,
    })
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = start + tag[start..].find('"')?;
    Some(tag[start..end].trim().to_string()).filter(|v| !v.is_empty())
}

/// The findings in a reply; empty when the model found nothing.
pub fn parse(reply: &str) -> Result<Vec<Finding>, AppError> {
    let mut found = Vec::new();
    let mut rest = reply;
    while let Some(at) = rest.find("<finding") {
        rest = &rest[at + "<finding".len()..];
        let Some(open_end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..open_end];
        let body = &rest[open_end + 1..];
        let Some(close) = body.find("</finding>") else {
            break;
        };
        let message = body[..close].trim().to_string();
        rest = &body[close + "</finding>".len()..];
        if message.is_empty() {
            continue;
        }
        let severity = match attr(tag, "severity").as_deref() {
            Some("high") => Severity::High,
            Some("low") => Severity::Low,
            _ => Severity::Medium,
        };
        found.push(Finding {
            severity,
            file: attr(tag, "file"),
            line: attr(tag, "line").and_then(|l| l.parse().ok()),
            message,
        });
    }
    if found.is_empty() && !reply.contains("<no_findings") {
        return Err(ai_err(
            "ai-error",
            "The review came back in a form the app could not read. Try again.",
        ));
    }
    // Most important first, whatever order the model used.
    found.sort_by_key(|f| f.severity as u8);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn reviews_what_the_commit_will_hold() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.py", "x = 1\n", "first");
        std::fs::write(repo.join("a.py"), "x = 1\nprint('debug')\n").unwrap();
        std::fs::write(repo.join("b.py"), "KEY = 'sk-123'\n").unwrap();
        let err = task(repo, &[], None, false).err().unwrap();
        assert!(err.to_string().starts_with("ai-nothing-staged"));
        let t = task(repo, &["a.py".into(), "b.py".into()], Some("es"), false).unwrap();
        assert!(t.prompt.contains("+print('debug')"));
        assert!(t.prompt.contains("+KEY = 'sk-123'"));
        assert!(t.system.contains("in Spanish"));
        // Nothing was staged.
        git_run(repo, &["diff", "--cached", "--quiet"]);
    }

    #[test]
    fn reads_findings_most_important_first() {
        let reply =
            "<finding severity=\"low\" file=\"a.py\" line=\"2\">Debug print left in.</finding>\n\
<finding severity=\"high\" file=\"b.py\" line=\"1\">An API key is committed.</finding>\n\
<finding severity=\"odd\">Unclear.</finding>\n<finding severity=\"low\"></finding>";
        let f = parse(reply).unwrap();
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].severity, Severity::High);
        assert_eq!(f[0].file.as_deref(), Some("b.py"));
        assert_eq!(f[0].line, Some(1));
        assert_eq!(f[1].severity, Severity::Medium);
        assert_eq!(f[1].file, None);
        assert_eq!(f[2].message, "Debug print left in.");

        assert_eq!(parse("<no_findings/>").unwrap(), vec![]);
        assert!(parse("Looks good to me!").is_err());
    }
}
