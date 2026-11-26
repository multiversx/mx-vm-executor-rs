//! With `disallow_v128_declarations`, `v128` (SIMD) is refused everywhere a value type can be declared: Singlepass
//! panics on some of these declarations, and an unused `v128` signature compiles on x86_64 but
//! panics on arm64.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

fn module(extra: &str) -> String {
    format!(
        r#"(module
  {extra}
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

fn compile(
    wat: &str,
    disallow_ref_params: bool,
    disallow_v128_declarations: bool,
) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            disallow_ref_params,
            disallow_v128_declarations,
            // the errors of the prepass; without it, the validator refuses `v128` first, since
            // SIMD is off in the engine with `disallow_v128_declarations`
            centralized_errors: true,
            disallow_non_function_imports: true,
            ..InstanceConfig::default()
        })
        .unwrap();
    let bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&bytes, &COMPILATION_OPTIONS)
        .map(|_| ())
        .map_err(|err| err.legacy_message())
}

const V128_NOT_ALLOWED: &str = "v128 (SIMD) types are not allowed";

/// Every place where `v128` can be declared, as a module with that single occurrence.
const OCCURRENCES: &[(&str, &str)] = &[
    ("type param", "(type (func (param v128)))"),
    ("type result", "(type (func (result v128)))"),
    (
        "type param among plain",
        "(type (func (param i32 i64) (result i32))) (type (func (param i32 v128)))",
    ),
    ("function param", "(func (param v128))"),
    ("function result", "(func (result v128) unreachable)"),
    ("import param", r#"(import "env" "h" (func (param v128)))"#),
    (
        "import result",
        r#"(import "env" "h" (func (result v128)))"#,
    ),
    ("global", "(global v128 (v128.const i32x4 0 0 0 0))"),
    (
        "mutable global",
        "(global (mut v128) (v128.const i32x4 0 0 0 0))",
    ),
    ("local", "(func (local v128))"),
    (
        "local among plain",
        "(func (local i32 i64) (local v128) (local f32))",
    ),
    (
        "block result",
        "(func (block (result v128) unreachable) unreachable)",
    ),
    (
        "loop result",
        "(func (loop (result v128) unreachable) unreachable)",
    ),
    (
        "if result",
        "(func (i32.const 0) (if (result v128) (then unreachable) (else unreachable)) unreachable)",
    ),
    (
        "typed select",
        "(func (select (result v128) (unreachable) (unreachable) (unreachable)) unreachable)",
    ),
];

/// Each occurrence on its own must be refused with the v128 error, whatever `disallow_ref_params`
/// says. With the flag off nothing is asserted: Singlepass panics on some of these, and only
/// compiles others on x86_64.
#[test]
fn each_v128_occurrence_is_rejected_when_disallowed() {
    for (name, extra) in OCCURRENCES {
        for disallow_ref_params in [false, true] {
            let err = compile(&module(extra), disallow_ref_params, true)
                .expect_err(&format!("{name}: must be rejected"));
            assert!(
                err.contains(V128_NOT_ALLOWED),
                "{name}: unexpected error {err:?}"
            );
        }
    }
}

#[test]
fn v128_import_of_a_global_is_refused_as_a_non_function_import() {
    // an imported global is refused by the import rule before its type matters
    let err = compile(&module(r#"(import "env" "g" (global v128))"#), false, true).unwrap_err();
    assert!(
        err.contains("only function imports"),
        "unexpected error: {err:?}"
    );
}

#[test]
fn ref_typed_globals_and_blocks_follow_disallow_ref_params() {
    for extra in [
        "(global externref (ref.null extern))",
        "(global (mut funcref) (ref.null func))",
        "(func (block (result externref) unreachable) unreachable)",
    ] {
        let err = compile(&module(extra), true, false).unwrap_err();
        assert!(err.contains("reference types"), "{extra}: {err}");
    }
}

#[test]
fn plain_module_still_compiles() {
    compile(&module("(global (mut i64) (i64.const 1))"), true, true).unwrap();
}

#[test]
fn v128_declarations_that_compile_are_accepted_when_not_disallowed() {
    // before the flag: an unused v128 type compiles (on x86_64; arm64 panics in the trampoline,
    // which the host sees as a rejection), and SIMD stays enabled in the engine
    if cfg!(target_arch = "x86_64") {
        compile(&module("(type (func (param v128)))"), false, false).unwrap();
    }
}
