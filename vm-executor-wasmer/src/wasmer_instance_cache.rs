//! The cache format: a serialized module, prefixed by the instance config it was compiled under.
//!
//! A compiled module bakes in its instance config: the opcode costs are compiled into the
//! metering code, and the opcode whitelist, start function, reference-type and stack checks ran
//! before compilation. A module compiled under one config must therefore never be loaded under
//! another. The host is expected to drop its cache when the config changes; the header makes the
//! executor enforce it as well, before the bytes reach `Module::deserialize`, which trusts them.
//!
//! Layout:
//!
//! ```text
//! | magic (8 bytes) | config length (u32, LE) | encoded config | zero padding | serialized module |
//! ```
//!
//! The config is stored as [`InstanceConfig::encode`] and compared byte for byte. Entries
//! written before the header existed have no magic and are rejected, so the host recompiles them.
//!
//! The padding makes the header a multiple of [`MODULE_ALIGN`] bytes long, because wasmer only
//! deserializes a module that starts at an address aligned to it: an aligned cache buffer then
//! keeps the module aligned, and only a misaligned one needs a copy, see [`with_aligned`].

use std::slice;

use crate::executor_interface::{ExecutorError, InstanceConfig, ServiceError};

/// Identifies the format. The last byte is the format version: change it whenever the layout
/// changes, so that entries in the old layout are rejected rather than misread.
const CACHE_MAGIC: &[u8; 8] = b"mxvmcfg\x01";

const LENGTH_SIZE: usize = 4;

/// The alignment wasmer requires of a serialized module (`MetadataHeader::ALIGN`).
const MODULE_ALIGN: usize = 16;

fn padding_len(config_len: usize) -> usize {
    let header_len = CACHE_MAGIC.len() + LENGTH_SIZE + config_len;
    (MODULE_ALIGN - header_len % MODULE_ALIGN) % MODULE_ALIGN
}

/// Prefixes the serialized module with the instance config it was compiled under.
pub(crate) fn encode_cache(instance_config: &InstanceConfig, module_bytes: &[u8]) -> Vec<u8> {
    let config_bytes = instance_config.encode();
    let padding = padding_len(config_bytes.len());
    let mut out = Vec::with_capacity(
        CACHE_MAGIC.len() + LENGTH_SIZE + config_bytes.len() + padding + module_bytes.len(),
    );
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&(config_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&config_bytes);
    out.resize(out.len() + padding, 0);
    out.extend_from_slice(module_bytes);
    out
}

/// Checks that the cache entry was produced under `instance_config`, and returns the serialized
/// module that follows the header.
pub(crate) fn check_cache_header<'a>(
    cache_bytes: &'a [u8],
    instance_config: &InstanceConfig,
) -> Result<&'a [u8], ExecutorError> {
    let Some(rest) = cache_bytes.strip_prefix(CACHE_MAGIC.as_slice()) else {
        return Err(cache_error("cached module has no instance config header"));
    };
    let Some((length_bytes, rest)) = rest.split_at_checked(LENGTH_SIZE) else {
        return Err(cache_error("cached module header is truncated"));
    };
    let config_len = u32::from_le_bytes(length_bytes.try_into().unwrap()) as usize;
    let Some((config_bytes, rest)) = rest.split_at_checked(config_len) else {
        return Err(cache_error("cached module header is truncated"));
    };
    let Some((padding, module_bytes)) = rest.split_at_checked(padding_len(config_len)) else {
        return Err(cache_error("cached module header is truncated"));
    };
    if padding.iter().any(|&byte| byte != 0) {
        return Err(cache_error("cached module header is corrupted"));
    }

    if config_bytes != instance_config.encode().as_slice() {
        return Err(cache_error(
            "cached module was compiled under a different instance config",
        ));
    }

    Ok(module_bytes)
}

/// Calls `f` with `bytes` at an address aligned to [`MODULE_ALIGN`]: as they are when already
/// aligned, otherwise copied into an aligned buffer.
pub(crate) fn with_aligned<R>(bytes: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    if (bytes.as_ptr() as usize).is_multiple_of(MODULE_ALIGN) {
        return f(bytes);
    }

    let mut buffer = vec![0u128; bytes.len().div_ceil(size_of::<u128>())];
    // SAFETY: `buffer` holds at least `bytes.len()` initialized bytes, and any byte pattern is a
    // valid `u128`. The allocation is aligned to `align_of::<u128>()`, which is 16.
    let aligned = unsafe {
        let ptr = buffer.as_mut_ptr() as *mut u8;
        ptr.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        slice::from_raw_parts(ptr, bytes.len())
    };
    f(aligned)
}

const _: () = assert!(align_of::<u128>() >= MODULE_ALIGN);

fn cache_error(message: &'static str) -> ExecutorError {
    Box::new(ServiceError::new(message))
}
