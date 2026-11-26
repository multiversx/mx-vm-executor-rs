use crate::{OpcodeCost, OpcodeVersion, StackModelVersion};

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

    /// The gas cost of each allowed opcode.
    pub opcode_cost: OpcodeCost,

    /// When set, the locals of a function are metered as one count: the function is charged for
    /// its declared locals beyond `unmetered_locals`, however they are grouped.
    ///
    /// The binary format declares locals in groups, one per run of the same type, and Wasmer
    /// feeds them to the metering middleware one group at a time. When this is not set, each
    /// group is metered on its own (the legacy behaviour): every group gets the full
    /// `unmetered_locals` allowance, so a function that splits its locals into several groups
    /// pays less, or nothing.
    pub meter_locals_per_function: bool,

    /// Number of local variables per function that are not charged for. Each function is
    /// charged for every declared local beyond this count, at `local_allocate_cost` each.
    pub unmetered_locals: u32,

    /// The gas cost of each declared local beyond `unmetered_locals`, charged once per call of
    /// the function (gas schedule: `LocalAllocate`).
    pub local_allocate_cost: u32,

    /// Maximum number of `memory.grow` instructions an instance may execute (since it was
    /// created or reset). Exceeding it stops the call with the memory-limit breakpoint.
    pub max_memory_grow: u32,

    /// Maximum number of pages (64 KiB each) a single `memory.grow` may request. Exceeding it
    /// stops the call with the memory-limit breakpoint.
    pub max_memory_grow_delta: u32,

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

    /// When set, the executor rejects modules that declare the `v128` (SIMD) type anywhere
    /// (function and import signatures, globals, locals, block types, typed `select`), and
    /// turns the SIMD feature off in the engine.
    ///
    /// No SIMD opcode is allowed, but a module can declare the type without using one, and
    /// Singlepass does not handle it: some declarations panic, and an unused `v128` signature
    /// compiles on x86_64 but panics on arm64.
    pub disallow_v128_declarations: bool,

    /// When set, the executor rejects modules that declare the `f32` or `f64` type anywhere
    /// (function and import signatures, globals, locals, block types, typed `select`).
    ///
    /// The float opcodes are not on the whitelist, so a declared float can never be computed
    /// with. Like `v128`, such a declaration only exposes the compiler to types it does not need
    /// (floats are also where architectures differ most).
    pub disallow_float_declarations: bool,

    /// When set, the executor only accepts modules in the binary format: bytes that do not start
    /// with the wasm magic and version 1 are rejected before anything else.
    ///
    /// When not set (the legacy behaviour), anything that does not start with the wasm magic is
    /// assembled as WebAssembly text first, as Wasmer's `Module::new` did, and the result is
    /// checked and compiled. Text contracts could be deployed that way, and they could do things
    /// the binary checks of the host refuse (the Go validator only looked at binary modules).
    pub disallow_text_format: bool,

    /// The stack model: how the stack use of each function is estimated, and the budget of live
    /// frame weight for one instance. `Unconstrained` turns stack tracking off.
    ///
    /// When enabled, every call adds the caller's estimated frame to a counter and traps when the
    /// budget is exceeded, so that the reachable call depth no longer depends on the platform. The
    /// budget also bounds the depth, since every frame weighs at least the base weight of the model.
    /// The model is generated code, selected by its version.
    pub stack_model_version: StackModelVersion,

    /// When set, the errors of the creation of an instance are the executor's own, and
    /// deterministic:
    ///
    /// * the prepass (the executor's own checks on the raw bytes) runs first, on bytes that
    ///   nothing has read before: it refuses what it does not accept, whatever else is wrong with
    ///   the module, and it fails closed on bytes it cannot parse;
    /// * a module that fails to compile is refused with one fixed error, [`COMPILATION_FAILED`],
    ///   whatever the reason: a validation error, a refusal of a middleware or of the code
    ///   generator, a panic of the compiler. The details are only logged. Singlepass compiles the
    ///   functions of a module in parallel, and when several fail, which error it returns depends
    ///   on the threads; the error text, which the host may pass on to contracts, must not.
    ///
    /// When not set (the legacy behaviour), the errors are those of the released VM: the
    /// validator of the compiler runs first, where there was no prepass, so a module that the
    /// validator refuses gets the validator's error ("Validation error: ..."), and one that it
    /// cannot parse its parse error, before any check of the prepass (the module is then
    /// validated a second time, when it is compiled); the compiler's error is returned as it is,
    /// and a compiler panic is not caught. The errors of the prepass and of instantiation are
    /// deterministic either way.
    pub centralized_errors: bool,

    /// When set, the prepass refuses a module that imports anything other than functions (a
    /// table, a memory, a global).
    ///
    /// When not set (the legacy behaviour), such a module gets to instantiation, which refuses it
    /// anyway, since the import object only provides functions, with Wasmer's error ("Error while
    /// importing ...: unknown import ..."), as in the released VM.
    pub disallow_non_function_imports: bool,
}

/// The error of a module that fails to compile, with [`InstanceConfig::centralized_errors`].
pub const COMPILATION_FAILED: &str = "contract compilation failed";

impl InstanceConfig {
    /// A deterministic byte encoding of the whole config.
    ///
    /// Two configs encode to the same bytes exactly when they are equal, so the encoding can be
    /// stored next to something produced under a config (such as a compiled module) and compared
    /// later, without decoding it. It is not meant to be decoded, and its layout may change between
    /// versions: an encoding from another version simply no longer matches.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // the fields in declaration order
        out.extend_from_slice(&self.opcode_version.to_u32().to_le_bytes());
        self.opcode_cost.encode_to(&mut out);
        out.push(self.meter_locals_per_function as u8);
        out.extend_from_slice(&self.unmetered_locals.to_le_bytes());
        out.extend_from_slice(&self.local_allocate_cost.to_le_bytes());
        out.extend_from_slice(&self.max_memory_grow.to_le_bytes());
        out.extend_from_slice(&self.max_memory_grow_delta.to_le_bytes());
        out.push(self.disallow_start_function as u8);
        out.push(self.disallow_ref_params as u8);
        out.push(self.disallow_v128_declarations as u8);
        out.push(self.disallow_float_declarations as u8);
        out.push(self.disallow_text_format as u8);
        out.extend_from_slice(&self.stack_model_version.to_u32().to_le_bytes());
        out.push(self.centralized_errors as u8);
        out.push(self.disallow_non_function_imports as u8);
        out
    }
}

impl Default for InstanceConfig {
    fn default() -> Self {
        Self {
            opcode_version: OpcodeVersion::V1_0,
            opcode_cost: OpcodeCost::default(),
            meter_locals_per_function: false,
            unmetered_locals: 0,
            local_allocate_cost: 0,
            max_memory_grow: 0,
            max_memory_grow_delta: 0,
            disallow_start_function: false,
            disallow_ref_params: false,
            disallow_v128_declarations: false,
            disallow_float_declarations: false,
            disallow_text_format: false,
            stack_model_version: StackModelVersion::Unconstrained,
            centralized_errors: false,
            disallow_non_function_imports: false,
        }
    }
}
