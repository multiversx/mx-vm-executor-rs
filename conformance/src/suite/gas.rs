//! Gas.

use multiversx_chain_vm_executor::{
    BreakpointValue, CallOptions, ExecutorFactory, InstanceCallResult,
};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, CONTRACT, call_options, describe, metered_config};

fn assert_out_of_gas(backend: &Backend, result: &InstanceCallResult) {
    assert!(
        matches!(
            result,
            InstanceCallResult::Breakpoint(BreakpointValue::OutOfGas)
        ),
        "[{}] expected an out-of-gas breakpoint, got {}",
        backend.name(),
        describe(result)
    );
}

#[conformance_test]
pub fn a_metered_call_costs_something(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, metered_config());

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
    let mut instance = backend.instance_with(CONTRACT, metered_config());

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
    let mut instance = backend.instance_with(CONTRACT, metered_config());

    // "spin" loops a million times; a handful of points cannot pay for it.
    let result = instance.call("spin", &CallOptions::new(100));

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
    let mut instance = backend.instance_with(CONTRACT, metered_config());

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
    let mut instance = backend.instance_with(CONTRACT, metered_config());

    instance.set_points_used(1_000).unwrap();
    let result = instance.call("bump", &CallOptions::new(1_000));

    assert_out_of_gas(&backend, &result);
}

#[conformance_test]
pub fn a_lower_limit_on_a_later_call_applies(factory: &dyn ExecutorFactory) {
    // The limit is per call: one call's generous limit must not carry over to the next.
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, metered_config());

    backend.call_ok(&mut instance, "bump");
    let spent = instance.get_points_used().unwrap();

    // Exactly what is already spent, so the next "bump", which costs something, cannot fit.
    let result = instance.call("bump", &CallOptions::new(spent));

    assert_out_of_gas(&backend, &result);
}

#[conformance_test]
pub fn a_reset_does_not_restore_an_earlier_limit(factory: &dyn ExecutorFactory) {
    // A reset puts the instance's globals back to their initial values, and the limit lives in
    // one: whatever the next call is given must be what governs it, in both directions.
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, metered_config());

    // A tight limit, then a reset: the next call has room again.
    let result = instance.call("spin", &CallOptions::new(100));
    assert_out_of_gas(&backend, &result);
    backend.reset(&mut instance);
    backend.call_ok(&mut instance, "bump");

    // A generous limit, then a reset: the next call is held to its own tight one.
    let result = instance.call("doNothing", &call_options());
    assert!(
        matches!(result, InstanceCallResult::Ok),
        "[{}] expected doNothing to succeed, got {}",
        backend.name(),
        describe(&result)
    );
    backend.reset(&mut instance);
    let result = instance.call("spin", &CallOptions::new(100));
    assert_out_of_gas(&backend, &result);
}

#[conformance_test]
pub fn an_instance_runs_again_after_running_out_of_gas(factory: &dyn ExecutorFactory) {
    // The breakpoint belongs to the call that hit it: without a reset, the next call must
    // neither be stopped by it nor be reported as stopped by it.
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, metered_config());

    let result = instance.call("spin", &CallOptions::new(100));
    assert_out_of_gas(&backend, &result);
    instance.set_points_used(0).unwrap();
    backend.call_ok(&mut instance, "expect_pristine");

    let result = instance.call("spin", &CallOptions::new(100));
    assert_out_of_gas(&backend, &result);
    instance.set_points_used(0).unwrap();

    // "expect_one" traps, the counter being zero: a trap, not the earlier breakpoint.
    let result = instance.call("expect_one", &call_options());
    assert!(
        matches!(result, InstanceCallResult::RuntimeError(_)),
        "[{}] expected a trap, got {}",
        backend.name(),
        describe(&result)
    );
}
