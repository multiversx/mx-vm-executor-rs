//! The raw-bytes check that runs before compilation (`wasmer_module_prepass.rs`): the opcode
//! whitelist, the start function (when `disallow_start_function` is set) and the reference types
//! in signatures (when `value_type_whitelist` is set), in one pass.
//!
//! Under `centralized_errors`: without it (legacy), the validator of the compiler reads the module
//! first, and its errors come first (see `binary_format_test.rs`).

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const REF_TYPES: &str = "reference types in function signatures are not allowed";
const START_FUNCTION: &str = "start function is not allowed";
const UNSUPPORTED: &str = "Error in middleware metering_middleware: Unsupported operator";

fn executor(opcode_version: OpcodeVersion, value_type_whitelist: bool) -> WasmerExecutor {
    executor_with(opcode_version, value_type_whitelist, false)
}

fn executor_with(
    opcode_version: OpcodeVersion,
    value_type_whitelist: bool,
    disallow_start_function: bool,
) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version,
            value_type_whitelist,
            disallow_start_function,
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
    let err = compile(
        &executor(OpcodeVersion::V1_1, false),
        &module("", REF_NULL_BODY),
    )
    .unwrap_err();
    assert!(err.contains(UNSUPPORTED), "{err}");
    assert!(err.contains("RefNull"), "{err}");
}

#[test]
fn whitelist_error_comes_before_the_validator_error() {
    // tail calls are not enabled in the validator; `V1_1` has no such opcode, so the whitelist
    // answers first, with the same error as for any other forbidden opcode
    let err = compile(
        &executor(OpcodeVersion::V1_1, false),
        &module("", "(return_call $init)"),
    )
    .unwrap_err();
    assert!(
        err.contains(UNSUPPORTED) && err.contains("ReturnCall"),
        "{err}"
    );
}

#[test]
fn forbidden_opcode_keeps_the_module_away_from_the_compiler() {
    // An import with a reference type in its signature panics Singlepass while compiling
    // (wasmer #5309). The whitelist finds `ref.null` in the body first, so the compiler
    // is never reached, even with `value_type_whitelist` off.
    let wat = module(
        r#"(import "env" "bigIntNew" (func (param externref)))"#,
        REF_NULL_BODY,
    );
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        compile(&executor(OpcodeVersion::V1_1, false), &wat)
    }));
    let err = outcome
        .expect("the compiler must not be reached")
        .unwrap_err();
    assert!(err.contains(UNSUPPORTED), "{err}");
}

#[test]
fn ref_types_and_opcodes_are_checked_in_the_same_pass() {
    let wat = module(
        r#"(import "env" "bigIntNew" (func (param externref)))"#,
        REF_NULL_BODY,
    );
    // the type section comes first: with the flag on, the signature is what is reported
    let err = compile(&executor(OpcodeVersion::V1_1, true), &wat).unwrap_err();
    assert!(err.contains(REF_TYPES), "{err}");
    // with the flag off only the whitelist applies
    let err = compile(&executor(OpcodeVersion::V1_1, false), &wat).unwrap_err();
    assert!(
        !err.contains(REF_TYPES) && err.contains(UNSUPPORTED),
        "{err}"
    );
}

#[test]
fn opcode_version_selects_the_whitelist() {
    let wat = module("(elem declare func $init)", "(drop (ref.func $init))");
    compile(&executor(OpcodeVersion::V1_0, false), &wat).expect("allowed in V1_0");
    assert!(compile(&executor(OpcodeVersion::V1_1, false), &wat).is_err());
}

#[test]
fn allowed_module_is_not_affected() {
    let wat = module("", "(drop (i32.add (i32.const 1) (i32.const 2)))");
    for version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
        for value_type_whitelist in [false, true] {
            compile(&executor(version, value_type_whitelist), &wat).unwrap();
        }
    }
}

#[test]
fn malformed_bytes_are_refused_by_the_prepass() {
    let wat = module("", "(drop (i32.add (i32.const 1) (i32.const 2)))");
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    // cut in the middle of the code section: refused here, not left to the compiler
    let truncated = &wasm[..wasm.len() - 6];
    let err = compile_bytes(&executor(OpcodeVersion::V1_1, true), truncated).unwrap_err();
    assert!(err.contains("malformed contract code"), "{err}");
    // neither binary nor text: refused as not binary with `disallow_text_format`, as text that
    // cannot be assembled without it (see binary_format_test.rs)
    let err = compile_bytes(&executor(OpcodeVersion::V1_1, true), b"not wasm").unwrap_err();
    assert!(err.contains("Error when converting wat"), "{err}");
    let mut executor = executor(OpcodeVersion::V1_1, true);
    executor
        .set_instance_config(InstanceConfig {
            opcode_version: OpcodeVersion::V1_1,
            value_type_whitelist: true,
            disallow_text_format: true,
            centralized_errors: true,
            ..InstanceConfig::default()
        })
        .unwrap();
    let err = compile_bytes(&executor, b"not wasm").unwrap_err();
    assert!(err.contains("not a binary WebAssembly module"), "{err}");
}

const START: &str = "(start $init)";

#[test]
fn start_function_is_rejected_before_compilation() {
    // The externref import panics Singlepass while compiling (wasmer #5309); with the
    // reference types check off, only a check before compilation keeps the compiler away.
    let wat = module(
        r#"(import "env" "bigIntNew" (func (param externref))) (start $init)"#,
        "",
    );
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        compile(&executor_with(OpcodeVersion::V1_1, false, true), &wat)
    }));
    let err = outcome
        .expect("the compiler must not be reached")
        .unwrap_err();
    assert!(err.contains(START_FUNCTION), "{err}");
}

#[test]
fn start_function_is_allowed_when_not_disallowed() {
    let wat = module(START, "");
    compile(&executor_with(OpcodeVersion::V1_1, false, false), &wat).unwrap();
    assert!(compile(&executor_with(OpcodeVersion::V1_1, false, true), &wat).is_err());
}

#[test]
fn checks_report_in_the_order_of_the_sections() {
    // type (ref types) < start < code (whitelist)
    let all = module(
        &format!(r#"(import "env" "bigIntNew" (func (param externref))) {START}"#),
        REF_NULL_BODY,
    );
    let err = compile(&executor_with(OpcodeVersion::V1_1, true, true), &all).unwrap_err();
    assert!(err.contains(REF_TYPES), "{err}");
    let err = compile(&executor_with(OpcodeVersion::V1_1, false, true), &all).unwrap_err();
    assert!(err.contains(START_FUNCTION), "{err}");
    let err = compile(&executor_with(OpcodeVersion::V1_1, false, false), &all).unwrap_err();
    assert!(err.contains(UNSUPPORTED), "{err}");
}
