use std::path::PathBuf;

use rpkg_rs::resource::resource_package::ResourcePackageError;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no .rpkg packages found in or under {0}")]
    NoPackages(PathBuf),

    #[error("{package}: {source}")]
    Package {
        package: String,
        #[source]
        source: ResourcePackageError,
    },

    #[error(transparent)]
    Truncated(#[from] binary::OutOfBounds),

    #[error("{0} are not supported")]
    Unsupported(&'static str),

    #[error("{0}")]
    Malformed(String),
}
