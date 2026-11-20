use crate::CompilationOptionsLegacy;

/// Compilation options of the newer executor interface.
///
/// `unmetered_locals`, `max_memory_grow` and `max_memory_grow_delta` are only used by the
/// experimental executor. The wasmer executor takes them from its
/// [`InstanceConfig`](crate::InstanceConfig), and [`Self::to_legacy`] drops them.
pub struct CompilationOptions {
    pub unmetered_locals: usize,
    pub max_memory_grow: usize,
    pub max_memory_grow_delta: usize,
    pub opcode_trace: bool,
}

impl CompilationOptions {
    pub fn to_legacy(&self) -> CompilationOptionsLegacy {
        CompilationOptionsLegacy {
            gas_limit: 0,
            opcode_trace: self.opcode_trace,
            metering: true,
            runtime_breakpoints: true,
        }
    }
}
