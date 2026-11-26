use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, ForeignMessage};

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

impl Display for InstanceCacheError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            InstanceCacheError::Serialize(message) => message.fmt(f),
        }
    }
}

impl std::error::Error for InstanceCacheError {}

impl CodedError for InstanceCacheError {
    fn code(&self) -> ErrorCode {
        match self {
            InstanceCacheError::Serialize(_) => 701,
        }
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
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
