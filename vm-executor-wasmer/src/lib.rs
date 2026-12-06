//! The Wasmer 2.2 backend: the executor the Go VM runs in production.
//!
//! It implements the legacy interface, which the C API exposes, and the new traits on top of
//! it, in [`new_traits`].

/// The new-traits implementation (`Executor`, `Instance`, `InstanceState`), as an adapter over
/// the legacy [`WasmerInstance`].
pub mod new_traits;
mod wasmer_breakpoints;
mod wasmer_executor;
mod wasmer_export_rules;
mod wasmer_helpers;
mod wasmer_imports;
mod wasmer_instance;
mod wasmer_instance_cache;
mod wasmer_metering;
mod wasmer_module_analysis;
mod wasmer_module_prepass;
mod wasmer_opcode_control;
mod wasmer_opcode_trace;
mod wasmer_operator_cost;
mod wasmer_protected_globals;
mod wasmer_service;
mod wasmer_stack_effects;
mod wasmer_stack_frames;
mod wasmer_stack_limit;
mod wasmer_vm_hooks;

pub use wasmer_executor::*;
pub use wasmer_instance::*;
pub use wasmer_module_analysis::*;
pub use wasmer_operator_cost::*;
pub use wasmer_service::*;

pub use multiversx_chain_vm_executor as executor_interface;
