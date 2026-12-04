//! Integrated terminal: a shell on a pseudo-terminal per panel tab. Output
//! goes to the webview as "terminal-output" events, the end as
//! "terminal-exit".

use crate::error::AppError;
use parking_lot::Mutex;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{AppHandle, Emitter, Manager, Runtime};

struct Session {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct Terminals {
    sessions: Mutex<HashMap<u32, Session>>,
    next: AtomicU32,
}

#[derive(Serialize, Clone)]
struct Output {
    id: u32,
    data: String,
}

#[derive(Serialize, Clone)]
struct Exit {
    id: u32,
}

fn pty_err(e: impl std::fmt::Display) -> AppError {
    AppError::Other(format!("terminal: {e}"))
}

/// The user's shell, as a login shell so its PATH and prompt are set up.
fn shell_command(shell: Option<&str>) -> CommandBuilder {
    if cfg!(windows) {
        let program = shell
            .map(str::to_string)
            .or_else(|| std::env::var("COMSPEC").ok())
            .unwrap_or_else(|| "powershell.exe".into());
        return CommandBuilder::new(program);
    }
    let program = shell
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| std::env::var("SHELL").ok())
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "/bin/zsh".into()
            } else {
                "/bin/bash".into()
            }
        });
    let mut cmd = CommandBuilder::new(program);
    cmd.arg("-l");
    cmd
}

/// Longest prefix of `buf` that is complete UTF-8; the rest waits for the
/// next read (a character split across two reads).
fn split_utf8(buf: &[u8]) -> usize {
    match std::str::from_utf8(buf) {
        Ok(_) => buf.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        // Invalid bytes: send everything, lossily.
        Err(_) => buf.len(),
    }
}

impl Terminals {
    pub fn open<R: Runtime>(
        &self,
        app: AppHandle<R>,
        cwd: &Path,
        cols: u16,
        rows: u16,
        shell: Option<&str>,
    ) -> Result<u32, AppError> {
        if !cwd.is_dir() {
            return Err(AppError::PathNotFound(cwd.display().to_string()));
        }
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: rows.max(2),
                cols: cols.max(10),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(pty_err)?;
        let mut cmd = shell_command(shell);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "GitFerrum");
        let child = pair.slave.spawn_command(cmd).map_err(pty_err)?;
        // The slave end belongs to the shell now.
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(pty_err)?;
        let writer = pair.master.take_writer().map_err(pty_err)?;

        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.sessions.lock().insert(
            id,
            Session {
                writer,
                master: pair.master,
                child,
            },
        );

        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut pending: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    // A signal (e.g. a git child exiting) interrupted the read: not the end.
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&buf[..n]);
                        let cut = split_utf8(&pending);
                        if cut == 0 {
                            continue;
                        }
                        let data = String::from_utf8_lossy(&pending[..cut]).to_string();
                        pending.drain(..cut);
                        let _ = app.emit("terminal-output", Output { id, data });
                    }
                }
            }
            if let Some(mut s) = app.state::<Terminals>().sessions.lock().remove(&id) {
                let _ = s.child.wait();
            }
            let _ = app.emit("terminal-exit", Exit { id });
        });
        Ok(id)
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), AppError> {
        let mut sessions = self.sessions.lock();
        let s = sessions
            .get_mut(&id)
            .ok_or_else(|| AppError::Other("terminal closed".into()))?;
        s.writer.write_all(data.as_bytes())?;
        s.writer.flush()?;
        Ok(())
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), AppError> {
        if let Some(s) = self.sessions.lock().get(&id) {
            s.master
                .resize(PtySize {
                    rows: rows.max(2),
                    cols: cols.max(10),
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(pty_err)?;
        }
        Ok(())
    }

    pub fn close(&self, id: u32) {
        if let Some(mut s) = self.sessions.lock().remove(&id) {
            let _ = s.child.kill();
            // Dropping the master hangs up the shell; reap it off this thread.
            std::thread::spawn(move || {
                let _ = s.child.wait();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_split_characters_for_the_next_read() {
        let s = "añb".as_bytes(); // ñ is two bytes
        assert_eq!(split_utf8(&s[..2]), 1);
        assert_eq!(split_utf8(s), s.len());
        assert_eq!(split_utf8(&[0xff, b'a']), 2);
    }

    #[test]
    fn runs_a_shell_command() {
        if cfg!(windows) {
            return;
        }
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "echo hello-pty"]);
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        // Read on a thread: the output must be drained for the shell to end.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let mut buf = [0u8; 1024];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&out).contains("hello-pty") {
                    break;
                }
            }
            let _ = tx.send(out);
        });
        let out = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("no output from the pty");
        let _ = child.kill();
        assert!(String::from_utf8_lossy(&out).contains("hello-pty"));
    }
}
