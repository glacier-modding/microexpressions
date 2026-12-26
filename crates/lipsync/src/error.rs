use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this audio cannot be read: {0}")]
    UnreadableAudio(#[from] symphonia::core::errors::Error),

    #[error("the file holds no audio")]
    NoAudio,

    #[error("audio at {0} Hz cannot be converted to the rate speech is analysed at")]
    UnsupportedSampleRate(u32),

    #[error("{}: {source}", path.display())]
    File {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("the phoneme list is not usable: {0}")]
    Vocabulary(String),

    #[error("the speech model failed: {0}")]
    Model(#[from] ort::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
