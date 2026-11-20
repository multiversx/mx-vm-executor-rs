//! The executor does not check the signature of an import itself: it is the engine that refuses a
//! module whose import does not have the type of the VM hook, or that names a hook which does not
//! exist. The instance must not be created, and the error must say why. (The Go VM turns the error
//! into the return code of an invalid contract: see `vmhost/hosttest/executor/import_signature_test.go`.)

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
};

/// A module that imports `env.<hook>` with the given signature (the text after `func`, for example
/// `(param i64) (result i32)`) and does nothing else.
fn module_importing(hook: &str, signature: &str) -> Vec<u8> {
    let wat = format!(
        r#"(module
  (import "env" "{hook}" (func {signature}))
  (memory 1)
  (func $init)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    );
    wat2wasm(wat.as_bytes()).unwrap().to_vec()
}

/// `Ok` when the instance was created, else the text of the error.
fn instantiate(version: OpcodeVersion, wasm: &[u8]) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version: version,
            ..InstanceConfig::default()
        })
        .unwrap();
    executor
        .new_instance(wasm, &COMPILATION_OPTIONS)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `env.bigIntNew` is `(i64) -> i32` in the VM.
const CASES: &[(&str, &str, &str, &str)] = &[
    // name, hook, signature, the error ("" when the module must instantiate)
    (
        "correct signature",
        "bigIntNew",
        "(param i64) (result i32)",
        "",
    ),
    (
        "wrong parameter type",
        "bigIntNew",
        "(param i32) (result i32)",
        "incompatible import type",
    ),
    (
        "missing parameter",
        "bigIntNew",
        "(result i32)",
        "incompatible import type",
    ),
    (
        "extra parameter",
        "bigIntNew",
        "(param i64 i64) (result i32)",
        "incompatible import type",
    ),
    (
        "wrong result type",
        "bigIntNew",
        "(param i64) (result i64)",
        "incompatible import type",
    ),
    (
        "missing result",
        "bigIntNew",
        "(param i64)",
        "incompatible import type",
    ),
    (
        "unknown hook",
        "bigIntNoSuchHook",
        "(param i64) (result i32)",
        "unknown import",
    ),
];

#[test]
fn import_signatures_are_checked_by_the_engine() {
    for version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
        for (name, hook, signature, expected_error) in CASES {
            let result = instantiate(version, &module_importing(hook, signature));
            if expected_error.is_empty() {
                assert!(result.is_ok(), "{version:?}, {name}: {result:?}");
            } else {
                let error = result.expect_err(&format!("{version:?}, {name}: instantiated"));
                assert!(
                    error.contains(expected_error),
                    "{version:?}, {name}: error was {error:?}"
                );
            }
        }
    }
}
