//! SSH keys in ~/.ssh: list them, generate one with `ssh-keygen`, and try
//! one against a hosting service with `ssh -T git@host`.
//!
//! Adding a public key to the account on the service goes through its API
//! (`forge::add_ssh_key`).

use crate::error::AppError;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SshKey {
    /// File name of the private key ("id_ed25519").
    pub name: String,
    /// Path of the private key (the public one adds ".pub").
    pub path: String,
    /// The public key line, as services want it.
    pub public_key: String,
    /// "ED25519", "RSA", "ECDSA"…
    pub kind: String,
    pub bits: u32,
    /// "SHA256:…", as services show it.
    pub fingerprint: String,
    pub comment: String,
    /// False when only the .pub file is there.
    pub has_private: bool,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct NewSshKey {
    pub name: String,
    /// "ed25519" or "rsa".
    pub kind: String,
    pub comment: String,
    /// Empty for none.
    pub passphrase: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SshTest {
    pub ok: bool,
    /// The account the service recognized, when it says.
    pub user: Option<String>,
    pub output: String,
}

/// Where the user's keys live (a scratch folder in e2e tests).
pub fn ssh_dir() -> PathBuf {
    #[cfg(feature = "e2e")]
    if let Ok(dir) = std::env::var("GITFERRUM_SSH_DIR") {
        return dir.into();
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".ssh")
}

pub fn list(dir: &Path) -> Result<Vec<SshKey>, AppError> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(vec![]);
    };
    let mut keys: Vec<SshKey> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "pub"))
        .filter_map(|p| read_key(&p))
        .collect();
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

fn read_key(public: &Path) -> Option<SshKey> {
    let text = std::fs::read_to_string(public).ok()?;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut parts = line.splitn(3, char::is_whitespace);
    let algo = parts.next()?;
    parts.next()?;
    // Certificates (id_ed25519-cert.pub) are not keys to add anywhere.
    let is_key = ["ssh-", "ecdsa-", "sk-"]
        .iter()
        .any(|p| algo.starts_with(p));
    if !is_key || algo.contains("-cert-") {
        return None;
    }
    let comment = parts.next().unwrap_or("").trim().to_string();
    let private = public.with_extension("");
    let (bits, fingerprint, kind) =
        fingerprint(public).unwrap_or_else(|| (0, String::new(), kind_of_algo(algo)));
    Some(SshKey {
        name: private.file_name()?.to_string_lossy().to_string(),
        path: private.to_string_lossy().to_string(),
        public_key: line.to_string(),
        kind,
        bits,
        fingerprint,
        comment,
        has_private: private.is_file(),
    })
}

fn kind_of_algo(algo: &str) -> String {
    let a = algo.trim_start_matches("sk-").trim_start_matches("ssh-");
    if a.starts_with("ecdsa") {
        "ECDSA".into()
    } else {
        a.split('@').next().unwrap_or(a).to_uppercase()
    }
}

/// `ssh-keygen -lf` says "256 SHA256:… comment (ED25519)".
fn fingerprint(public: &Path) -> Option<(u32, String, String)> {
    let out = Command::new("ssh-keygen")
        .arg("-lf")
        .arg(public)
        .env("PATH", crate::git::tools::tool_path())
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(())?;
    parse_fingerprint(&String::from_utf8_lossy(&out.stdout))
}

