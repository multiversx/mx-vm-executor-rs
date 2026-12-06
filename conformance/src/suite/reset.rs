//! Reset.
//!
//! The host reuses a warm instance across executions, so what reset clears is not a detail of
//! either backend: an execution that could see the previous one's leftovers would be a
//! consensus problem. The assertions are made by the contract, through globals that are not
//! exported and memory no host can reach from outside — which is both the state a reset is
//! most likely to miss and the state the backends restore by quite different means.

use multiversx_chain_vm_executor::ExecutorFactory;
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, CONTRACT, metered_options};

#[conformance_test]
pub fn reset_clears_an_unexported_mutable_global(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance(CONTRACT);

    backend.call_ok(&mut instance, "bump");
    backend.call_ok(&mut instance, "bump");

    backend.reset(&mut instance);

    backend.call_ok(&mut instance, "bump");
    backend.call_ok(&mut instance, "expect_one");
}

#[conformance_test]
pub fn reset_restores_the_memory_image(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance(CONTRACT);

    backend.call_ok(&mut instance, "expect_pristine");
    backend.call_ok(&mut instance, "scribble");

    backend.reset(&mut instance);

    // Both halves matter, and the fixture checks both: the data segment is re-applied, and
    // the bytes it does not cover are zero again. Zeroing alone fails the first check,
    // re-applying alone the second.
    backend.call_ok(&mut instance, "expect_pristine");
}

#[conformance_test]
pub fn reset_clears_the_gas_counter(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance_with(CONTRACT, &metered_options());

    backend.call_ok(&mut instance, "bump");
    assert!(instance.get_points_used().unwrap() > 0);

    backend.reset(&mut instance);

    assert_eq!(
        instance.get_points_used().unwrap(),
        0,
        "[{}] the metering global survived the reset",
        backend.name()
    );
}

#[conformance_test]
pub fn a_reset_instance_is_the_same_instance(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let mut instance = backend.instance(CONTRACT);
    let exported = instance.get_exported_function_names();

    backend.reset(&mut instance);

    assert_eq!(
        instance.get_exported_function_names(),
        exported,
        "[{}]",
        backend.name()
    );
    assert!(instance.has_function("doNothing"), "[{}]", backend.name());
    backend.call_ok(&mut instance, "doNothing");
}
