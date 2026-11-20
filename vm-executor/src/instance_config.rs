use crate::{ExecutorGasSchedule, OpcodeVersion, StackModelVersion};

/// Executor-wide configuration, applied to every instance the executor
/// creates, whether compiled from bytecode or deserialized from a cache.
///
/// It is set on the executor, not passed per instance, because it is part
/// of what makes an instance valid: an instance produced under one config
/// must not be reused under another.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceConfig {
    /// The set of opcodes allowed in contracts.
    pub opcode_version: OpcodeVersion,

    /// The gas cost of each opcode, plus the additional costs not charged per opcode.
    pub gas_schedule: ExecutorGasSchedule,

    /// When set, the executor rejects modules that declare a WebAssembly
    /// start function.
    ///
    /// The start function runs as part of instantiation, before any exported
    /// function can be called, so it is checked after compilation (or
    /// deserialization) but before instantiation.
    pub disallow_start_function: bool,

    /// When set, the executor rejects modules where a function type declares a
    /// reference-typed (`funcref`, `externref`) parameter or result.
    ///
    /// Singlepass cannot compile such signatures: it panics (`todo!`) while
    /// compiling them (wasmer #5309). The check therefore parses the type
    /// section of the raw bytes and runs before compilation.
    pub disallow_ref_params: bool,

    /// The stack model: how the stack use of each function is estimated, and the budget of live
    /// frame weight for one instance. `Unconstrained` turns stack tracking off.
    ///
    /// When enabled, every call adds the caller's estimated frame to a counter and traps when the
    /// budget is exceeded, so that the reachable call depth no longer depends on the platform. The
    /// budget also bounds the depth, since every frame weighs at least the base weight of the model.
    /// The model is generated code, selected by its version.
    pub stack_model_version: StackModelVersion,
}

impl InstanceConfig {
    /// A deterministic byte encoding of the whole config.
    ///
    /// Two configs encode to the same bytes exactly when they are equal, so the encoding can be
    /// stored next to something produced under a config (such as a compiled module) and compared
    /// later, without decoding it. It is not meant to be decoded, and its layout may change between
    /// versions: an encoding from another version simply no longer matches.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.opcode_version.to_i32().to_le_bytes());
        out.push(self.disallow_start_function as u8);
        out.push(self.disallow_ref_params as u8);
        out.extend_from_slice(&self.stack_model_version.to_i32().to_le_bytes());
        self.gas_schedule.encode_to(&mut out);
        out
    }
}

impl Default for InstanceConfig {
    fn default() -> Self {
        Self {
            opcode_version: OpcodeVersion::V1_0,
            gas_schedule: ExecutorGasSchedule::default(),
            disallow_start_function: false,
            disallow_ref_params: false,
            stack_model_version: StackModelVersion::Unconstrained,
        }
    }
}
