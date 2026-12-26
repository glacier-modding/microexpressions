pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    UnexpectedEnd(#[from] binary::OutOfBounds),

    #[error("not a FaceFX archive (magic bytes {0:02x?})")]
    NotAnArchive([u8; 4]),

    #[error("unsupported {what}: found {found}, expected {expected}")]
    Unsupported {
        what: &'static str,
        found: String,
        expected: String,
    },

    #[error("malformed archive at offset {offset}: {reason}")]
    Malformed { offset: usize, reason: String },

    #[error("{0} unread bytes after the end of the archive")]
    TrailingBytes(usize),

    #[error("character {0:?} cannot be stored in a FaceFX string")]
    UnencodableCharacter(char),

    #[error("cannot be written: {0}")]
    Unwritable(String),
}
