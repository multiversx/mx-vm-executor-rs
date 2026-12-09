//! Singlepass panics (`todo!`) while compiling a function or import whose
//! signature has a `funcref`/`externref` parameter or result (wasmer #5309). Locals of those
//! types are refused too. The executor rejects such modules from the raw bytes, before
//! compilation, so the panic is never reached.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, InstanceLegacy, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const REF_NOT_ALLOWED: &str = "reference types in function signatures are not allowed";

fn module_with_func_type(ty: &str) -> String {
    format!(
        r#"(module
  (func $init)
  (func $f {ty} unreachable)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

const FUNCREF_PARAM: &str = "(param funcref)";
const EXTERNREF_PARAM: &str = "(param i32 externref)";
const FUNCREF_RESULT: &str = "(result funcref)";
const EXTERNREF_RESULT: &str = "(result externref)";

const REF_IMPORT_WAT: &str = r#"(module
  (import "env" "bigIntNew" (func (param externref)))
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

const PLAIN_WAT: &str = r#"(module
  (func $init)
  (func $f (param i32 i64) (result i64) unreachable)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

fn new_executor() -> WasmerExecutor {
    WasmerExecutor::new(Box::new(VMHooksLegacyDefault))
}

fn try_new_instance(
    executor: &WasmerExecutor,
    wat: &str,
) -> Result<Box<dyn InstanceLegacy>, String> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .map_err(|err| err.legacy_message())
}

fn assert_rejected(wat: &str) {
    let Err(err) = try_new_instance(&new_executor(), wat) else {
        panic!("module with a reference type in a signature must be rejected");
    };
    assert!(err.contains(REF_NOT_ALLOWED), "unexpected error: {err:?}");
}

#[test]
fn ref_types_in_function_signatures_are_rejected() {
    for ty in [
        FUNCREF_PARAM,
        EXTERNREF_PARAM,
        FUNCREF_RESULT,
        EXTERNREF_RESULT,
    ] {
        assert_rejected(&module_with_func_type(ty));
    }
}

#[test]
fn ref_types_in_import_signatures_are_rejected() {
    assert_rejected(REF_IMPORT_WAT);
}

fn module_with_locals(first_function_locals: &str, second_function_locals: &str) -> String {
    format!(
        r#"(module
  (func $init {first_function_locals})
  (func $f {second_function_locals})
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

#[test]
fn ref_typed_locals_are_rejected() {
    // locals are declared in the function body, not in the type section: the signatures here
    // are all plain
    for locals in [
        "(local funcref)",
        "(local externref)",
        "(local i32 externref)",
        "(local i64) (local funcref) (local f32)",
    ] {
        // in the first function, and in a later one
        assert_rejected(&module_with_locals(locals, ""));
        assert_rejected(&module_with_locals("", locals));
    }
}

#[test]
fn unused_ref_typed_local_is_rejected() {
    assert_rejected(&module_with_locals("(local externref) nop", ""));
}

#[test]
fn plain_locals_are_accepted() {
    let wat = module_with_locals("(local i32 i64) (local $a i32)", "(local i32) (local i32)");
    try_new_instance(&new_executor(), &wat).expect("plain locals must instantiate");
}

#[test]
fn module_without_ref_types_is_accepted() {
    try_new_instance(&new_executor(), PLAIN_WAT).expect("plain module must instantiate");
}

#[test]
fn malformed_bytes_are_refused_by_the_prepass() {
    // the prepass runs first: without `centralized_errors`, the validator refuses them first
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            centralized_errors: true,
            ..InstanceConfig::default()
        })
        .unwrap();
    let err = executor
        .new_instance(
            &[0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, 1, 0xff],
            &COMPILATION_OPTIONS,
        )
        .err()
        .expect("malformed module must fail")
        .legacy_message();
    assert!(
        err.contains("malformed contract code"),
        "unexpected error: {err:?}"
    );
}
