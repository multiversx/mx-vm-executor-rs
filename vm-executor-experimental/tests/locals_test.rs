use multiversx_chain_vm_executor::{
    CallOptions, ExecutorRuntimeDefault, Instance, InstanceCallResult, InstanceConfig,
    InstanceCreationError, MAX_FUNCTION_LOCALS,
};
use multiversx_chain_vm_executor_wasmer_experimental::ExperimentalInstance;
use std::sync::Arc;
use wasmer::wat2wasm;

fn wat_with_locals(num_locals: usize) -> String {
    format!(
        r#"(module
    (func (export "init")
        (local {}))
    (memory (export "memory") 17))"#,
        "i32 ".repeat(num_locals)
    )
}

fn try_instance(num_locals: usize) -> Result<Box<dyn Instance>, InstanceCreationError> {
    let wat = wat_with_locals(num_locals);
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    ExperimentalInstance::try_new_instance(
        Arc::new(ExecutorRuntimeDefault),
        &wasm_bytes,
        Arc::default(),
    )
    .map(|instance| Box::new(instance) as Box<dyn Instance>)
}

#[test]
fn deploy_maximum_locals_ok() {
    assert!(try_instance(MAX_FUNCTION_LOCALS as usize).is_ok());
}

#[test]
fn deploy_more_than_maximum_locals_fails() {
    // The metering middleware refuses it while compiling.
    assert!(matches!(
        try_instance(MAX_FUNCTION_LOCALS as usize + 1),
        Err(InstanceCreationError::CompilationFailed)
    ));
}

const LOCAL_ALLOCATE_COST: u32 = 5;
const POINTS_LIMIT: u64 = 1_000_000;

/// All opcodes are free except local allocation, so `points_used` after calling `init`
/// is exactly the cost of the metered locals.
fn points_used_with_locals(num_locals: usize, unmetered_locals: u32) -> u64 {
    points_used(&wat_with_locals(num_locals), unmetered_locals)
}

fn points_used(wat: &str, unmetered_locals: u32) -> u64 {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    let config = Arc::new(InstanceConfig {
        unmetered_locals,
        local_allocate_cost: LOCAL_ALLOCATE_COST,
        ..Default::default()
    });

    let mut instance = ExperimentalInstance::try_new_instance(
        Arc::new(ExecutorRuntimeDefault),
        &wasm_bytes,
        config,
    )
    .unwrap();
    assert!(matches!(
        instance.call("init", &CallOptions::new(POINTS_LIMIT)),
        InstanceCallResult::Ok
    ));
    instance.get_points_used().unwrap()
}

#[test]
fn locals_below_or_at_unmetered_are_free() {
    assert_eq!(points_used_with_locals(0, 10), 0);
    assert_eq!(points_used_with_locals(9, 10), 0);
    assert_eq!(points_used_with_locals(10, 10), 0);
}

#[test]
fn locals_above_unmetered_are_charged() {
    assert_eq!(points_used_with_locals(11, 10), LOCAL_ALLOCATE_COST as u64);
    assert_eq!(
        points_used_with_locals(25, 10),
        15 * LOCAL_ALLOCATE_COST as u64
    );
    assert_eq!(
        points_used_with_locals(MAX_FUNCTION_LOCALS as usize, 0),
        MAX_FUNCTION_LOCALS as u64 * LOCAL_ALLOCATE_COST as u64
    );
}

/// A threshold above any possible local count must not underflow.
#[test]
fn huge_unmetered_locals_exempts_everything() {
    assert_eq!(
        points_used_with_locals(MAX_FUNCTION_LOCALS as usize, u32::MAX),
        0
    );
}

/// The binary format declares locals in groups, one per run of the same type. Wasmer 7 hands
/// the middleware all of a function's locals at once, so the groups are metered as one count:
/// the same as the Wasmer 2 backend with `InstanceConfig::meter_locals_per_function` set.
#[test]
fn locals_are_metered_per_function_not_per_group() {
    let wat = format!(
        r#"(module
    (func (export "init")
        (local {}) (local {}) (local {}))
    (memory (export "memory") 17))"#,
        "i32 ".repeat(60),
        "i64 ".repeat(60),
        "i32 ".repeat(60),
    );

    // 180 locals, 100 unmetered: 80 charged. Per group, each of the three groups of 60 would
    // fit under the allowance, and nothing would be charged.
    assert_eq!(points_used(&wat, 100), 80 * LOCAL_ALLOCATE_COST as u64);
}
