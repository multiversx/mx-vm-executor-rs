//! What the suite functions share: one backend under test, and the fixtures.

use std::sync::Arc;

use multiversx_chain_vm_executor::{
    CompilationOptions, Executor, ExecutorFactory, ExecutorFactoryArgs, ExecutorRuntimeDefault,
    Instance, InstanceCallResult, InstanceConfig, OperatorCostTable,
};

pub(crate) const POINTS_LIMIT: u64 = 1_000_000;

/// One backend under test, and the handful of operations the suite performs on it.
///
/// Every helper carries the backend name into its failure message. A failure that does not
/// say which backend failed sends the reader to the wrong place, and the suite cannot ask the
/// executor — not knowing is the point of the trait.
pub(crate) struct Backend<'a> {
    factory: &'a dyn ExecutorFactory,
}

impl<'a> Backend<'a> {
    pub(crate) fn new(factory: &'a dyn ExecutorFactory) -> Self {
        Backend { factory }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.factory.backend_name()
    }

    /// Built over the default runtime: a contract that imports nothing keeps the fixtures
    /// small and the failures attributable to the executor rather than to the harness.
    pub(crate) fn executor(&self) -> Box<dyn Executor> {
        self.factory
            .new_executor(ExecutorFactoryArgs::new(Arc::new(ExecutorRuntimeDefault)))
            .unwrap_or_else(|err| panic!("[{}] could not build the executor: {err}", self.name()))
    }

    pub(crate) fn instance_with(
        &self,
        wat: &str,
        options: &CompilationOptions,
    ) -> Box<dyn Instance> {
        self.executor()
            .new_instance(&wasm(wat), options)
            .unwrap_or_else(|err| panic!("[{}] instance creation failed: {err}", self.name()))
    }

    pub(crate) fn instance(&self, wat: &str) -> Box<dyn Instance> {
        self.instance_with(wat, &options())
    }

    pub(crate) fn call_ok(&self, instance: &mut Box<dyn Instance>, func: &str) {
        let result = instance.call(func, POINTS_LIMIT);
        if !matches!(result, InstanceCallResult::Ok) {
            panic!(
                "[{}] expected {func} to succeed, got {}",
                self.name(),
                describe(&result)
            );
        }
    }

    pub(crate) fn reset(&self, instance: &mut Box<dyn Instance>) {
        instance
            .reset()
            .unwrap_or_else(|err| panic!("[{}] reset failed: {err}", self.name()));
    }
}

fn instance_config() -> InstanceConfig {
    InstanceConfig {
        max_memory_grow: 10,
        max_memory_grow_delta: 10,
        ..Default::default()
    }
}

pub(crate) fn options() -> CompilationOptions {
    CompilationOptions {
        instance_config: Arc::new(instance_config()),
        ..Default::default()
    }
}

/// Priced options. The default gas schedule is all zeros, which would make every gas
/// assertion vacuously true.
pub(crate) fn metered_options() -> CompilationOptions {
    CompilationOptions {
        instance_config: Arc::new(InstanceConfig {
            operator_cost_table: OperatorCostTable {
                opcode_globalset: 10,
                opcode_globalget: 10,
                opcode_i32add: 10,
                opcode_i32const: 10,
                ..Default::default()
            },
            ..instance_config()
        }),
        ..Default::default()
    }
}

pub(crate) fn wasm(wat: &str) -> Vec<u8> {
    wat::parse_bytes(wat.as_bytes())
        .expect("invalid test fixture")
        .into_owned()
}

pub(crate) fn describe(result: &InstanceCallResult) -> String {
    match result {
        InstanceCallResult::Ok => "Ok".to_string(),
        InstanceCallResult::FunctionNotFound => "FunctionNotFound".to_string(),
        InstanceCallResult::RuntimeError(err) => format!("RuntimeError({err})"),
        InstanceCallResult::VMHooksEarlyExit(exit) => format!("VMHooksEarlyExit({})", exit.code),
        InstanceCallResult::Breakpoint(bp) => format!("Breakpoint({bp:?})"),
        InstanceCallResult::Interrupted => "Interrupted".to_string(),
    }
}

/// A contract that imports nothing, so it runs under the default runtime: one counter in an
/// unexported mutable global, one memory with a data segment, and endpoints that let the
/// contract check its own state. The `expect_*` endpoints trap unless the state is what it
/// should be, which is how the suite asserts on state no host can reach from outside.
pub(crate) const CONTRACT: &str = r#"
(module
    (memory (export "memory") 1)
    (data (i32.const 0) "init")

    (global $counter (mut i32) (i32.const 0))

    (func (export "doNothing"))

    (func (export "bump")
        (global.set $counter (i32.add (global.get $counter) (i32.const 1))))

    (func (export "expect_one")
        (if (i32.ne (global.get $counter) (i32.const 1)) (then unreachable)))

    (func (export "scribble")
        (i32.store8 (i32.const 0) (i32.const 88))
        (i32.store8 (i32.const 64) (i32.const 99)))

    (func (export "expect_pristine")
        ;; 105 is 'i', the first byte of the data segment
        (if (i32.ne (i32.load8_u (i32.const 0)) (i32.const 105)) (then unreachable))
        (if (i32.ne (i32.load8_u (i32.const 64)) (i32.const 0)) (then unreachable)))

    (func (export "spin") (local $i i32)
        (block $done (loop $again
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if $done (i32.eq (local.get $i) (i32.const 1000000)))
            (br $again))))

    (func (export "takesAnArgument") (param i32))
)
"#;
