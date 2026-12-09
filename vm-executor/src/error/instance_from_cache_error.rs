use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, InstanceSetupError, PREFIX_INSTANCE_FROM_CACHE,
    ShortMessage, write_long,
};

/// Creating an instance from the cache (`ExecutorLegacy::new_instance_from_cache`): the cache
/// header, deserialization, then the steps shared with creation from wasm.
///
/// The cache is local to each node, so whether these errors happen can differ between nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceFromCacheError {
    /// The cached module has no instance config header.
    CacheHeaderMissing,

    /// The instance config header of the cached module is truncated.
    CacheHeaderTruncated,

    /// The instance config header of the cached module is corrupted.
    CacheHeaderCorrupted,

    /// The cached module was compiled under another instance config.
    CacheConfigMismatch,

    /// Wasmer's `DeserializeError`, in the details.
    CacheDeserialize(ForeignMessage),

    /// The host passed no bytes. No instance has ever serialized to
    /// nothing, so this is a bug of the host, caught before it reaches the deserializer. Only
    /// the new traits check it.
    CacheArtifactEmpty,

    /// As [`InstanceCreationError::NoExecutor`](super::InstanceCreationError::NoExecutor).
    NoExecutor,

    /// Reading the config, instantiation, and the checks on the instance.
    Setup(InstanceSetupError),
}

impl Display for InstanceFromCacheError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceFromCacheError::*;
        let details = match self {
            CacheDeserialize(message) => Some(message.0.clone()),
            Setup(error) => error.details(),
            CacheHeaderMissing | CacheHeaderTruncated | CacheHeaderCorrupted
            | CacheConfigMismatch | CacheArtifactEmpty | NoExecutor => None,
        };
        write_long(f, self.short_message(), details)
    }
}

impl std::error::Error for InstanceFromCacheError {}

impl CodedError for InstanceFromCacheError {
    fn code(&self) -> ErrorCode {
        use InstanceFromCacheError::*;
        match self {
            CacheHeaderMissing => ErrorCode::CacheHeaderMissing,
            CacheHeaderTruncated => ErrorCode::CacheHeaderTruncated,
            CacheHeaderCorrupted => ErrorCode::CacheHeaderCorrupted,
            CacheConfigMismatch => ErrorCode::CacheConfigMismatch,
            CacheDeserialize(_) => ErrorCode::CacheDeserialize,
            CacheArtifactEmpty => ErrorCode::CacheArtifactEmpty,
            NoExecutor => ErrorCode::FromCacheNoExecutor,
            Setup(error) => error.code(),
        }
    }

    fn short_message(&self) -> ShortMessage {
        use InstanceFromCacheError::*;
        let reason = match self {
            CacheHeaderMissing => "cache header missing",
            CacheHeaderTruncated => "cache header truncated",
            CacheHeaderCorrupted => "cache header corrupted",
            CacheConfigMismatch => "cache config mismatch",
            CacheDeserialize(_) => "deserialization failed",
            CacheArtifactEmpty => "cache artifact empty",
            NoExecutor => "no executor",
            Setup(error) => error.reason(),
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_FROM_CACHE,
            reason,
        }
    }
}

impl From<InstanceSetupError> for InstanceFromCacheError {
    fn from(error: InstanceSetupError) -> Self {
        InstanceFromCacheError::Setup(error)
    }
}
