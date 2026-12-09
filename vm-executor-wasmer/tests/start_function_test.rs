//! A WebAssembly start function (section id 8) is invoked by the engine as
//! part of instantiation, i.e. inside `wasmer::Instance::new`, before any
//! exported function can be called and before the host has an active instance
//! registered. Allowing it would let guest code run during instantiation,
//! which breaks metering/breakpoint accounting on the host side and makes
//! results depend on warm-vs-cold instance state (a warm `reset()` does not
//! re-run the start function). The executor rejects such modules from the raw
//! bytes, before compilation.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceLegacy, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

/// Module with a start function that writes a marker to linear memory. If the
/// start function were allowed to run, address 0 would hold the marker before
/// instantiation returns.
const START_FUNCTION_WAT: &str = r#"
(module
  (func $start
    (i32.store8 (i32.const 0) (i32.const 42)))
  (start $start)
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
"#;

/// The start function is an imported VM hook.
const IMPORTED_START_FUNCTION_WAT: &str = r#"
(module
  (import "env" "checkNoPayment" (func $hook))
  (start $hook)
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
"#;

/// Same module without the start section: it must still instantiate cleanly,
/// so the check does not reject ordinary contracts.
const NO_START_FUNCTION_WAT: &str = r#"
(module
  (func $start
    (i32.store8 (i32.const 0) (i32.const 42)))
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
"#;

const START_FUNCTION_NOT_ALLOWED: &str = "start function is not allowed";

fn try_new_instance(wat: &str) -> Result<Box<dyn InstanceLegacy>, String> {
    let executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .map_err(|err| err.legacy_message())
}

#[test]
fn start_function_is_rejected() {
    for wat in [START_FUNCTION_WAT, IMPORTED_START_FUNCTION_WAT] {
        let Err(err) = try_new_instance(wat) else {
            panic!("instantiation must fail for a module with a start function");
        };
        assert!(
            err.contains(START_FUNCTION_NOT_ALLOWED),
            "unexpected error: {err:?}"
        );
    }
}

#[test]
fn module_without_start_function_is_accepted() {
    let instance = try_new_instance(NO_START_FUNCTION_WAT)
        .expect("a module without a start function must instantiate");

    // Instantiation must not have run any guest code: the marker that the
    // start function would have written is absent.
    assert_eq!(instance.memory_load(0, 1).unwrap(), [0]);
}
