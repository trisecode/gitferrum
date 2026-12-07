//! Who commits: identity and signing settings (per repository or global),
//! profiles that set them in one go, and signature verification.

use crate::error::AppError;
use crate::git::operation::git;
use std::path::Path;

/// Config keys a profile writes. Clearing a profile unsets them locally so
/// the global values apply again.
const PROFILE_KEYS: &[&str] = &[
    "user.name",
    "user.email",
    "user.signingkey",
    "gpg.format",
    "commit.gpgsign",
    "tag.gpgsign",
    "core.sshCommand",
];

/// A named identity: who you are and how you sign, for a kind of work.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub email: String,
    /// GPG key id, or for SSH the public key file / literal key.
    pub signing_key: Option<String>,
    /// "openpgp", "ssh" or "x509"; None leaves git's default (openpgp).
    pub signing_format: Option<String>,
    /// Sign commits and tags by default.
    pub sign: bool,
    /// Private key used for SSH remotes in this repository.
    pub ssh_key: Option<String>,
}

/// The identity in effect for a repository (or globally).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Identity {
    pub name: String,
    pub email: String,
    pub signing_key: Option<String>,
    pub signing_format: Option<String>,
    pub sign_commits: bool,
    pub sign_tags: bool,
    pub ssh_command: Option<String>,
    /// Which of the keys above come from the repository's own config.
    pub local_keys: Vec<String>,
}

fn read(repo: Option<&Path>, args: &[&str]) -> Option<String> {
    let out = match repo {
        Some(r) => git(r, args).ok()?,
        None => std::process::Command::new("git").args(args).output().ok()?,
    };
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|v| !v.is_empty())
}

fn get(repo: Option<&Path>, key: &str) -> Option<String> {
    match repo {
        Some(_) => read(repo, &["config", "--get", key]),
        None => read(None, &["config", "--global", "--get", key]),
    }
}

fn get_bool(repo: Option<&Path>, key: &str) -> bool {
    let scope = if repo.is_some() { "--get" } else { "--global" };
    let args: Vec<&str> = if repo.is_some() {
        vec!["config", "--type=bool", scope, key]
    } else {
        vec!["config", "--type=bool", scope, "--get", key]
    };
    read(repo, &args).as_deref() == Some("true")
}

/// Identity in effect: in `repo` (local over global), or the global one.
pub fn identity(repo: Option<&Path>) -> Identity {
    let local_keys = match repo {
        Some(r) => PROFILE_KEYS
            .iter()
            .filter(|k| read(Some(r), &["config", "--local", "--get", k]).is_some())
            .map(|k| k.to_string())
            .collect(),
        None => Vec::new(),
    };
    Identity {
        name: get(repo, "user.name").unwrap_or_default(),
        email: get(repo, "user.email").unwrap_or_default(),
        signing_key: get(repo, "user.signingkey"),
        signing_format: get(repo, "gpg.format"),
        sign_commits: get_bool(repo, "commit.gpgsign"),
        sign_tags: get_bool(repo, "tag.gpgsign"),
        ssh_command: get(repo, "core.sshCommand"),
        local_keys,
    }
}

/// A shell-quoted argument for core.sshCommand (run by `sh`).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Set identity and signing from a profile: in `repo`'s own config, or
/// globally when `repo` is None (the SSH key is only set per repository).
pub fn apply_profile(repo: Option<&Path>, profile: &Profile) -> Result<(), AppError> {
    if profile.name.trim().is_empty() || profile.email.trim().is_empty() {
        return Err(AppError::Other("Name and email are required".into()));
    }
    if let Some(f) = profile.signing_format.as_deref() {
        if !["openpgp", "ssh", "x509"].contains(&f) {
            return Err(AppError::Other(format!("Unknown signing format: {f}")));
        }
    }
    if profile.sign
        && profile
            .signing_key
            .as_deref()
            .is_none_or(|k| k.trim().is_empty())
    {
        return Err(AppError::Other("Signing needs a signing key".into()));
    }

    let scope = if repo.is_some() {
        "--local"
    } else {
        "--global"
    };
    let run = |args: &[&str]| -> Result<(), AppError> {
        let mut full = vec!["config", scope];
        full.extend_from_slice(args);
        let out = match repo {
            Some(r) => git(r, &full)?,
            None => std::process::Command::new("git").args(&full).output()?,
        };
        // Exit 5: unsetting a key that is not set.
        if out.status.success()
            || (args.first() == Some(&"--unset") && out.status.code() == Some(5))
        {
            Ok(())
        } else {
            Err(AppError::Git(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ))
        }
    };
    let set_or_unset =
        |key: &str, value: Option<&str>| match value.map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => run(&[key, v]),
            None => run(&["--unset", key]),
        };

    run(&["user.name", profile.name.trim()])?;
    run(&["user.email", profile.email.trim()])?;
    set_or_unset("user.signingkey", profile.signing_key.as_deref())?;
    set_or_unset("gpg.format", profile.signing_format.as_deref())?;
    let sign = if profile.sign { "true" } else { "false" };
    run(&["commit.gpgsign", sign])?;
    run(&["tag.gpgsign", sign])?;
    if repo.is_some() {
        let ssh = profile
            .ssh_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(|k| format!("ssh -i {} -o IdentitiesOnly=yes", sh_quote(k)));
        set_or_unset("core.sshCommand", ssh.as_deref())?;
    }
    Ok(())
}

