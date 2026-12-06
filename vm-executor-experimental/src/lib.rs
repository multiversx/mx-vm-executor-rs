//! The Wasmer 7 backend, implementing the new traits only.
//!
//! Used by the Rust VM. It does not yet apply all of the `InstanceConfig` rules that the
//! Wasmer 2.2 backend does; the conformance suite covers what the two share.

/// The compiler middlewares that instrument every module: metering, breakpoints, `memory.grow`
/// control, protection of the instrumentation globals, and the optional opcode tracer.
pub mod middlewares;
mod we_error;
mod we_helpers;
mod we_imports;
mod we_instance;
mod we_instance_state;

mod we_executor;
mod we_executor_factory;
mod we_vm_hooks;

pub use we_error::ExperimentalError;
pub use we_executor::*;
pub use we_executor_factory::ExperimentalExecutorFactory;
pub use we_instance::*;
pub use we_instance_state::*;
