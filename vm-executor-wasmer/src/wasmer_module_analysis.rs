//! Analyses of a module that need no compiling, for tools and tests: they run the same code as the
//! executor does before compiling (see `wasmer_module_prepass`), alone.

use crate::executor_interface::{
    InstanceConfig, InstanceCreationError, StackModel, StackModelVersion,
};
use crate::wasmer_module_prepass::prepass_module;
use crate::wasmer_stack_frames::{FrameTableBuilderAdapter, weigh_module};

/// The prepass of the executor alone: the opcode whitelist, the start function, the reference types
/// in signatures, and the frame weights when the stack model of the config is on. `Ok` when the
/// module passes.
///
/// Binary modules only: unlike instance creation, it does not assemble WebAssembly text when
/// `disallow_text_format` is off (the caller does, if it needs to).
pub fn run_prepass(
    wasm: &[u8],
    instance_config: &InstanceConfig,
) -> Result<(), InstanceCreationError> {
    prepass_module(wasm, instance_config).map(|_| ())
}

/// The frame weight of every defined function of the module, in the order of the code section,
/// under the stack model of the version. An error for `Unconstrained` (there is no model), for
/// malformed bytes, for an operator without a stack effect, and for a function over the limits of
/// the model.
pub fn frame_weights(wasm: &[u8], version: StackModelVersion) -> Result<Vec<u64>, String> {
    let adapter = FrameTableBuilderAdapter::new(version).ok_or("the stack model is off")?;
    weigh_module(adapter, wasm)
        .map(|module| module.frame_table.weights)
        .map_err(|e| e.to_string())
}

/// Like [`frame_weights`], with a model of the caller instead of the released one. `version` selects
/// the table of stack effects. Used to read the operand stack height itself (a model whose only
/// non-zero constant is `frame_per_value`, and `FunctionLimits::NONE`).
pub fn frame_weights_with_model(
    wasm: &[u8],
    version: StackModelVersion,
    model: StackModel,
) -> Result<Vec<u64>, String> {
    let adapter = FrameTableBuilderAdapter::with_model(version, model);
    weigh_module(adapter, wasm)
        .map(|module| module.frame_table.weights)
        .map_err(|e| e.to_string())
}
