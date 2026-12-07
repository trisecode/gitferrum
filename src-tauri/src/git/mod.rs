pub mod actions;
pub mod authors;
pub mod bisect;
pub mod cleanup;
pub mod conflict;
pub mod diff;
pub mod fixup;
pub mod flow;
pub mod forecast;
pub mod forge;
pub mod graph;
pub mod history;
pub mod hooks;
pub mod identity;
pub mod ignore;
pub mod init;
pub mod lfs;
pub mod network;
pub mod operation;
pub mod patch;
pub mod patches;
pub mod reflog;
pub mod refs;
pub mod remote;
pub mod sshkeys;
pub mod stash;
pub mod status;
pub mod submodule;
pub mod summary;
pub mod tools;
pub mod undo;
pub mod workfile;
pub mod worktree;

use crate::error::AppError;
use std::path::Path;

pub fn open_repo(path: &Path) -> Result<gix::Repository, AppError> {
    gix::open(path).map_err(|e| AppError::Git(e.to_string()))
}
