//! Presentations of PowerPoint 97 to 2003 (`.ppt`, `.pps` and `.pot`), in the binary format that
//! [MS-PPT] and [MS-ODRAW] describe.
//!
//! What such a file has is turned into the parts of a presentation of today, and read from there. So
//! it is shown, edited and saved as any other; it is saved in the format of today.

mod art;
mod comments;
mod effects;
mod file;
mod geometry;
mod key;
mod layouts;
mod look;
mod pictures;
mod properties;
mod record;
mod shapes;
mod sheets;
mod source;
mod styles;
mod table;
#[cfg(test)]
mod tests;
mod text;
mod timing;
mod transition;

use ferroui_openxml_encryption::EncryptionError;
use std::fmt;

pub(crate) use file::{is_binary, needs_password};
pub(crate) use sheets::open;

/// Why a file cannot be opened.
#[derive(Debug)]
pub(crate) enum OpenError {
    Encryption(EncryptionError),
    Damaged(&'static str),
    /// It is of PowerPoint 95 or an earlier version, which had another format.
    TooOld,
}

impl OpenError {
    /// The error for a file that was opened with a password.
    pub fn into_encryption(self) -> EncryptionError {
        match self {
            OpenError::Encryption(error) => error,
            OpenError::Damaged(what) => EncryptionError::Damaged(what),
            OpenError::TooOld => EncryptionError::Damaged("it is older than PowerPoint 97"),
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Encryption(error) => error.fmt(f),
            OpenError::Damaged(what) => write!(f, "the presentation is damaged: {what}"),
            OpenError::TooOld => f.write_str("presentations that are older than PowerPoint 97 cannot be opened"),
        }
    }
}

impl From<EncryptionError> for OpenError {
    fn from(error: EncryptionError) -> Self {
        match error {
            EncryptionError::Damaged(what) => OpenError::Damaged(what),
            error => OpenError::Encryption(error),
        }
    }
}
