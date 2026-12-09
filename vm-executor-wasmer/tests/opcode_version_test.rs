//! `OpcodeVersion::V1_1` drops `RefFunc` from the `V1_0` whitelist; it is the only difference.
//! The other reference-type opcodes (`RefNull`, `RefIsNull`, `TypedSelect`), the tail-call and the
//! legacy exception handling ones are in neither whitelist: they never occurred on chain.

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

/// `RefFunc`, the only opcode allowed in `V1_0` but not in `V1_1`.
fn ref_func_module() -> String {
    module_wat("(drop (ref.func $init))", "(elem declare func $init)")
}

/// Reference-type opcodes that the compiler accepts, but that no version allows, each in a
/// module of its own.
fn refused_by_every_version() -> Vec<(&'static str, String)> {
    vec![
        (
            "TypedSelect",
            module_wat(
                "(drop (select (result i32) (i32.const 1) (i32.const 2) (i32.const 0)))",
                "",
            ),
        ),
        ("RefNull", module_wat("(drop (ref.null func))", "")),
        (
            "RefIsNull",
            module_wat(
                "(drop (ref.is_null (ref.func $init)))",
                "(elem declare func $init)",
            ),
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
fn v1_0_accepts_ref_func() {
    compile(&new_executor(OpcodeVersion::V1_0), &ref_func_module())
        .unwrap_or_else(|err| panic!("RefFunc rejected by V1_0: {err}"));
}

#[test]
fn v1_1_rejects_ref_func() {
    let err = compile(&new_executor(OpcodeVersion::V1_1), &ref_func_module())
        .expect_err("RefFunc accepted by V1_1");
    assert!(
        err.contains("Unsupported operator"),
        "unexpected error {err:?}"
    );
}

#[test]
fn other_reference_type_opcodes_are_rejected_under_every_version() {
    for version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
        let executor = new_executor(version);
        for (opcode, wat) in refused_by_every_version() {
            let err = compile(&executor, &wat)
                .err()
                .unwrap_or_else(|| panic!("{opcode} accepted by {version:?}"));
            assert!(
                err.contains("Unsupported operator"),
                "{opcode} under {version:?}: unexpected error {err:?}"
            );
        }
    }
}

/// `return_call` and `return_call_indirect`: the validator of this engine does not enable the tail
/// call proposal, and no opcode version lists them.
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
    // no version has a tail call opcode, so under `centralized_errors` the whitelist of the
    // prepass, which runs first, refuses them; otherwise the validator does, where tail calls are
    // not enabled
    for (version, centralized_errors, expected) in [
        (
            OpcodeVersion::V1_0,
            false,
            "tail calls support is not enabled",
        ),
        (OpcodeVersion::V1_0, true, "Unsupported operator"),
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
    let wat = ref_func_module();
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
        .expect("an artifact compiled under V1_0 must not load under V1_1")
        .legacy_message();
    assert!(
        err.contains("different instance config"),
        "unexpected error {err:?}"
    );
}
