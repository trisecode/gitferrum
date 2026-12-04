pub mod actions;
pub mod conflict;
pub mod diff;
pub mod graph;
pub mod network;
pub mod operation;
pub mod patch;
pub mod refs;
pub mod remote;
pub mod status;

use crate::error::AppError;
use std::path::Path;

pub fn open_repo(path: &Path) -> Result<gix::Repository, AppError> {
    gix::open(path).map_err(|e| AppError::Git(e.to_string()))
}
