//! Every error that the executor reports to the VM, one type per operation:
//!
//! * [`ExecutorInitError`]: creating and configuring an executor;
//! * [`InstanceCreationError`]: creating an instance, from wasm bytes or from the cache;
//! * [`InstanceRuntimeError`]: everything done with an instance once it exists (calls, gas,
//!   breakpoints, memory, reset, caching).
//!
//! The VM can put the text of these errors in consensus-visible output (a return message, a log),
//! so the text is part of the specification: every variant documents its exact message, and the
//! messages must not change without a flag on the VM side. The full list is in `error/README.md`.
//!
//! Most variants are closed: their text is a fixed string, or a fixed string with numbers. A few
//! carry text that this crate does not control, in a [`ForeignMessage`]. These are the "open"
//! errors. Each says where its text comes from and what can make it differ between two nodes that
//! run the same transaction.

mod executor_init_error;
mod foreign_message;
mod global_access_error;
mod instance_creation_error;
mod instance_runtime_error;

pub use executor_init_error::ExecutorInitError;
pub use foreign_message::ForeignMessage;
pub use global_access_error::GlobalAccessError;
pub use instance_creation_error::*;
pub use instance_runtime_error::InstanceRuntimeError;
