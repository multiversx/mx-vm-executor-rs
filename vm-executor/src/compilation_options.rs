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
///
/// The unmetered locals and the `memory.grow` limits are compiled into the instance, so they are
/// part of [`InstanceConfig`](crate::InstanceConfig), not of these options.
pub struct CompilationOptionsLegacy {
    /// Initial gas (metering points) available to the instance.
    ///
    /// Applied right after instantiation. It is usually overwritten by the
    /// host with `set_points_limit` before each call.
    pub gas_limit: u64,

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
