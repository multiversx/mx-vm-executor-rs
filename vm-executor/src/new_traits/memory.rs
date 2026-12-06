use std::{error::Error, fmt};

use crate::{MemLength, MemPtr};

/// The distinct ways an access to instance memory can fail.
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
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl Error for MemoryError {}

/// Validates a range for a **strict** load, returning it as a `start..end` byte range.
///
/// The offset and length checks, and the errors they produce, mirror the Go VM's
/// `MemLoadFromMemory`. Only the end-of-range check differs: where the Go VM truncates the
/// range, this rejects it. Loads that need the truncating behaviour go through
/// [`crate::InstanceState::memory_load_clamped`], which is built on top of this.
///
/// A zero length yields an empty range, without validating the offset, because that is what
/// the Go VM does.
///
/// Shared by all the executor backends on purpose: the bounds rules are observable by
/// contracts, so there is one implementation of them and not one per backend.
pub fn checked_load_range(
    mem_ptr: MemPtr,
    mem_length: MemLength,
    memory_size: u64,
) -> Result<(usize, usize), MemoryError> {
    if mem_length == 0 {
        return Ok((0, 0));
    }
    if mem_ptr < 0 || mem_ptr as u64 > memory_size {
        return Err(MemoryError::BadBounds);
    }
    if mem_length < 0 {
        return Err(MemoryError::NegativeLength);
    }

    let end = (mem_ptr as u64)
        .checked_add(mem_length as u64)
        .ok_or(MemoryError::BadBoundsUpper)?;
    if end > memory_size {
        return Err(MemoryError::BadBoundsUpper);
    }

    Ok((mem_ptr as usize, end as usize))
}

/// Computes how many bytes a **clamped** load may read.
///
/// Where [`checked_load_range`] rejects a range that ends past the end of the memory, this
/// truncates it, which is the Go VM's historical behaviour. The offset and length checks, and
/// the order in which they are applied, are the same as for a strict load.
///
/// Returning the length rather than a range lets a caller read straight into a
/// caller-provided buffer, which is what the C API needs;
/// [`crate::InstanceState::memory_load_clamped`] is the owned-buffer counterpart. Both go
/// through here, so the truncating rule has a single implementation.
pub fn clamped_load_len(
    mem_ptr: MemPtr,
    mem_length: MemLength,
    memory_size: u64,
) -> Result<usize, MemoryError> {
    if mem_length == 0 {
        return Ok(0);
    }

    // Checked in this order to match the Go VM: an out-of-range offset takes precedence
    // over a negative length.
    if mem_ptr < 0 || mem_ptr as u64 > memory_size {
        return Err(MemoryError::BadBounds);
    }
    if mem_length < 0 {
        return Err(MemoryError::NegativeLength);
    }

    // Computed as a minimum rather than as `mem_ptr + mem_length`, which can overflow for a
    // length a contract is free to choose.
    let available = memory_size - mem_ptr as u64;
    Ok(std::cmp::min(mem_length as u64, available) as usize)
}

