use std::fmt;

/// Why a package or one of its parts cannot be read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file is not a ZIP archive, or the archive is damaged.
    Zip(String),
    /// The file is an OLE compound file: an encrypted package or a document of the binary formats.
    CompoundFile,
    /// The archive is not an Open Packaging Conventions package, or a rule of them is broken.
    Package(String),
    /// A part is not well-formed XML. `offset` counts bytes from its start.
    Xml { offset: usize, message: String },
    /// A limit that guards against hostile files was reached.
    Limit(&'static str),
    /// A part the operation needs is not in the package.
    MissingPart(String),
    /// Reading or writing failed.
    Io(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(message) => write!(f, "invalid ZIP archive: {message}"),
            Self::CompoundFile => f.write_str(
                "the file is a compound file: an encrypted package or a binary Office document",
            ),
            Self::Package(message) => write!(f, "invalid package: {message}"),
            Self::Xml { offset, message } => write!(f, "invalid XML at byte {offset}: {message}"),
            Self::Limit(what) => write!(f, "the file exceeds the limit of {what}"),
            Self::MissingPart(uri) => write!(f, "the package has no part {uri}"),
            Self::Io(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
