//! `OpcodeVersion::V1_1` drops the reference-type, tail-call and legacy exception
//! handling opcodes from the `V1_0` whitelist. The reference-type opcodes below compile under
//! `V1_0` with this engine, so they show the difference. The tail-call and exception handling
//! ones are already rejected earlier, by the validator, under both versions (see
//! `tail_calls_are_rejected_under_every_version`).

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

fn module_wat(init_body: &str, extra: &str) -> String {
    format!(
        r#"(module
  {extra}
  (func $init {init_body})
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

/// Opcodes allowed in `V1_0` but not in `V1_1`, each in a module of its own.
fn removed_in_v1_1() -> Vec<(&'static str, String)> {
    vec![
        (
            "TypedSelect",
            module_wat(
                "(drop (select (result i32) (i32.const 1) (i32.const 2) (i32.const 0)))",
                "",
            ),
        ),
        (
            "RefNull",
            module_wat("(drop (ref.is_null (ref.null func)))", ""),
        ),
        (
            "RefFunc",
            module_wat("(drop (ref.func $init))", "(elem declare func $init)"),
        ),
    ]
}

/// A module that only uses opcodes allowed in every version.
fn allowed_everywhere() -> String {
    module_wat("(drop (i32.add (i32.const 1) (i32.const 2)))", "")
}

fn new_executor(opcode_version: OpcodeVersion) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version,
            ..InstanceConfig::default()
        })
        .unwrap();
    executor
}

fn compile(executor: &WasmerExecutor, wat: &str) -> Result<(), String> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .map(|_| ())
        .map_err(|err| err.legacy_message())
}

#[test]
fn v1_0_accepts_opcodes_removed_in_v1_1() {
    let executor = new_executor(OpcodeVersion::V1_0);
    for (opcode, wat) in removed_in_v1_1() {
        compile(&executor, &wat).unwrap_or_else(|err| panic!("{opcode} rejected by V1_0: {err}"));
    }
}

#[test]
fn v1_1_rejects_removed_opcodes() {
    let executor = new_executor(OpcodeVersion::V1_1);
    for (opcode, wat) in removed_in_v1_1() {
        let err = compile(&executor, &wat)
            .err()
            .unwrap_or_else(|| panic!("{opcode} accepted by V1_1"));
        assert!(
            err.contains("Unsupported operator"),
            "{opcode}: unexpected error {err:?}"
        );
    }
}

/// `return_call` and `return_call_indirect`: the validator of this engine does not enable the tail
/// call proposal. `V1_0` still lists them in its whitelist, so under `V1_0` the validator
/// refuses them. `V1_1` does not list them, so the whitelist check, which runs before the
/// validator, refuses them first.
fn tail_call_modules() -> Vec<(&'static str, String)> {
    vec![
        ("ReturnCall", module_wat("(return_call $init)", "")),
        (
            "ReturnCallIndirect",
            module_wat(
                "(return_call_indirect (type $void) (i32.const 0))",
                "(type $void (func)) (table 1 1 funcref) (elem (i32.const 0) $init)",
            ),
        ),
    ]
}

#[test]
fn tail_calls_are_rejected_under_every_version() {
    // `V1_1` has no tail call opcode, so the whitelist of the prepass refuses them, when it runs
    // first; otherwise the validator does, where tail calls are not enabled (with the fixed error
    // of a failed compilation, under `centralized_errors`)
    for (version, centralized_errors, expected) in [
        (
            OpcodeVersion::V1_0,
            false,
            "tail calls support is not enabled",
        ),
        (OpcodeVersion::V1_0, true, "contract compilation failed"),
        (
            OpcodeVersion::V1_1,
            false,
            "tail calls support is not enabled",
        ),
        (OpcodeVersion::V1_1, true, "Unsupported operator"),
    ] {
        let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
        executor
            .set_instance_config(InstanceConfig {
                opcode_version: version,
                centralized_errors,
                ..InstanceConfig::default()
            })
            .unwrap();
        for (opcode, wat) in tail_call_modules() {
            let err = compile(&executor, &wat)
                .err()
                .unwrap_or_else(|| panic!("{opcode} accepted by {version:?}"));
            assert!(
                err.contains(expected),
                "{opcode} under {version:?}, centralized_errors {centralized_errors}: unexpected error {err:?}"
            );
        }
    }
}

#[test]
fn v1_1_accepts_common_opcodes() {
    let executor = new_executor(OpcodeVersion::V1_1);
    compile(&executor, &allowed_everywhere()).unwrap();
}

#[test]
fn cache_from_before_opcode_version_change_is_rejected() {
    // Compile under V1_0, then switch the executor to V1_1: an artifact compiled
    // under the old whitelist must not be accepted from the cache. The cached
    // artifact has already been through the whitelist, so the executor cannot
    // re-check it; instead the cache records the config it was compiled under,
    // and an entry from another config is refused.
    let (opcode, wat) = removed_in_v1_1().remove(0);
    let mut executor = new_executor(OpcodeVersion::V1_0);
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    let cache_bytes = executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .unwrap()
        .cache()
        .unwrap();

    executor
        .set_instance_config(InstanceConfig {
            opcode_version: OpcodeVersion::V1_1,
            ..InstanceConfig::default()
        })
        .unwrap();

    let err = executor
        .new_instance_from_cache(&cache_bytes, &COMPILATION_OPTIONS)
        .err()
        .unwrap_or_else(|| {
            panic!("{opcode}: an artifact compiled under V1_0 must not load under V1_1")
        })
        .legacy_message();
    assert!(
        err.contains("different instance config"),
        "{opcode}: unexpected error {err:?}"
    );
}
