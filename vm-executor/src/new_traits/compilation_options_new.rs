use std::sync::Arc;

use crate::{CompilationOptionsLegacy, InstanceConfig};

/// Everything that determines how a wasm module is compiled.
///
/// Passed to [`crate::Executor::new_instance`] on every instance, rather than configured on
/// the executor: these are essential execution logic, identical for every instance the host
/// cares about, and a compiled module is only interchangeable with another compiled from the
/// same options. Keeping them here means the pair (wasm, options) fully determines the
/// result, which is what lets a module cache be keyed on it.
///
/// That includes the opcode costs, which on the legacy interface sit on the executor behind a
/// mutable setter. A gas schedule change is therefore a new set of options — and, for a host
/// that caches, a different cache key — rather than a reconfigured executor.
#[derive(Clone, Debug, Default)]
pub struct CompilationOptions {
    /// Enables the opcode tracer middleware, which logs executed operators.
    /// Debugging aid only; should be off in production.
    pub opcode_trace: bool,

    /// The opcode set, the gas costs, the locals and memory limits, and the module rules the
    /// instance is compiled with.
    ///
    /// Shared rather than owned: the cost table is some hundreds of bytes and every instance
    /// under one gas schedule uses the same one, so the host builds it once and the
    /// middlewares keep this handle.
    pub instance_config: Arc<InstanceConfig>,
}

impl CompilationOptions {
    pub fn to_legacy(&self) -> CompilationOptionsLegacy {
        CompilationOptionsLegacy {
            gas_limit: 0,
            opcode_trace: self.opcode_trace,
        }
    }
}
