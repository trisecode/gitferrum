use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Git error: {0}")]
    Git(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Path not found: {0}")]
    PathNotFound(String),
    #[error("{0}")]
    Other(String),
    /// A network failure the UI handles specially ("auth-required",
    /// "push-rejected", "cancelled"...). Serialized as "code: detail".
    #[error("{code}: {detail}")]
    Network { code: &'static str, detail: String },
    /// A commit hook refused the commit; everything it printed.
    #[error("hook-failed: {0}")]
    Hook(String),
}

impl serde::Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::ser::Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}
