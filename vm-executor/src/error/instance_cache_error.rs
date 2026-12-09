use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, PREFIX_INSTANCE_CACHE, ShortMessage, write_long,
};

/// Serializing an instance's module for the cache (`InstanceLegacy::cache`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceCacheError {
    /// Wasmer's `SerializeError`, in the details. Cannot happen in practice.
    Serialize(ForeignMessage),
}

impl Display for InstanceCacheError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let details = match self {
            InstanceCacheError::Serialize(message) => Some(message.0.clone()),
        };
        write_long(f, self.short_message(), details)
    }
}

impl std::error::Error for InstanceCacheError {}

impl CodedError for InstanceCacheError {
    fn code(&self) -> ErrorCode {
        match self {
            InstanceCacheError::Serialize(_) => ErrorCode::CacheSerialize,
        }
    }

    fn short_message(&self) -> ShortMessage {
        let reason = match self {
            InstanceCacheError::Serialize(_) => "serialization failed",
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_CACHE,
            reason,
        }
    }
}
