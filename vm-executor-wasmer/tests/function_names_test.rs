//! The executor checks the names of the exported functions of the instance, always: letters,
//! digits and underscore only, no leading digit, under 256 bytes. Names with a NUL byte or `|` used
//! to corrupt the list that the C API gives to the host, hiding the exports after them from its
//! checks. The arity of the functions, the reserved and the protected names are the host's.
//!
//! The contracts are WAT, like in the other executor tests. A NUL byte in a name is `\00`.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, MAX_FUNCTION_NAME_LENGTH,
    VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const INVALID_NAME: &str = "invalid function (invalid name)";

/// A module whose functions are all void (`$f`), with one export per name. The names are the text
/// between the quotes in WAT, so escapes like `\00` can be used.
fn module_exporting(names: &[&str]) -> String {
    let exports: String = names
        .iter()
        .map(|name| format!("(export \"{name}\" (func $f))\n  "))
        .collect();
    format!(
        r#"(module
  (memory 1)
  (func $f)
  (export "memory" (memory 0))
  {exports})"#
    )
}

fn compile(wat: &str) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig::default())
        .unwrap();
    executor
        .new_instance(&wat2wasm(wat.as_bytes()).unwrap(), &COMPILATION_OPTIONS)
        .map(|_| ())
        .map_err(|err| err.legacy_message())
}

#[test]
fn valid_names_pass() {
    // reserved and protected names are the host's to refuse, not the executor's
    compile(&module_exporting(&[
        "init",
        "callBack",
        "_a1",
        "upgrade",
        "getGasLeft",
        "transferValueOnly",
    ]))
    .unwrap();
}

#[test]
fn invalid_names_are_refused() {
    let cases = [
        ("NUL inside", r"a\00b"),
        ("trailing NUL", r"a\00"),
        ("only NUL", r"\00"),
        ("separator", "a|b"),
        ("leading digit", "1abc"),
        ("space", "a b"),
        ("dash", "a-b"),
        ("dot", "a.b"),
        ("utf-8", "é"),
        ("newline", r"a\0ab"),
    ];
    for (what, name) in cases {
        let err = compile(&module_exporting(&["init", name])).expect_err(what);
        assert!(err.contains(INVALID_NAME), "{what}: {err}");
    }
}

/// The finding: a first export with a NUL, then a protected name after it. The module is refused
/// before the host sees any list.
#[test]
fn nul_name_hiding_a_protected_endpoint_is_refused() {
    let err = compile(&module_exporting(&[r"ok\00x", "transferValueOnly"])).unwrap_err();
    assert!(err.contains(INVALID_NAME), "{err}");
}

#[test]
fn name_length_limit() {
    let longest = "a".repeat(MAX_FUNCTION_NAME_LENGTH - 1);
    let too_long = "a".repeat(MAX_FUNCTION_NAME_LENGTH);
    compile(&module_exporting(&[&longest])).unwrap();
    for name in [too_long.as_str(), ""] {
        let err = compile(&module_exporting(&[name])).unwrap_err();
        assert!(err.contains(INVALID_NAME), "{err}");
    }
}

#[test]
fn every_export_of_a_function_is_checked() {
    // the same function exported under a good and a bad name
    let err = compile(&module_exporting(&["init", "good", "bad name"])).unwrap_err();
    assert!(err.contains(INVALID_NAME), "{err}");
}

#[test]
fn non_function_exports_are_not_checked() {
    // a global named like nothing a function could be called
    let wat = r#"(module
  (memory 1)
  (global $g i32 (i32.const 0))
  (func $init)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "not a function name" (global $g)))"#;
    compile(wat).unwrap();
}

/// The arity is not checked here: the host does.
#[test]
fn arity_is_not_checked() {
    let wat = r#"(module
  (memory 1)
  (func $init)
  (func $endpoint (param i32))
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "endpoint" (func $endpoint)))"#;
    compile(wat).unwrap();
}

/// Every other error of the instance creation comes first, as it did when the host verified the
/// exports afterwards.
#[test]
fn other_errors_are_reported_before_the_names() {
    let bad_export = r#"(export "1abc" (func $f))"#;
    let cases = [
        (
            "forbidden opcode",
            format!(
                r#"(module (memory 1) (export "memory" (memory 0))
  (func $f f32.const 0 drop) {bad_export})"#
            ),
            "Unsupported operator",
        ),
        (
            "unknown import",
            format!(
                r#"(module (import "env" "noSuchHook" (func)) (memory 1)
  (export "memory" (memory 0)) (func $f) {bad_export})"#
            ),
            "unknown import",
        ),
        (
            "no memory",
            format!(r#"(module (func $f) {bad_export})"#),
            "memory",
        ),
        (
            "memory too large",
            format!(r#"(module (memory 21) (export "memory" (memory 0)) (func $f) {bad_export})"#),
            "memory",
        ),
    ];
    for (what, wat, expected) in cases {
        let err = compile(&wat).expect_err(what);
        assert!(err.contains(expected), "{what}: {err}");
        assert!(!err.contains(INVALID_NAME), "{what}: {err}");
    }
}
