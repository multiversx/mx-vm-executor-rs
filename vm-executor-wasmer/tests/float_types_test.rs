//! With `disallow_float_declarations`, `f32` and `f64` are refused everywhere a value type can be
//! declared. The float opcodes are not on the whitelist, so a declared float is never used.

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

const FLOAT_NOT_ALLOWED: &str = "float types are not allowed";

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

fn compile(wat: &str, disallow_float_declarations: bool) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            disallow_float_declarations,
            ..InstanceConfig::default()
        })
        .unwrap();
    let bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&bytes, &COMPILATION_OPTIONS)
        .map(|_| ())
        .map_err(|err| err.legacy_message())
}

/// Every place where a float can be declared, as a module with that single occurrence, for each
/// of `f32` and `f64`.
fn occurrences(ty: &str) -> Vec<(String, String)> {
    let cases = [
        ("type param", format!("(type (func (param {ty})))")),
        ("type result", format!("(type (func (result {ty})))")),
        (
            "type param among plain",
            format!("(type (func (param i32 i64) (result i32))) (type (func (param i32 {ty})))"),
        ),
        ("function param", format!("(func (param {ty}))")),
        (
            "function result",
            format!("(func (result {ty}) unreachable)"),
        ),
        (
            "import param",
            format!(r#"(import "env" "h" (func (param {ty})))"#),
        ),
        (
            "import result",
            format!(r#"(import "env" "h" (func (result {ty})))"#),
        ),
        ("global", format!("(global {ty} ({ty}.const 0))")),
        (
            "mutable global",
            format!("(global (mut {ty}) ({ty}.const 0))"),
        ),
        ("local", format!("(func (local {ty}))")),
        (
            "local among plain",
            format!("(func (local i32 i64) (local {ty}) (local i32))"),
        ),
        (
            "block result",
            format!("(func (block (result {ty}) unreachable) unreachable)"),
        ),
        (
            "loop result",
            format!("(func (loop (result {ty}) unreachable) unreachable)"),
        ),
        (
            "if result",
            format!(
                "(func (i32.const 0) (if (result {ty}) (then unreachable) (else unreachable)) unreachable)"
            ),
        ),
        (
            "typed select",
            format!(
                "(func (select (result {ty}) (unreachable) (unreachable) (unreachable)) unreachable)"
            ),
        ),
    ];
    cases
        .into_iter()
        .map(|(name, wat)| (format!("{ty}, {name}"), wat))
        .collect()
}

#[test]
fn each_float_occurrence_is_rejected_when_disallowed() {
    for ty in ["f32", "f64"] {
        for (name, extra) in occurrences(ty) {
            let err =
                compile(&module(&extra), true).expect_err(&format!("{name}: must be rejected"));
            assert!(
                err.contains(FLOAT_NOT_ALLOWED),
                "{name}: unexpected error {err:?}"
            );
        }
    }
}

#[test]
fn float_declarations_are_accepted_when_not_disallowed() {
    // the behavior before the flag: declared, never computed with
    for extra in [
        "(type (func (param f32 f64) (result f64)))",
        "(func (param f32) (result f64) unreachable)",
        "(func (local f32 f64))",
        "(global f64 (f64.const 0))",
    ] {
        compile(&module(extra), false).unwrap_or_else(|err| panic!("{extra}: {err}"));
    }
}

#[test]
fn plain_module_still_compiles() {
    compile(&module("(global (mut i64) (i64.const 1))"), true).unwrap();
}
