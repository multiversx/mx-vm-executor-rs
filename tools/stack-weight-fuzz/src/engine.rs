//! What the fuzz needs from an engine: run a module on a large native stack, and report the
//! native stack that is in use when the module calls the host from a known recursion depth.
//!
//! No overflow is provoked. Two runs, at depth `a` and depth `b`, give the bytes of one recursion
//! level as `(used_b - used_a) / (b - a)`: whatever sits above the recursion (the host, the
//! engine entry) and below it (the host function itself) is the same in both runs and cancels.
//!
//! A new engine (Wasmer 7) only has to implement [`Engine`]; the cases, the measurement and the
//! model check are the same.

pub trait Engine {
    fn name(&self) -> String;

    /// Runs `run` of the module on a fresh thread with a roomy stack. The module imports
    /// `env.getGasLeft` and calls it exactly once, from the recursion depth that is baked into its
    /// code. Returns the bytes of the thread's stack in use, measured from the top of the thread
    /// stack down to the host function.
    fn stack_used_at_probe(&self, wasm: &[u8]) -> Result<usize, String>;

    /// Nested synchronous calls: `levels` contracts, each calling the next one from the host
    /// function (which compiles it, creates the instance and runs it, all on the same thread
    /// stack). The innermost one probes the stack. Returns the bytes in use there, from the top of
    /// the thread stack.
    fn stack_used_at_nested_probe(&self, levels: usize) -> Result<usize, String>;

    /// The most native stack that the host function uses to compile `wasm` (the nested contract
    /// of a synchronous call) and create its instance, measured from the host function down. The
    /// stack is painted beforehand and scanned afterwards: nothing overflows.
    fn compile_stack_peak(&self, wasm: &[u8]) -> Result<usize, String>;
}

/// Native stack that one nested synchronous call adds, without the compilation of a big module:
/// the difference between a deeper and a shallower nesting, per level.
pub fn bytes_per_nested_call(
    engine: &dyn Engine,
    shallow_levels: usize,
    deep_levels: usize,
) -> Result<f64, String> {
    let shallow = engine.stack_used_at_nested_probe(shallow_levels)?;
    let deep = engine.stack_used_at_nested_probe(deep_levels)?;
    if deep <= shallow {
        return Err(format!(
            "the stack did not grow: {shallow} then {deep} bytes"
        ));
    }
    Ok((deep - shallow) as f64 / (deep_levels - shallow_levels) as f64)
}

/// The two recursion depths of a measurement.
pub const SHALLOW: u32 = 4;
pub const DEEP: u32 = 36;

/// Native stack bytes per recursion level, from the module rendered with the probe at [`SHALLOW`]
/// and at [`DEEP`].
pub fn bytes_per_level(
    engine: &dyn Engine,
    shallow_wasm: &[u8],
    deep_wasm: &[u8],
) -> Result<f64, String> {
    let shallow = engine.stack_used_at_probe(shallow_wasm)?;
    let deep = engine.stack_used_at_probe(deep_wasm)?;
    if deep <= shallow {
        return Err(format!(
            "the stack did not grow: {shallow} then {deep} bytes"
        ));
    }
    Ok((deep - shallow) as f64 / (DEEP - SHALLOW) as f64)
}
