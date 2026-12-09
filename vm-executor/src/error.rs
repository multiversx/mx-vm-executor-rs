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
//! Every error has a short message, fixed by its code, which the VM can put in consensus-visible
//! output (a return message, a log), and a long message, its `Display`, for tooling and logs only,
//! with the details: see `error_code`. The full list is in `error/README.md`.
//!
//! Some details are text that this crate does not control (from Wasmer, wasmparser, the host or
//! the contract): they are kept apart, in a [`ForeignMessage`], and never reach the short
//! message.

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

use error_code::write_long;
pub use error_code::{
    CodedError, ErrorCode, MAX_SHORT_MESSAGE_LEN, PREFIX_EXECUTOR_INIT, PREFIX_INSTANCE_CACHE,
    PREFIX_INSTANCE_CREATION, PREFIX_INSTANCE_FROM_CACHE, PREFIX_INSTANCE_RESET,
    PREFIX_INSTANCE_RUNTIME, ShortMessage,
};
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
