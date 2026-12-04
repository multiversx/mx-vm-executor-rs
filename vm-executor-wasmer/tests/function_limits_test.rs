//! The function limits of the stack model (`FunctionLimits`), applied by the prepass before
//! compiling: every module here is valid, and is compiled with the stack model off; with it on, a
//! module with a function one over a limit is refused, and one at the limit compiles.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, StackModel, StackModelVersion,
    VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const OVER_LIMIT: &str = "contract function is over the limits of the stack model";

fn model() -> StackModel {
    StackModel::of_version(StackModelVersion::V1_0).unwrap()
}

fn compile(wat: &str, version: StackModelVersion) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            stack_model_version: version,
            ..InstanceConfig::default()
        })
        .unwrap();
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &OPTIONS)
        .map(|_| ())
        .map_err(|e| e.legacy_message())
}

/// Compiles with the model off, then on, and returns the result with the model on.
fn compile_with_model(wat: &str) -> Result<(), String> {
    compile(wat, StackModelVersion::Unconstrained).expect("a valid module, without limits");
    compile(wat, StackModelVersion::V1_0)
}

fn assert_refused(wat: &str, expected: &str) {
    let error = compile_with_model(wat).unwrap_err();
    assert!(
        error.starts_with(OVER_LIMIT) && error.contains(expected),
        "unexpected error: {error}"
    );
}

/// A module whose exported function (the entry function: nothing weighs it at a call) keeps
/// `height` values on the operand stack at once.
fn tall_wat(height: u64) -> String {
    format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\") {} {}))",
        "i32.const 0 ".repeat(height as usize),
        "drop ".repeat(height as usize)
    )
}

/// The operand height at which a function with no params or locals weighs `weight`.
fn height_of_weight(weight: u64) -> u64 {
    let m = model();
    (weight - m.frame_base) / m.frame_per_value
}

#[test]
fn the_frame_weight_of_a_function_is_capped() {
    let max = model().limits.max_frame_weight;
    let height = height_of_weight(max);
    compile_with_model(&tall_wat(height)).unwrap();
    let over = model().frame_base + model().frame_per_value * (height + 1);
    assert!(over > max);
    assert_refused(
        &tall_wat(height + 1),
        &format!("function 0: frame weight {over} is over the limit of {max}"),
    );
}

#[test]
fn the_heaviest_frame_that_compiles_fits_in_the_budget() {
    // the allowance never takes the whole budget: every frame that can run is inside it
    let m = model();
    assert!(m.limits.max_frame_weight <= m.max_weight / 4);
}

/// `depth` nested blocks in the exported function.
fn deep_wat(depth: u64) -> String {
    format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\") {}nop{}))",
        "(block ".repeat(depth as usize),
        ")".repeat(depth as usize)
    )
}

#[test]
fn the_control_depth_of_a_function_is_capped() {
    let max = model().limits.max_control_depth;
    compile_with_model(&deep_wat(max)).unwrap();
    assert_refused(
        &deep_wat(max + 1),
        &format!("control depth {} is over the limit of {max}", max + 1),
    );
}

#[test]
fn blocks_in_unreachable_code_count_towards_the_depth() {
    let max = model().limits.max_control_depth as usize;
    let wat = format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\") unreachable {}nop{}))",
        "(block ".repeat(max + 1),
        ")".repeat(max + 1)
    );
    assert_refused(&wat, "control depth");
}

/// `depth` nested blocks, each opened with all of the `locals` live, in a function after another.
fn locals_in_blocks_wat(locals: u64, depth: u64) -> String {
    format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\"))
           (func (export \"other\") (local {}) {}nop{}))",
        "i64 ".repeat(locals as usize),
        "(block ".repeat(depth as usize),
        ")".repeat(depth as usize)
    )
}

#[test]
fn the_state_held_in_open_blocks_is_capped() {
    let max = model().limits.max_open_block_state;
    let locals = 1000;
    let depth = max / locals;
    compile_with_model(&locals_in_blocks_wat(locals, depth)).unwrap();
    assert_refused(
        &locals_in_blocks_wat(locals, depth + 1),
        &format!(
            "function 1: open block state {} is over the limit of {max}",
            locals * (depth + 1)
        ),
    );
}

#[test]
fn blocks_that_ended_hold_no_state() {
    // many sibling blocks, each holding all the locals, one at a time
    let locals = 1000;
    let siblings = 2 * model().limits.max_open_block_state / locals;
    let wat = format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\") (local {}) {}))",
        "i64 ".repeat(locals as usize),
        "(block nop) ".repeat(siblings as usize)
    );
    compile_with_model(&wat).unwrap();
}

/// Every module of a folder (for example the sc-inspector code pool) through the prepass, with the
/// stack model off and on: none of those that pass without the model may be refused by its limits.
/// `FUNCTION_LIMITS_WASM_DIR=<dir> cargo test --release --test function_limits_test -- --ignored --nocapture`
#[test]
#[ignore = "needs FUNCTION_LIMITS_WASM_DIR, a folder of .wasm files"]
fn no_module_of_the_folder_is_over_the_limits() {
    use multiversx_chain_vm_executor_wasmer::run_prepass;
    let dir = std::env::var("FUNCTION_LIMITS_WASM_DIR").expect("FUNCTION_LIMITS_WASM_DIR");
    let config = |stack_model_version| InstanceConfig {
        stack_model_version,
        ..InstanceConfig::default()
    };
    let (off, on) = (
        config(StackModelVersion::Unconstrained),
        config(StackModelVersion::V1_0),
    );
    let (mut passed, mut refused_anyway) = (0usize, 0usize);
    let mut over: Vec<String> = Vec::new();
    // the prepass does not validate: an invalid module (an operand stack underflow) gets no frame
    // weights, and is refused by the compiler's validator anyway, with the model or without it
    let mut not_weighable: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "wasm") {
            continue;
        }
        let wasm = std::fs::read(&path).unwrap();
        if run_prepass(&wasm, &off).is_err() {
            refused_anyway += 1;
            continue;
        }
        match run_prepass(&wasm, &on) {
            Ok(()) => passed += 1,
            Err(e) if e.to_string().starts_with(OVER_LIMIT) => {
                over.push(format!("{}: {e}", path.display()))
            }
            Err(e) => not_weighable.push(format!("{}: {e}", path.display())),
        }
    }
    println!(
        "{passed} modules pass with the limits, {} refused by them, {refused_anyway} refused by the \
         prepass without the stack model, {} without frame weights:",
        over.len(),
        not_weighable.len()
    );
    for line in &not_weighable {
        println!("  {line}");
    }
    assert!(
        over.is_empty(),
        "refused by the limits:\n{}",
        over.join("\n")
    );
}
