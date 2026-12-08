//! Stopping a running call from another thread.
//!
//! The two backends stop a call by unrelated means — Wasmer 2.2 by writing its breakpoint
//! global, Wasmer 7 through the store's interrupter, delivered by signal — and the host must
//! not have to know which. What it is promised is in `InstanceStopHandle`: a stop is best
//! effort, safe at any time, and a no-op when no call is running.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use multiversx_chain_vm_executor::{
    CallOptions, ExecutorFactory, Instance, InstanceCallResult, InstanceConfig, InstanceStopHandle,
    OperatorCostTable,
};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, config, describe};

/// `forever` loops until something outside stops it. Every iteration costs gas, so that a
/// stop that never lands ends the call with out-of-gas, eventually, instead of hanging the
/// test run.
const LOOPING_CONTRACT: &str = r#"
(module
    (memory (export "memory") 1)

    (func (export "doNothing"))

    (func (export "forever")
        (loop $again
            (br_if $again (i32.const 1))))
)
"#;

/// Far more than a stop needs, and few enough that a stop that never lands still ends the
/// test in seconds.
const FOREVER_POINTS_LIMIT: u64 = 10_000_000_000;

fn looping_config() -> Arc<InstanceConfig> {
    Arc::new(InstanceConfig {
        operator_cost_table: OperatorCostTable {
            opcode_i32const: 10,
            ..Default::default()
        },
        ..(*config()).clone()
    })
}

/// Calls `forever` while another thread keeps requesting a stop, until the call returns.
///
/// Requested repeatedly, not once: a stop requested before the call has started is a no-op
/// by contract, and the thread cannot tell when the call starts.
fn call_forever_while_stopping(
    instance: &mut Box<dyn Instance>,
    handle: Box<dyn InstanceStopHandle>,
) -> InstanceCallResult {
    let done = Arc::new(AtomicBool::new(false));

    let stopper = thread::spawn({
        let done = done.clone();
        move || {
            while !done.load(Ordering::Relaxed) {
                handle.request_stop();
                thread::sleep(Duration::from_millis(1));
            }
        }
    });

    let result = instance.call("forever", &CallOptions::new(FOREVER_POINTS_LIMIT));

    done.store(true, Ordering::Relaxed);
    stopper.join().expect("the stopping thread panicked");

    result
}

#[conformance_test]
pub fn a_stop_request_ends_a_running_call(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(LOOPING_CONTRACT, looping_config());
    let handle = instance.stop_handle();

    let result = call_forever_while_stopping(&mut instance, handle);

    assert!(
        matches!(result, InstanceCallResult::Interrupted),
        "[{}] expected the call to be interrupted, got {}",
        backend.name(),
        describe(&result)
    );
}

#[conformance_test]
pub fn a_stop_request_with_no_call_running_is_a_no_op(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(LOOPING_CONTRACT, looping_config());

    // Nothing is running, so this must not linger and stop the next call.
    instance.stop_handle().request_stop();

    backend.call_ok(&mut instance, "doNothing");
}

#[conformance_test]
pub fn an_instance_runs_again_after_being_stopped(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(LOOPING_CONTRACT, looping_config());

    let handle = instance.stop_handle();
    let result = call_forever_while_stopping(&mut instance, handle);
    assert!(
        matches!(result, InstanceCallResult::Interrupted),
        "[{}] expected the call to be interrupted, got {}",
        backend.name(),
        describe(&result)
    );

    // Under the same generous limit as the stopped call: the points it spent stay on the
    // instance's counter, and how many that is depends on how quickly the stop landed.
    let result = instance.call("doNothing", &CallOptions::new(FOREVER_POINTS_LIMIT));
    assert!(
        matches!(result, InstanceCallResult::Ok),
        "[{}] expected doNothing to succeed, got {}",
        backend.name(),
        describe(&result)
    );
}

#[conformance_test]
pub fn a_stop_handle_taken_before_a_reset_still_works(factory: &dyn ExecutorFactory) {
    // Wasmer 7 rebuilds the store on reset, and an interrupter names one store: a handle that
    // kept pointing at the old one would silently stop nothing.
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(LOOPING_CONTRACT, looping_config());

    let handle = instance.stop_handle();
    backend.reset(&mut instance);

    let result = call_forever_while_stopping(&mut instance, handle);

    assert!(
        matches!(result, InstanceCallResult::Interrupted),
        "[{}] expected the call to be interrupted, got {}",
        backend.name(),
        describe(&result)
    );
}
