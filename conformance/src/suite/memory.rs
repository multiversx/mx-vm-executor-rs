//! Instance memory, as a VM hook sees it.
//!
//! The ranges a hook asks for come from the contract, so every one of them has to be answered
//! with a result, and with the same result on every backend.

use std::sync::{Arc, Mutex};

use multiversx_chain_vm_executor::{
    ExecutorFactory, ExecutorFactoryArgs, ExecutorRuntime, InstanceConfig, InstanceRuntimeError,
    InstanceState, MemLength, MemoryError, VMHooks, VMHooksDefault,
};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, call_options, describe, wasm};

/// One page of memory, and an endpoint that reaches the host once.
const HOOK_CONTRACT: &str = r#"
(module
    (import "env" "getGasLeft" (func $getGasLeft (result i64)))
    (memory (export "memory") 1)
    (func (export "callHook") (drop (call $getGasLeft)))
)
"#;

const PAGE: MemLength = 65536;

type Outcome = Result<Vec<u8>, InstanceRuntimeError>;
type Probe = fn(&mut dyn InstanceState) -> Vec<Outcome>;

/// Runs the probe on the instance state of every host call, and keeps what it returned, so that
/// the assertions run outside the hook.
struct ProbingRuntime {
    probe: Probe,
    outcomes: Mutex<Vec<Outcome>>,
}

impl ExecutorRuntime for ProbingRuntime {
    fn with_vm_hooks(
        &self,
        instance_state: &mut dyn InstanceState,
        f: &mut dyn FnMut(&mut dyn VMHooks),
    ) {
        let outcomes = (self.probe)(instance_state);
        self.outcomes.lock().unwrap().extend(outcomes);
        f(&mut VMHooksDefault);
    }
}

/// What `probe` observes from inside a host call on this backend.
fn probe_from_a_hook(factory: &dyn ExecutorFactory, probe: Probe) -> Vec<Outcome> {
    let backend = Backend::new(factory);
    let runtime = Arc::new(ProbingRuntime {
        probe,
        outcomes: Mutex::default(),
    });
    let executor = factory
        .new_executor(ExecutorFactoryArgs::new(runtime.clone()))
        .unwrap();
    let mut instance = executor
        .new_instance(&wasm(HOOK_CONTRACT), Arc::new(InstanceConfig::default()))
        .unwrap_or_else(|err| panic!("[{}] instance creation failed: {err}", backend.name()));

    let result = instance.call("callHook", &call_options());
    assert_eq!(describe(&result), "Ok", "[{}]", backend.name());

    std::mem::take(&mut runtime.outcomes.lock().unwrap())
}

fn refused(error: MemoryError) -> Outcome {
    Err(InstanceRuntimeError::Memory(error))
}

#[conformance_test]
pub fn a_stored_range_can_be_loaded_back(factory: &dyn ExecutorFactory) {
    let outcomes = probe_from_a_hook(factory, |state| {
        vec![
            state.memory_store(PAGE - 4, b"data").map(|()| Vec::new()),
            state.memory_load_owned(PAGE - 4, 4),
            {
                let mut dest = [0; 4];
                state
                    .memory_load_to_slice(PAGE - 4, &mut dest)
                    .map(|()| dest.to_vec())
            },
        ]
    });

    assert_eq!(
        outcomes,
        [Ok(Vec::new()), Ok(b"data".to_vec()), Ok(b"data".to_vec())],
        "[{}]",
        factory.backend_name()
    );
}

#[conformance_test]
pub fn a_load_outside_the_memory_is_refused(factory: &dyn ExecutorFactory) {
    let outcomes = probe_from_a_hook(factory, |state| {
        vec![
            state.memory_load_owned(PAGE - 6, 100),
            state.memory_load_owned(PAGE, 1),
            state.memory_load_owned(PAGE + 1, 1),
            state.memory_load_owned(-1, 10),
            state.memory_load_owned(0, -1),
            state.memory_load_owned(1, MemLength::MAX),
            state
                .memory_load_to_slice(PAGE - 1, &mut [0; 2])
                .map(|()| Vec::new()),
        ]
    });

    assert_eq!(
        outcomes,
        [
            refused(MemoryError::BadBoundsUpper),
            refused(MemoryError::BadBoundsUpper),
            refused(MemoryError::BadBounds),
            refused(MemoryError::BadBounds),
            refused(MemoryError::NegativeLength),
            refused(MemoryError::BadBoundsUpper),
            refused(MemoryError::BadBoundsUpper),
        ],
        "[{}]",
        factory.backend_name()
    );
}

#[conformance_test]
pub fn a_store_outside_the_memory_is_refused(factory: &dyn ExecutorFactory) {
    let outcomes = probe_from_a_hook(factory, |state| {
        vec![
            state.memory_store(-1, b"ab").map(|()| Vec::new()),
            state.memory_store(PAGE - 1, b"ab").map(|()| Vec::new()),
            state.memory_store(PAGE + 100, b"ab").map(|()| Vec::new()),
            // nothing of a refused store is written
            state.memory_load_owned(PAGE - 1, 1),
        ]
    });

    assert_eq!(
        outcomes,
        [
            refused(MemoryError::BadBoundsLower),
            refused(MemoryError::BadBoundsUpper),
            refused(MemoryError::BadBoundsUpper),
            Ok(vec![0]),
        ],
        "[{}]",
        factory.backend_name()
    );
}

#[conformance_test]
pub fn an_empty_access_ignores_the_offset(factory: &dyn ExecutorFactory) {
    let outcomes = probe_from_a_hook(factory, |state| {
        vec![
            state.memory_load_owned(PAGE + 100, 0),
            state.memory_load_owned(-1, 0),
            state
                .memory_load_to_slice(PAGE + 100, &mut [])
                .map(|()| Vec::new()),
            state.memory_store(PAGE + 100, &[]).map(|()| Vec::new()),
            state.memory_store(-1, &[]).map(|()| Vec::new()),
        ]
    });

    assert_eq!(
        outcomes,
        vec![Ok(Vec::new()); 5],
        "[{}]",
        factory.backend_name()
    );
}

#[conformance_test]
pub fn a_clamped_load_stops_at_the_end_of_the_memory(factory: &dyn ExecutorFactory) {
    let outcomes = probe_from_a_hook(factory, |state| {
        vec![
            state.memory_load_clamped(PAGE - 2, 100),
            state.memory_load_clamped(PAGE, 1),
            state.memory_load_clamped(PAGE + 1, 1),
        ]
    });

    assert_eq!(
        outcomes,
        [
            Ok(vec![0, 0]),
            Ok(Vec::new()),
            refused(MemoryError::BadBounds),
        ],
        "[{}]",
        factory.backend_name()
    );
}
