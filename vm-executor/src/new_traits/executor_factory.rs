use std::sync::Arc;

use crate::{Executor, ExecutorInitError, ExecutorRuntime};

/// Everything an executor is constructed with.
///
/// One struct rather than a parameter list, so that an executor is configured directly and at
/// once: there is nothing to set afterwards, and therefore no window in which an executor
/// exists but is not yet usable.
///
/// Under the new traits, everything that used to be executor configuration — the opcode
/// version, the gas costs, the memory limits — is execution logic, and travels per instance in
/// the [`crate::InstanceConfig`]. What is left here is constant for an executor's whole life
/// and has no bearing on what a contract computes or costs: the host behind it, and debugging
/// aids.
pub struct ExecutorFactoryArgs {
    /// The host behind the executor: supplied once, never replaced.
    ///
    /// Shared rather than owned because every instance the executor makes reaches the host
    /// through it, and because the host usually has exactly one.
    pub runtime: Arc<dyn ExecutorRuntime>,

    /// Compiles every instance with the opcode tracer middleware, which logs executed
    /// operators. Debugging aid only; should be off in production.
    ///
    /// On the executor rather than in the [`crate::InstanceConfig`], because it changes
    /// nothing a contract computes or is charged.
    pub opcode_trace: bool,
}

impl ExecutorFactoryArgs {
    /// The common case: a runtime, and no debugging aids.
    pub fn new(runtime: Arc<dyn ExecutorRuntime>) -> Self {
        ExecutorFactoryArgs {
            runtime,
            opcode_trace: false,
        }
    }
}

/// Produces executors, without the caller naming a backend.
///
/// Every backend provides one. Code that is deliberately indifferent to the backend goes
/// through here — most importantly the conformance suite, which is written against this trait
/// and run once per backend.
///
/// Returns `Box<dyn Executor>` rather than an associated type, because the whole point is for
/// the caller not to know which type came back.
pub trait ExecutorFactory {
    /// Builds an executor.
    fn new_executor(
        &self,
        args: ExecutorFactoryArgs,
    ) -> Result<Box<dyn Executor>, ExecutorInitError>;

    /// Which backend this factory produces, for test output and error messages.
    fn backend_name(&self) -> &'static str;
}
