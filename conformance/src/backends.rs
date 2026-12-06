//! The backends that run the conformance suite, and everything the generator needs to know
//! about each of them.

/// One backend under test.
pub(crate) struct BackendConfig {
    /// The backend crate's directory, relative to this crate's. The generated tests go to
    /// `tests/conformance.rs` inside it.
    pub dir: &'static str,

    /// The backend's `ExecutorFactory` type, by full path. Must be a unit struct: the
    /// generated code constructs it by name.
    pub factory: &'static str,

    /// Suite tests this backend skips, as `("module::test", "reason")`. Each entry is a known
    /// divergence, and the reason should say where it is tracked.
    pub ignored: &'static [(&'static str, &'static str)],
}

pub(crate) const BACKENDS: &[BackendConfig] = &[
    BackendConfig {
        dir: "../vm-executor-wasmer",
        factory: "multiversx_chain_vm_executor_wasmer::new_traits::WasmerProdExecutorFactory",
        ignored: &[],
    },
    BackendConfig {
        dir: "../vm-executor-experimental",
        factory: "multiversx_chain_vm_executor_wasmer_experimental::ExperimentalExecutorFactory",
        ignored: &[],
    },
];
