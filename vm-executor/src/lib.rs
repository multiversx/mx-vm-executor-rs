mod breakpoint_value;
mod compilation_options;
mod contract_limits;
pub mod ei;
mod error;
mod executor;
mod function_names;
mod instance;
mod instance_config;
mod missing_wasm;
mod new_traits;
mod opcode_version;
mod operator_cost;
mod operator_cost_table;
mod service_error;
mod service_trait;
mod stack_model;
mod vm_hooks;

pub use breakpoint_value::*;
pub use compilation_options::CompilationOptionsLegacy;
pub use contract_limits::*;
pub use error::*;
pub use executor::ExecutorLegacy;
pub use function_names::*;
pub use instance::InstanceLegacy;
pub use instance_config::{COMPILATION_FAILED, InstanceConfig};
pub use missing_wasm::{MissingWasmError, check_missing_wasm};
pub use new_traits::*;
pub use opcode_version::OpcodeVersion;
pub use operator_cost::OperatorCost;
pub use operator_cost_table::OperatorCostTable;
pub use service_error::ServiceError;
pub use service_trait::*;
pub use stack_model::*;
pub use vm_hooks::{VMHooksLegacy, VMHooksLegacyDefault};

/// The argument type for dealing with executor memory pointers.
pub type MemPtr = isize;

/// The argument type for dealing with lengths of slices of the executor memory.
pub type MemLength = isize;
