use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum AuroraError {
    #[error("operation cancelled")]
    Cancelled,
    #[error("path is not absolute or contains relative components: {0}")]
    InvalidPath(PathBuf),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Other(String),
}

impl AuroraError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        AuroraError::Io { path: path.into(), source }
    }
}

pub type Result<T> = std::result::Result<T, AuroraError>;
