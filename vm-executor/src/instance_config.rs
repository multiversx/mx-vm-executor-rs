use crate::{OpcodeCost, OpcodeVersion};

/// Executor-wide configuration, applied to every instance the executor
/// creates, whether compiled from bytecode or deserialized from a cache.
///
/// It is set on the executor, not passed per instance, because it is part
/// of what makes an instance valid: an instance produced under one config
/// must not be reused under another.
#[derive(Debug, Clone)]
pub struct InstanceConfig {
    /// The set of opcodes allowed in contracts.
    pub opcode_version: OpcodeVersion,

    /// The gas cost of each opcode.
    pub opcode_cost: OpcodeCost,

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
}

impl Default for InstanceConfig {
    fn default() -> Self {
        Self {
            opcode_version: OpcodeVersion::V1_0,
            opcode_cost: OpcodeCost::default(),
            disallow_start_function: false,
            disallow_ref_params: false,
        }
    }
}
