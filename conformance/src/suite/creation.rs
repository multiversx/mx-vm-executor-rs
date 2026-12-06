//! Creation and introspection.

use multiversx_chain_vm_executor::{
    ExecutorFactory, InstanceCallResult, InstanceCreationError, InstanceRuntimeError,
};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, CONTRACT, call_options, config, describe};

#[conformance_test]
pub fn a_contract_compiles_and_runs(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance(CONTRACT);
    backend.call_ok(&mut instance, "doNothing");
}

#[conformance_test]
pub fn invalid_wasm_is_refused(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let result = backend
        .executor()
        .new_instance(b"this is not wasm", config());
    assert!(
        result.is_err(),
        "[{}] arbitrary bytes were accepted as a module",
        backend.name()
    );
}

/// Test frameworks put a `MISSING:{path}` placeholder where a wasm file could not be found.
/// Every backend reports it as the contract not being available, rather than trying to compile
/// it: a host that composes executors relies on that to try the next one.
#[conformance_test]
pub fn a_missing_contract_placeholder_is_not_available(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let result = backend
        .executor()
        .new_instance(b"MISSING:\"contract.wasm\"", config());

    match result {
        Err(InstanceCreationError::ContractNotAvailable(message)) => assert_eq!(
            message.0,
            "Contract MISSING:\"contract.wasm\"",
            "[{}] unexpected message",
            backend.name()
        ),
        Err(err) => panic!(
            "[{}] expected ContractNotAvailable, got {err}",
            backend.name()
        ),
        Ok(_) => panic!(
            "[{}] a placeholder was accepted as a module",
            backend.name()
        ),
    }
}

#[conformance_test]
pub fn exported_function_names_are_reported(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let instance = backend.instance(CONTRACT);
    let mut names = instance.get_exported_function_names();
    names.sort();

    assert_eq!(
        names,
        vec![
            "bump",
            "doNothing",
            "expect_one",
            "expect_pristine",
            "scribble",
            "spin",
            "takesAnArgument",
        ],
        "[{}]",
        backend.name()
    );
}

#[conformance_test]
pub fn imported_function_names_are_reported(factory: &dyn ExecutorFactory) {
    const IMPORTS: &str = r#"
    (module
        (import "env" "getGasLeft" (func $getGasLeft (result i64)))
        (import "env" "signalError" (func $signalError (param i32 i32)))
        (memory (export "memory") 1)
        (func (export "doNothing")))
    "#;

    let backend = Backend::new(factory);
    let instance = backend.instance(IMPORTS);
    let mut names = instance.get_imported_function_names();
    names.sort();

    assert_eq!(
        names,
        vec!["getGasLeft", "signalError"],
        "[{}]",
        backend.name()
    );
}

#[conformance_test]
pub fn has_function_answers_both_ways(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let instance = backend.instance(CONTRACT);

    assert!(instance.has_function("doNothing"), "[{}]", backend.name());
    assert!(
        !instance.has_function("noSuchFunction"),
        "[{}]",
        backend.name()
    );
}

#[conformance_test]
pub fn a_missing_function_is_not_an_error(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance(CONTRACT);

    // Distinct from a trap on purpose: the host turns this into a return code, not a failure.
    assert!(
        matches!(
            instance.call("noSuchFunction", &call_options()),
            InstanceCallResult::FunctionNotFound
        ),
        "[{}] calling a missing function should report FunctionNotFound",
        backend.name()
    );
}

#[conformance_test]
pub fn a_trap_is_reported_as_a_runtime_error(factory: &dyn ExecutorFactory) {
    const TRAPS: &str = r#"
    (module
        (memory (export "memory") 1)
        (func (export "boom") unreachable))
    "#;

    let backend = Backend::new(factory);
    let mut instance = backend.instance(TRAPS);
    let result = instance.call("boom", &call_options());

    assert!(
        matches!(
            result,
            InstanceCallResult::RuntimeError(InstanceRuntimeError::CallFailed(_))
        ),
        "[{}] expected a failed call, got {}",
        backend.name(),
        describe(&result)
    );
}

#[conformance_test]
pub fn signatures_are_checked_against_the_contract_abi(factory: &dyn ExecutorFactory) {
    const VOID_ONLY: &str = r#"
    (module
        (memory (export "memory") 1)
        (func (export "doNothing")))
    "#;

    let backend = Backend::new(factory);
    assert!(
        backend.instance(VOID_ONLY).check_signatures(),
        "[{}] a contract whose endpoints are all void should pass",
        backend.name()
    );
    assert!(
        !backend.instance(CONTRACT).check_signatures(),
        "[{}] takesAnArgument should fail the check",
        backend.name()
    );
}
