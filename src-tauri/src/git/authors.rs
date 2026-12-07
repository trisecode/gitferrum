//! The people who have written in a repository, to pick co-authors from:
//! commit authors and the co-authors already credited in commit messages,
//! by how often they appear (mailmap applied).

use crate::error::AppError;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

/// How many recent commits are looked at.
const SCAN: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Author {
    pub name: String,
    pub email: String,
    /// Commits they wrote or co-wrote, among those looked at.
    pub commits: u32,
}

/// `Name <email>` → (name, email).
fn parse_ident(s: &str) -> Option<(String, String)> {
    let s = s.trim();
    let open = s.rfind('<')?;
    let close = s[open..].find('>')? + open;
    let name = s[..open].trim();
    let email = s[open + 1..close].trim();
    (!email.is_empty() && email.contains('@')).then(|| {
        (
            if name.is_empty() { email } else { name }.to_string(),
            email.to_string(),
        )
    })
}

/// Everyone who wrote or co-wrote a commit on any branch, most frequent
/// first; one entry per email (case ignored), under the newest name used.
pub fn authors(repo: &Path) -> Result<Vec<Author>, AppError> {
    let out = Command::new("git")
        .current_dir(repo)
        .args([
            "--no-optional-locks",
            "log",
            "--all",
            &format!("-n{SCAN}"),
            "--format=%aN%x00%aE%x00%(trailers:key=Co-authored-by,valueonly,separator=%x01)%x1e",
        ])
        .output()?;
    if !out.status.success() {
        // An empty repository has no history yet.
        return Ok(vec![]);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut order: Vec<String> = Vec::new();
    let mut by_email: HashMap<String, Author> = HashMap::new();
    let mut add = |name: &str, email: &str| {
        let key = email.to_lowercase();
        if key.is_empty() {
            return;
        }
        by_email
            .entry(key.clone())
            .and_modify(|a| a.commits += 1)
            .or_insert_with(|| {
                order.push(key);
                Author {
                    name: name.to_string(),
                    email: email.to_string(),
                    commits: 1,
                }
            });
    };
    for record in text.split('\x1e') {
        let record = record.trim_start_matches('\n');
        let mut p = record.splitn(3, '\0');
        let (Some(name), Some(email)) = (p.next(), p.next()) else {
            continue;
        };
        add(name, email);
        for co in p.next().unwrap_or("").split('\x01') {
            if let Some((n, e)) = parse_ident(co) {
                if !e.eq_ignore_ascii_case(email) {
                    add(&n, &e);
                }
            }
        }
    }
    let mut list: Vec<Author> = order
        .into_iter()
        .filter_map(|k| by_email.remove(&k))
        .collect();
    // Stable: ties keep the newest first.
    list.sort_by_key(|a| std::cmp::Reverse(a.commits));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn lists_authors_and_co_authors_by_frequency() {
        let tmp = new_repo();
        let r = tmp.path();
        assert!(authors(r).unwrap().is_empty());
        commit_file(r, "a.txt", "1\n", "one");
        commit_file(r, "a.txt", "2\n", "two");
        std::fs::write(r.join("b.txt"), "b\n").unwrap();
        run(r, &["add", "b.txt"]);
        run(
            r,
            &[
                "-c",
                "user.name=Ana",
                "-c",
                "user.email=ana@example.com",
                "commit",
                "-q",
                "-m",
                "pair work\n\nCo-authored-by: Luis Pérez <luis@example.com>\nCo-authored-by: Test User <TEST@test.com>",
            ],
        );
        run(r, &["switch", "-q", "-c", "side"]);
        commit_file(
            r,
            "c.txt",
            "c\n",
            "side\n\nCo-authored-by: Luis Pérez <luis@example.com>",
        );

        let list = authors(r).unwrap();
        let names: Vec<(&str, u32)> = list.iter().map(|a| (a.name.as_str(), a.commits)).collect();
        assert_eq!(
            names,
            [("Test User", 4), ("Luis Pérez", 2), ("Ana", 1)],
            "{list:?}"
        );
        assert_eq!(parse_ident("x"), None);
        assert_eq!(
            parse_ident(" <a@b.c> "),
            Some(("a@b.c".into(), "a@b.c".into()))
        );
    }
}
