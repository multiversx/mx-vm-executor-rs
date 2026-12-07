use std::fmt::{self, Display, Formatter};

use super::ErrorCode;

/// The distinct ways an access to instance memory can fail: the bounds checks of
/// [`crate::checked_load_range`], [`crate::clamped_load_len`] and [`crate::checked_store_range`].
///
/// Only found inside [`InstanceRuntimeError::Memory`](super::InstanceRuntimeError::Memory), which
/// takes its code (531-534) and short reason from here.
///
/// The variants are the error cases the high-level VMs tell apart, so that a host can map
/// them onto its own error values by matching, rather than by parsing a message. The
/// messages match the ones the Go VM produces for the same conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    /// The requested offset lies outside the instance memory.
    BadBounds,

    /// The requested offset lies before the start of the instance memory.
    BadBoundsLower,

    /// The requested range ends past the end of the instance memory.
    BadBoundsUpper,

    /// The requested length is negative.
    NegativeLength,
}

impl MemoryError {
    /// The error text, identical to the Go VM's for the same condition.
    pub fn message(self) -> &'static str {
        match self {
            MemoryError::BadBounds => "bad bounds",
            MemoryError::BadBoundsLower => "bad bounds (lower)",
            MemoryError::BadBoundsUpper => "bad bounds (upper)",
            MemoryError::NegativeLength => "negative length",
        }
    }

    /// The code of [`InstanceRuntimeError::Memory`](super::InstanceRuntimeError::Memory): 531-534.
    pub(super) fn runtime_code(self) -> ErrorCode {
        match self {
            MemoryError::BadBounds => ErrorCode::MemoryBadBounds,
            MemoryError::BadBoundsLower => ErrorCode::MemoryBadBoundsLower,
            MemoryError::BadBoundsUpper => ErrorCode::MemoryBadBoundsUpper,
            MemoryError::NegativeLength => ErrorCode::MemoryNegativeLength,
        }
    }

    /// The reason of the short message of
    /// [`InstanceRuntimeError::Memory`](super::InstanceRuntimeError::Memory).
    pub(super) fn reason(self) -> &'static str {
        match self {
            MemoryError::BadBounds => "memory bad bounds",
            MemoryError::BadBoundsLower => "memory bad bounds (lower)",
            MemoryError::BadBoundsUpper => "memory bad bounds (upper)",
            MemoryError::NegativeLength => "memory negative length",
        }
    }
}

impl Display for MemoryError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for MemoryError {}
