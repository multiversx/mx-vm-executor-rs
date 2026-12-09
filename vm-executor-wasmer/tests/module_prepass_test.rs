//! The raw-bytes check that runs before compilation (`wasmer_module_prepass.rs`): the opcode
//! whitelist, the start function and the value types, in one pass.
//!
//! Under `centralized_errors`: without it (legacy), the validator of the compiler reads the module
//! first, and its errors come first (see `binary_format_test.rs`).

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const REF_TYPES: &str = "reference types in function signatures are not allowed";
const START_FUNCTION: &str = "start function is not allowed";
const UNSUPPORTED: &str = "Error in middleware metering_middleware: Unsupported operator";

fn executor(opcode_version: OpcodeVersion) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version,
            centralized_errors: true,
            ..InstanceConfig::default()
        })
        .unwrap();
    executor
}

fn compile_bytes(executor: &WasmerExecutor, wasm: &[u8]) -> Result<(), String> {
    executor
        .new_instance(wasm, &OPTIONS)
        .map(|_| ())
        .map_err(|e| e.legacy_message())
}

fn compile(executor: &WasmerExecutor, wat: &str) -> Result<(), String> {
    compile_bytes(executor, &wat2wasm(wat.as_bytes()).unwrap())
}

/// `ref.null` in the body: allowed by `V1_0`, not by `V1_1`.
const REF_NULL_BODY: &str = "(drop (ref.is_null (ref.null func)))";

fn module(extra: &str, body: &str) -> String {
    format!(
        r#"(module
  {extra}
  (func $init {body})
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

#[test]
fn forbidden_opcode_is_rejected_with_the_middleware_error() {
    let err = compile(&executor(OpcodeVersion::V1_1), &module("", REF_NULL_BODY)).unwrap_err();
    assert!(err.contains(UNSUPPORTED), "{err}");
    assert!(err.contains("RefNull"), "{err}");
}

#[test]
fn whitelist_error_comes_before_the_validator_error() {
    // tail calls are not enabled in the validator; `V1_1` has no such opcode, so the whitelist
    // answers first, with the same error as for any other forbidden opcode
    let err = compile(
        &executor(OpcodeVersion::V1_1),
        &module("", "(return_call $init)"),
    )
    .unwrap_err();
    assert!(
        err.contains(UNSUPPORTED) && err.contains("ReturnCall"),
        "{err}"
    );
}

#[test]
fn ref_types_and_opcodes_are_checked_in_the_same_pass() {
    let wat = module(
        r#"(import "env" "bigIntNew" (func (param externref)))"#,
        REF_NULL_BODY,
    );
    // the type section comes first: the signature is what is reported, and the compiler, which
    // panics on it (wasmer #5309), is never reached
    let err = compile(&executor(OpcodeVersion::V1_1), &wat).unwrap_err();
    assert!(err.contains(REF_TYPES), "{err}");
}

#[test]
fn opcode_version_selects_the_whitelist() {
    let wat = module("(elem declare func $init)", "(drop (ref.func $init))");
    compile(&executor(OpcodeVersion::V1_0), &wat).expect("allowed in V1_0");
    assert!(compile(&executor(OpcodeVersion::V1_1), &wat).is_err());
}

#[test]
fn allowed_module_is_not_affected() {
    let wat = module("", "(drop (i32.add (i32.const 1) (i32.const 2)))");
    for version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
        compile(&executor(version), &wat).unwrap();
    }
}

#[test]
fn malformed_bytes_are_refused_by_the_prepass() {
    let wat = module("", "(drop (i32.add (i32.const 1) (i32.const 2)))");
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    // cut in the middle of the code section: refused here, not left to the compiler
    let truncated = &wasm[..wasm.len() - 6];
    let err = compile_bytes(&executor(OpcodeVersion::V1_1), truncated).unwrap_err();
    assert!(err.contains("malformed contract code"), "{err}");
    // not binary: refused before anything reads it (see binary_format_test.rs)
    let err = compile_bytes(&executor(OpcodeVersion::V1_1), b"not wasm").unwrap_err();
    assert!(err.contains("not a binary WebAssembly module"), "{err}");
}

const START: &str = "(start $init)";

#[test]
fn start_function_is_rejected_before_compilation() {
    let err = compile(&executor(OpcodeVersion::V1_1), &module(START, "")).unwrap_err();
    assert!(err.contains(START_FUNCTION), "{err}");
}

#[test]
fn checks_report_in_the_order_of_the_sections() {
    // type (ref types) < start < code (whitelist)
    let all = module(
        &format!(r#"(import "env" "bigIntNew" (func (param externref))) {START}"#),
        REF_NULL_BODY,
    );
    let err = compile(&executor(OpcodeVersion::V1_1), &all).unwrap_err();
    assert!(err.contains(REF_TYPES), "{err}");
    let start_and_code = module(START, REF_NULL_BODY);
    let err = compile(&executor(OpcodeVersion::V1_1), &start_and_code).unwrap_err();
    assert!(err.contains(START_FUNCTION), "{err}");
}
