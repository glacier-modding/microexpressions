pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Game(#[from] glacier::Error),

    #[error(transparent)]
    FaceFx(#[from] fxarchive::Error),

    #[error(transparent)]
    Speech(#[from] lipsync::Error),

    #[error("cannot read {}", path.display())]
    File {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    #[error("cannot write {}", path.display())]
    Unwritable {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    #[error("the speech model has not been set up")]
    NoSpeechModel,

    #[error("{0} is not in this game install")]
    NotInstalled(String),

    #[error("{0}")]
    Invalid(String),
}