fn parse_fingerprint(line: &str) -> Option<(u32, String, String)> {
    let line = line.trim();
    let mut parts = line.split_whitespace();
    let bits = parts.next()?.parse().ok()?;
    let fp = parts.next()?.to_string();
    let kind = line
        .rsplit_once('(')
        .and_then(|(_, k)| k.strip_suffix(')'))
        .unwrap_or("")
        .to_string();
    Some((bits, fp, kind))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with(".pub")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn generate(dir: &Path, key: &NewSshKey) -> Result<SshKey, AppError> {
    let name = key.name.trim();
    if !valid_name(name) {
        return Err(AppError::Other("ssh-bad-name".into()));
    }
    if !["ed25519", "rsa"].contains(&key.kind.as_str()) {
        return Err(AppError::Other("ssh-bad-kind".into()));
    }
    let path = dir.join(name);
    let public = dir.join(format!("{name}.pub"));
    if path.exists() || public.exists() {
        return Err(AppError::Other("ssh-exists".into()));
    }
    if !dir.exists() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let mut cmd = Command::new("ssh-keygen");
    cmd.args(["-q", "-t", &key.kind]);
    if key.kind == "rsa" {
        cmd.args(["-b", "4096"]);
    }
    let out = cmd
        .args(["-C", key.comment.trim(), "-N", &key.passphrase, "-f"])
        .arg(&path)
        .env("PATH", crate::git::tools::tool_path())
        .stdin(Stdio::null())
        .output()
        .map_err(|_| AppError::Other("ssh-keygen-missing".into()))?;
    if !out.status.success() {
        return Err(AppError::Other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    read_key(&public).ok_or_else(|| AppError::Other("ssh-keygen failed".into()))
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
}

/// Connect to the service with this key only, never prompting: a key with a
/// passphrase works only once it is in the ssh agent.
pub fn test(host: &str, key: &Path) -> Result<SshTest, AppError> {
    if !valid_host(host) {
        return Err(AppError::Other("ssh-bad-host".into()));
    }
    let out = Command::new("ssh")
        .arg("-T")
        .arg("-i")
        .arg(key)
        .args([
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "ConnectTimeout=10",
        ])
        .arg(format!("git@{host}"))
        .env("PATH", crate::git::tools::tool_path())
        .stdin(Stdio::null())
        .output()
        .map_err(|_| AppError::Other("ssh-missing".into()))?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(parse_test(&text))
}

/// Services answer a shell-less login with a greeting (and a non-zero exit).
pub fn parse_test(output: &str) -> SshTest {
    let word = |after: &str, end: char| {
        output.find(after).map(|i| {
            output[i + after.len()..]
                .split(|c: char| c == end || c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_string()
        })
    };
    let user = if output.contains("successfully authenticated") {
        // GitHub: "Hi ana! You've successfully authenticated, …"
        word("Hi ", '!')
    } else if output.contains("Welcome to GitLab") {
        // GitLab: "Welcome to GitLab, @ana!"
        word("Welcome to GitLab, @", '!')
    } else if output.contains("authenticated via ssh key") {
        // Bitbucket: "authenticated via ssh key. … logged in as ana."
        Some(word("logged in as ", '.').unwrap_or_default())
    } else {
        None
    };
    SshTest {
        ok: user.is_some(),
        user: user.filter(|u| !u.is_empty()),
        output: output
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_ssh_keygen() -> bool {
        Command::new("ssh-keygen")
            .arg("-?")
            .stderr(Stdio::null())
            .status()
            .is_ok()
    }

    #[test]
    fn generates_and_lists_keys() {
        if !has_ssh_keygen() {
            eprintln!("ssh-keygen not available: skipped");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".ssh");
        assert_eq!(list(&dir).unwrap(), vec![]);

        let new = |name: &str| NewSshKey {
            name: name.into(),
            kind: "ed25519".into(),
            comment: "ana@example.com".into(),
            passphrase: String::new(),
        };
        let key = generate(&dir, &new("id_work")).unwrap();
        assert_eq!(key.name, "id_work");
        assert_eq!(key.kind, "ED25519");
        assert_eq!(key.bits, 256);
        assert!(key.fingerprint.starts_with("SHA256:"));
        assert_eq!(key.comment, "ana@example.com");
        assert!(key.has_private);
        assert!(key.public_key.starts_with("ssh-ed25519 "));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }

        // Only public keys count; a certificate and other files do not.
        std::fs::write(dir.join("config"), "Host x\n").unwrap();
        std::fs::write(
            dir.join("id_work-cert.pub"),
            "ssh-ed25519-cert-v01@openssh.com AAAA x\n",
        )
        .unwrap();
        std::fs::write(dir.join("old.pub"), "ssh-rsa AAAAB3 bo@old\n").unwrap();
        let keys = list(&dir).unwrap();
        assert_eq!(
            keys.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(),
            ["id_work", "old"]
        );
        assert!(!keys[1].has_private);
        assert_eq!(keys[1].comment, "bo@old");

        assert_eq!(
            generate(&dir, &new("id_work")).unwrap_err().to_string(),
            "ssh-exists"
        );
        for bad in ["", "../x", ".hidden", "a b", "k.pub"] {
            assert_eq!(
                generate(&dir, &new(bad)).unwrap_err().to_string(),
                "ssh-bad-name"
            );
        }
    }

    #[test]
    fn reads_fingerprints_and_greetings() {
        assert_eq!(
            parse_fingerprint("256 SHA256:abc ana@x (ED25519)\n"),
            Some((256, "SHA256:abc".into(), "ED25519".into()))
        );
        assert_eq!(kind_of_algo("ssh-rsa"), "RSA");
        assert_eq!(kind_of_algo("sk-ssh-ed25519@openssh.com"), "ED25519");
        assert_eq!(kind_of_algo("ecdsa-sha2-nistp256"), "ECDSA");

        let gh = parse_test(
            "Hi ana! You've successfully authenticated, but GitHub does not provide shell access.\n",
        );
        assert_eq!((gh.ok, gh.user.as_deref()), (true, Some("ana")));
        let gl = parse_test("Welcome to GitLab, @ana-gl!\n");
        assert_eq!((gl.ok, gl.user.as_deref()), (true, Some("ana-gl")));
        let bb = parse_test(
            "authenticated via ssh key.\n\nYou can use git to connect to Bitbucket. Shell access is disabled\n",
        );
        assert_eq!((bb.ok, bb.user), (true, None));
        let bb = parse_test("logged in as ana-bb.\n\nauthenticated via ssh key.\n");
        assert_eq!(bb.user.as_deref(), Some("ana-bb"));
        let no = parse_test("\ngit@github.com: Permission denied (publickey).\n");
        assert!(!no.ok);
        assert_eq!(no.output, "git@github.com: Permission denied (publickey).");

        assert!(valid_host("gitlab.example.com"));
        assert!(!valid_host("-oProxyCommand=x"));
        assert!(!valid_host("a b"));
    }
}
