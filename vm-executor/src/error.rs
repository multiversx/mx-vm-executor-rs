//! Every error that the executor reports to the VM, one type per operation:
//!
//! * [`ExecutorInitError`]: creating and configuring an executor;
//! * [`InstanceCreationError`]: creating an instance from wasm bytes;
//! * [`InstanceFromCacheError`]: creating an instance from the cache;
//! * [`InstanceRuntimeError`]: using an instance (calls, gas, breakpoints, memory);
//! * [`InstanceResetError`]: resetting an instance for reuse;
//! * [`InstanceCacheError`]: serializing an instance's module for the cache.
//!
//! [`InstanceSetupError`] holds the steps that both ways of creating an instance share.
//! [`GlobalAccessError`] and [`MemoryError`] are only found inside other errors.
//!
//! Every error has a numeric code ([`CodedError`]), which the C API returns: see `error_code`.
//!
//! The VM can put the text of these errors in consensus-visible output (a return message, a log),
//! so the text is part of the specification: every variant documents its exact message, and the
//! messages must not change without a flag on the VM side. The full list is in `error/README.md`.
//!
//! Most variants are closed: their text is a fixed string, or a fixed string with numbers. A few
//! carry text that this crate does not control, in a [`ForeignMessage`]. These are the "open"
//! errors. Each says where its text comes from and what can make it differ between two nodes that
//! run the same transaction.

mod error_code;
mod executor_init_error;
mod foreign_message;
mod global_access_error;
mod instance_cache_error;
mod instance_creation_error;
mod instance_from_cache_error;
mod instance_reset_error;
mod instance_runtime_error;
mod instance_setup_error;
mod memory_error;

pub use error_code::{
    CodedError, ErrorCode, MAX_SHORT_MESSAGE_LEN, PREFIX_EXECUTOR_INIT, PREFIX_INSTANCE_CACHE,
    PREFIX_INSTANCE_CREATION, PREFIX_INSTANCE_FROM_CACHE, PREFIX_INSTANCE_RESET,
    PREFIX_INSTANCE_RUNTIME, ShortMessage,
};
use error_code::{format_with, write_long};
pub use executor_init_error::ExecutorInitError;
pub use foreign_message::ForeignMessage;
pub use global_access_error::GlobalAccessError;
pub use instance_cache_error::InstanceCacheError;
pub use instance_creation_error::*;
pub use instance_from_cache_error::InstanceFromCacheError;
pub use instance_reset_error::InstanceResetError;
pub use instance_runtime_error::InstanceRuntimeError;
pub use instance_setup_error::InstanceSetupError;
pub use memory_error::MemoryError;
