use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, PREFIX_INSTANCE_CACHE, ShortMessage, format_with,
    write_long,
};

/// Serializing an instance's module for the cache (`InstanceLegacy::cache`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceCacheError {
    /// OPEN: Wasmer's `SerializeError`. Cannot happen in practice.
    Serialize(ForeignMessage),
}

impl InstanceCacheError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        match self {
            InstanceCacheError::Serialize(_) => false,
        }
    }
}

impl InstanceCacheError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            InstanceCacheError::Serialize(message) => message.fmt(f),
        }
    }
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

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        let cases: Vec<(InstanceCacheError, &str)> = vec![(
            InstanceCacheError::Serialize(ForeignMessage("s".to_string())),
            "s",
        )];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