/// Validates a range for a store, returning it as a `start..end` byte range.
///
/// Mirrors the Go VM's `MemStoreToMemory`, including the fact that an empty write is
/// accepted without validating the offset.
///
/// Shared by all the executor backends on purpose: the bounds rules are observable by
/// contracts, so there is one implementation of them and not one per backend.
pub fn checked_store_range(
    mem_ptr: MemPtr,
    data_len: usize,
    memory_size: u64,
) -> Result<(usize, usize), MemoryError> {
    if data_len == 0 {
        return Ok((0, 0));
    }
    if mem_ptr < 0 {
        return Err(MemoryError::BadBoundsLower);
    }

    let end = (mem_ptr as u64)
        .checked_add(data_len as u64)
        .ok_or(MemoryError::BadBoundsUpper)?;
    if end > memory_size {
        return Err(MemoryError::BadBoundsUpper);
    }

    Ok((mem_ptr as usize, end as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u64 = 100;

    #[test]
    fn load_range_ok() {
        assert_eq!(checked_load_range(0, 100, SIZE), Ok((0, 100)));
        assert_eq!(checked_load_range(90, 10, SIZE), Ok((90, 100)));
        assert_eq!(checked_load_range(100, 0, SIZE), Ok((0, 0)));
    }

    #[test]
    fn load_range_zero_length_ignores_a_bad_offset() {
        // Matches the Go VM, which returns an empty slice before looking at the offset.
        assert_eq!(checked_load_range(-1, 0, SIZE), Ok((0, 0)));
        assert_eq!(checked_load_range(1_000, 0, SIZE), Ok((0, 0)));
    }

    #[test]
    fn load_range_bad_offset() {
        assert_eq!(
            checked_load_range(-1, 10, SIZE),
            Err(MemoryError::BadBounds)
        );
        assert_eq!(
            checked_load_range(101, 10, SIZE),
            Err(MemoryError::BadBounds)
        );
    }

    #[test]
    fn load_range_negative_length() {
        assert_eq!(
            checked_load_range(0, -1, SIZE),
            Err(MemoryError::NegativeLength)
        );
        // An out-of-range offset takes precedence over a negative length, as in the Go VM.
        assert_eq!(
            checked_load_range(-1, -1, SIZE),
            Err(MemoryError::BadBounds)
        );
    }

    #[test]
    fn load_range_end_past_memory() {
        assert_eq!(
            checked_load_range(95, 10, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
        // An offset exactly at the end is a valid offset, but nothing can be read from it.
        assert_eq!(
            checked_load_range(100, 1, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
    }

    #[test]
    fn load_range_does_not_overflow() {
        assert_eq!(
            checked_load_range(1, MemLength::MAX, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
    }

    #[test]
    fn clamped_load_len_truncates_at_the_end_of_memory() {
        assert_eq!(clamped_load_len(0, 100, SIZE), Ok(100));
        assert_eq!(clamped_load_len(95, 10, SIZE), Ok(5));
        assert_eq!(clamped_load_len(1, MemLength::MAX, SIZE), Ok(99));
        // An offset exactly at the end is valid, and yields nothing.
        assert_eq!(clamped_load_len(100, 1, SIZE), Ok(0));
    }

    #[test]
    fn clamped_load_len_rejects_what_a_strict_load_rejects() {
        assert_eq!(clamped_load_len(-1, 10, SIZE), Err(MemoryError::BadBounds));
        assert_eq!(clamped_load_len(101, 10, SIZE), Err(MemoryError::BadBounds));
        assert_eq!(
            clamped_load_len(0, -1, SIZE),
            Err(MemoryError::NegativeLength)
        );
        // Same precedence as a strict load.
        assert_eq!(clamped_load_len(-1, -1, SIZE), Err(MemoryError::BadBounds));
    }

    #[test]
    fn clamped_load_len_zero_length_ignores_a_bad_offset() {
        assert_eq!(clamped_load_len(-1, 0, SIZE), Ok(0));
        assert_eq!(clamped_load_len(1_000, 0, SIZE), Ok(0));
    }

    #[test]
    fn store_range_ok() {
        assert_eq!(checked_store_range(0, 100, SIZE), Ok((0, 100)));
        assert_eq!(checked_store_range(90, 10, SIZE), Ok((90, 100)));
    }

    #[test]
    fn store_range_empty_data_ignores_a_bad_offset() {
        // Matches the Go VM, which returns before looking at the offset.
        assert_eq!(checked_store_range(-1, 0, SIZE), Ok((0, 0)));
    }

    #[test]
    fn store_range_bad_bounds() {
        assert_eq!(
            checked_store_range(-1, 10, SIZE),
            Err(MemoryError::BadBoundsLower)
        );
        assert_eq!(
            checked_store_range(95, 10, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
        // Unlike a load, a store past the end reports the upper bound, not `BadBounds`.
        assert_eq!(
            checked_store_range(1_000, 10, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
    }

    #[test]
    fn store_range_does_not_overflow() {
        assert_eq!(
            checked_store_range(1, usize::MAX, SIZE),
            Err(MemoryError::BadBoundsUpper)
        );
    }
}
