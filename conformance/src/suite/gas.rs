//! Gas.

use multiversx_chain_vm_executor::{BreakpointValue, ExecutorFactory, InstanceCallResult};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, CONTRACT, describe, metered_options};

#[conformance_test]
pub fn a_metered_call_costs_something(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    assert_eq!(
        instance.get_points_used().unwrap(),
        0,
        "[{}] a fresh instance has spent nothing",
        backend.name()
    );

    backend.call_ok(&mut instance, "bump");

    assert!(
        instance.get_points_used().unwrap() > 0,
        "[{}] the call should have cost something",
        backend.name()
    );
}

#[conformance_test]
pub fn gas_accumulates_across_calls(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    backend.call_ok(&mut instance, "bump");
    let after_one = instance.get_points_used().unwrap();

    backend.call_ok(&mut instance, "bump");
    let after_two = instance.get_points_used().unwrap();

    assert!(
        after_two > after_one,
        "[{}] the counter is per instance, not per call: {after_one} then {after_two}",
        backend.name()
    );
}

#[conformance_test]
pub fn exhausting_the_limit_stops_the_contract(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    // "spin" loops a million times; a handful of points cannot pay for it.
    let result = instance.call("spin", 100);

    assert!(
        matches!(
            result,
            InstanceCallResult::Breakpoint(BreakpointValue::OutOfGas)
        ),
        "[{}] expected an out-of-gas breakpoint, got {}",
        backend.name(),
        describe(&result)
    );
}

#[conformance_test]
pub fn points_set_between_calls_are_reported(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    instance.set_points_used(1234).unwrap();

    assert_eq!(
        instance.get_points_used().unwrap(),
        1234,
        "[{}] the counter should hold what the host set",
        backend.name()
    );
}

#[conformance_test]
pub fn points_set_between_calls_count_toward_the_limit(factory: &dyn ExecutorFactory) {
    // A host charges gas between calls (an async step, a refund), and the next call has to
    // be measured against the counter it left: anything else lets a contract spend the same
    // gas twice.
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    instance.set_points_used(1_000).unwrap();
    let result = instance.call("bump", 1_000);

    assert!(
        matches!(
            result,
            InstanceCallResult::Breakpoint(BreakpointValue::OutOfGas)
        ),
        "[{}] expected an out-of-gas breakpoint, got {}",
        backend.name(),
        describe(&result)
    );
}
