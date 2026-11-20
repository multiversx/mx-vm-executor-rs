/// Options controlling how a contract module is compiled and instantiated.
///
/// The Go host (`mx-chain-vm-go`) passes these across the C API as
/// `vm_exec_compilation_options_t`, a separate `#[repr(C)]` mirror that is
/// converted into this struct field by field. This struct is therefore free
/// to change shape; the C ABI is defined by the mirror.
///
/// For the newer executor interface, see
/// [`CompilationOptions`](crate::CompilationOptions), which converts to this
/// struct via `to_legacy`.
pub struct CompilationOptionsLegacy {
    /// Initial gas (metering points) available to the instance.
    ///
    /// Applied right after instantiation. It is usually overwritten by the
    /// host with `set_points_limit` before each call.
    pub gas_limit: u64,

    /// Number of local variables per function that are not charged for.
    ///
    /// Each function is charged for every declared local beyond this count,
    /// at the cost configured in `ExecutorGasSchedule`.
    pub unmetered_locals: usize,

    /// Maximum number of `memory.grow` instructions an instance may execute
    /// at runtime. Exceeding it triggers the memory-limit breakpoint.
    pub max_memory_grow: usize,

    /// Maximum number of pages (64 KiB each) a single `memory.grow`
    /// instruction may request. Exceeding it triggers the memory-limit
    /// breakpoint.
    pub max_memory_grow_delta: usize,

    /// Enables the opcode tracer middleware, which logs executed operators.
    /// Debugging aid only; should be off in production.
    pub opcode_trace: bool,

    /// Currently ignored: gas metering is always enabled.
    ///
    /// Kept for FFI layout compatibility.
    pub metering: bool,

    /// Currently ignored: runtime breakpoints are always enabled.
    ///
    /// Kept for FFI layout compatibility.
    pub runtime_breakpoints: bool,
}
