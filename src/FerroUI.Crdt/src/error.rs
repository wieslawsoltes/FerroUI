//! Error types and size/validation bounds for `ferroui-crdt`.

use std::fmt;

/// Protocol version stamped on wire envelopes and durable snapshots.
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum serialized JSON byte size for a single synchronization envelope (16 MiB).
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Maximum serialized JSON byte size for a complete document snapshot (64 MiB).
pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

/// Maximum number of retained operations in a single document before checkpoint compaction.
pub const MAX_OPERATIONS: usize = 250_000;

/// Maximum number of simultaneous active remote peers retained in a [`crate::PresenceStore`].
pub const MAX_PRESENCE_PEERS: usize = 1024;

/// Maximum number of edits inside a single atomic transaction.
pub const MAX_EDITS_PER_TRANSACTION: usize = 8192;

/// Maximum nesting depth for recursive [`crate::CrdtValue::List`] / [`crate::CrdtValue::Map`] payloads.
pub const MAX_VALUE_DEPTH: usize = 64;

/// Error returned by CRDT, synchronization, presence, or wire codec operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrdtError {
    /// An identifier (actor, document, key, or container name) was empty, too long, or contained control characters.
    InvalidIdentifier(String),
    /// A numeric coordinate, index, or payload violated safety or domain invariants (e.g. NaN/Inf).
    InvalidValue(String),
    /// A wire message or snapshot carried an unsupported protocol version or mismatched document identity.
    ProtocolMismatch(String),
    /// An incoming operation reused an `(actor, sequence)` identity with conflicting timestamp or payload.
    Equivocation(String),
    /// A message, snapshot, or operation log exceeded configured bounds.
    LimitExceeded(String),
    /// A local write was attempted while the local actor's own history has unhealed sequence gaps.
    SequenceGap(String),
    /// Serialization or deserialization failed.
    Codec(String),
    /// Transport delivery failed.
    Transport(String),
}

impl fmt::Display for CrdtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier(msg) => write!(f, "invalid CRDT identifier: {msg}"),
            Self::InvalidValue(msg) => write!(f, "invalid CRDT value: {msg}"),
            Self::ProtocolMismatch(msg) => write!(f, "CRDT protocol mismatch: {msg}"),
            Self::Equivocation(msg) => write!(f, "CRDT equivocation detected: {msg}"),
            Self::LimitExceeded(msg) => write!(f, "CRDT limit exceeded: {msg}"),
            Self::SequenceGap(msg) => write!(f, "CRDT sequence gap: {msg}"),
            Self::Codec(msg) => write!(f, "CRDT codec error: {msg}"),
            Self::Transport(msg) => write!(f, "CRDT transport error: {msg}"),
        }
    }
}

impl std::error::Error for CrdtError {}

/// Convenience result alias used throughout `ferroui-crdt`.
pub type Result<T> = std::result::Result<T, CrdtError>;

/// Validates a non-empty UTF-8 identifier (1..=256 bytes, no control characters).
pub(crate) fn validate_identifier(value: &str, label: &str) -> Result<()> {
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        return Err(CrdtError::InvalidIdentifier(format!(
            "{label} must contain 1..=256 non-control UTF-8 bytes"
        )));
    }
    Ok(())
}

/// Validates a non-empty hierarchical/key path (1..=1024 bytes, no control characters).
pub(crate) fn validate_key(value: &str, label: &str) -> Result<()> {
    if value.is_empty() || value.len() > 1024 || value.chars().any(char::is_control) {
        return Err(CrdtError::InvalidIdentifier(format!(
            "{label} must contain 1..=1024 non-control UTF-8 bytes"
        )));
    }
    Ok(())
}

/// Measures the exact JSON wire length of `value` without allocating a full JSON string,
/// failing immediately once `limit` is exceeded.
pub(crate) fn serialized_json_size(value: &impl serde::Serialize, limit: usize) -> Result<usize> {
    struct CountingWriter {
        bytes: usize,
        limit: usize,
    }
    impl std::io::Write for CountingWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes = self.bytes.saturating_add(buf.len());
            if self.bytes > self.limit {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "serialized payload exceeds size limit",
                ));
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = CountingWriter { bytes: 0, limit };
    serde_json::to_writer(&mut writer, value).map_err(|err| {
        if writer.bytes > limit {
            CrdtError::LimitExceeded(format!("serialized payload exceeds limit of {limit} bytes"))
        } else {
            CrdtError::Codec(err.to_string())
        }
    })?;
    Ok(writer.bytes)
}