/// Remove a profile from a repository: its own identity and signing keys go,
/// and the global settings apply again.
pub fn clear_profile(repo: &Path) -> Result<(), AppError> {
    for key in PROFILE_KEYS {
        let out = git(repo, &["config", "--local", "--unset-all", key])?;
        if !out.status.success() && out.status.code() != Some(5) {
            return Err(AppError::Git(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
    }
    Ok(())
}

/// A commit's signature as git checks it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SignatureInfo {
    /// git's %G?: G good, U good but untrusted key, B bad, X expired
    /// signature, Y expired key, R revoked key, E cannot check, N none.
    pub status: String,
    pub signer: String,
    pub key: String,
    pub fingerprint: String,
    /// What git printed while verifying (why it could not check, etc.).
    pub detail: String,
}

pub fn parse_signature(output: &str) -> SignatureInfo {
    let f: Vec<&str> = output.trim_end_matches('\n').split('\x1f').collect();
    let at = |i: usize| f.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
    let status = at(0);
    SignatureInfo {
        status: if status.is_empty() {
            "N".into()
        } else {
            status
        },
        signer: at(1),
        key: at(2),
        fingerprint: at(3),
        detail: at(4),
    }
}

/// Verify a commit's signature with the user's gpg / ssh setup.
pub fn verify_commit(repo: &Path, oid: &str) -> Result<SignatureInfo, AppError> {
    if oid.is_empty() || oid.starts_with('-') {
        return Err(AppError::Other(format!("Invalid commit: {oid}")));
    }
    let out = git(
        repo,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%G?%x1f%GS%x1f%GK%x1f%GF%x1f%GG",
            oid,
        ],
    )?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let mut info = parse_signature(&String::from_utf8_lossy(&out.stdout));
    // Git says "N" when it cannot check a signature at all (e.g. SSH without
    // gpg.ssh.allowedSignersFile): tell that apart from an unsigned commit.
    if info.status == "N" && has_signature(repo, oid)? {
        info.status = "E".into();
        let why = String::from_utf8_lossy(&out.stderr)
            .lines()
            .map(|l| l.trim_start_matches("error: ").trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if info.detail.is_empty() {
            info.detail = why;
        }
    }
    Ok(info)
}

/// Whether the commit object carries a signature header.
fn has_signature(repo: &Path, oid: &str) -> Result<bool, AppError> {
    let out = git(repo, &["cat-file", "commit", oid])?;
    let text = String::from_utf8_lossy(&out.stdout);
    let headers = text.split("\n\n").next().unwrap_or("");
    Ok(headers
        .lines()
        .any(|l| l.starts_with("gpgsig ") || l.starts_with("gpgsig-sha256 ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};
    use std::process::Command;

    fn profile() -> Profile {
        Profile {
            name: "Work Me".into(),
            email: "me@work.example".into(),
            ..Default::default()
        }
    }

    #[test]
    fn applies_and_clears_a_profile_per_repository() {
        let tmp = new_repo();
        let r = tmp.path();

        let p = Profile {
            signing_key: Some("ABC123".into()),
            signing_format: Some("openpgp".into()),
            sign: true,
            ssh_key: Some("/keys/it's work".into()),
            ..profile()
        };
        apply_profile(Some(r), &p).unwrap();
        let id = identity(Some(r));
        assert_eq!(id.name, "Work Me");
        assert_eq!(id.email, "me@work.example");
        assert_eq!(id.signing_key.as_deref(), Some("ABC123"));
        assert!(id.sign_commits && id.sign_tags);
        assert_eq!(
            id.ssh_command.as_deref(),
            Some(r"ssh -i '/keys/it'\''s work' -o IdentitiesOnly=yes")
        );
        assert!(id.local_keys.contains(&"user.email".to_string()));

        // A profile without signing or SSH key removes those settings.
        apply_profile(Some(r), &profile()).unwrap();
        let id = identity(Some(r));
        assert_eq!(id.signing_key, None);
        assert!(!id.sign_commits);
        assert_eq!(id.ssh_command, None);

        clear_profile(r).unwrap();
        let id = identity(Some(r));
        assert!(id.local_keys.is_empty());
        // Back to whatever the global config says.
        assert_eq!(id.email, identity(None).email);
    }

    #[test]
    fn rejects_incomplete_profiles() {
        let tmp = new_repo();
        let r = tmp.path();
        assert!(apply_profile(Some(r), &Profile::default()).is_err());
        let no_key = Profile {
            sign: true,
            ..profile()
        };
        assert!(apply_profile(Some(r), &no_key).is_err());
        let bad_format = Profile {
            signing_format: Some("pgp".into()),
            ..profile()
        };
        assert!(apply_profile(Some(r), &bad_format).is_err());
    }

    #[test]
    fn parses_signature_fields() {
        let s = parse_signature("G\x1fMe <me@x>\x1fABCD\x1fFFFF\x1fGood signature\n");
        assert_eq!(s.status, "G");
        assert_eq!(s.signer, "Me <me@x>");
        assert_eq!(s.key, "ABCD");
        assert_eq!(parse_signature("\n").status, "N");
    }

    fn has_ssh_keygen() -> bool {
        Command::new("ssh-keygen")
            .arg("-?")
            .output()
            .map(|_| true)
            .unwrap_or(false)
    }

    #[test]
    fn signs_and_verifies_with_ssh() {
        if !has_ssh_keygen() {
            eprintln!("ssh-keygen not available: skipped");
            return;
        }
        let tmp = new_repo();
        let r = tmp.path();
        let keys = tempfile::tempdir().unwrap();
        let key = keys.path().join("id_ed25519");
        let ok = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"])
            .arg(&key)
            .status()
            .unwrap();
        assert!(ok.success());
        let pubkey = format!("{}.pub", key.display());

        commit_file(r, "a.txt", "1\n", "unsigned");
        let unsigned = run(r, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(verify_commit(r, &unsigned).unwrap().status, "N");

        let p = Profile {
            signing_key: Some(pubkey.clone()),
            signing_format: Some("ssh".into()),
            sign: true,
            ..profile()
        };
        apply_profile(Some(r), &p).unwrap();
        std::fs::write(r.join("b.txt"), "b").unwrap();
        run(r, &["add", "b.txt"]);
        crate::git::actions::commit_with(r, "signed", None, false).unwrap();
        let signed = run(r, &["rev-parse", "HEAD"]).trim().to_string();

        // Without a list of allowed signers git cannot check SSH signatures.
        let s = verify_commit(r, &signed).unwrap();
        assert_eq!(s.status, "E");
        assert!(s.detail.contains("allowedSignersFile"), "{s:?}");

        let allowed = keys.path().join("allowed_signers");
        let pub_text = std::fs::read_to_string(&pubkey).unwrap();
        std::fs::write(&allowed, format!("me@work.example {pub_text}")).unwrap();
        run(
            r,
            &[
                "config",
                "gpg.ssh.allowedSignersFile",
                allowed.to_str().unwrap(),
            ],
        );
        let s = verify_commit(r, &signed).unwrap();
        assert_eq!(s.status, "G", "{s:?}");
        assert_eq!(s.signer, "me@work.example");

        // Signing can be turned off for one commit.
        std::fs::write(r.join("c.txt"), "c").unwrap();
        run(r, &["add", "c.txt"]);
        crate::git::actions::commit_with(r, "not this one", Some(false), false).unwrap();
        let head = run(r, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(verify_commit(r, &head).unwrap().status, "N");

        // The graph marks which commits carry a signature.
        let graph = crate::git::graph::build_commit_graph(r, 0, 10).unwrap();
        let signed: Vec<(&str, bool)> = graph
            .nodes
            .iter()
            .map(|n| (n.message.as_str(), n.signed))
            .collect();
        assert_eq!(
            signed,
            [
                ("not this one", false),
                ("signed", true),
                ("unsigned", false)
            ]
        );
        assert!(verify_commit(r, "--all").is_err());
    }
}
