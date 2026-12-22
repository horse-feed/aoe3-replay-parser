use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid header: expected l33t, got {0:?}")]
    InvalidMagic(Vec<u8>),
    #[error("Decompression failed: {0}")]
    DecompressFailed(String),
    #[error("Unsupported format version: {0}")]
    UnsupportedVersion(u32),
    #[error("Parse error: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, ParseError>;
