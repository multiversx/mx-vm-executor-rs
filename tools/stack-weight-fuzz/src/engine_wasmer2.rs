//! The production engine: the MultiversX wasmer fork (2.2.1), Singlepass, through the executor
//! crate (so the module check and the middlewares are the production ones, metering off).
//!
//! The host hook is `CallbackHooks` (generated from the `VMHooksLegacy` trait): every hook is the
//! default one, except `getGasLeft`, which runs a closure (the probe, or a nested contract).

use crate::engine::Engine;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, StackModelVersion,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use std::cell::Cell;
use std::rc::Rc;

const NESTED_CONTRACT: &str = r#"(module
  (import "env" "getGasLeft" (func $call (result i64)))
  (func $run (drop (call $call)))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "run" (func $run)))"#;

use crate::callback_hooks::{CallbackHooks, set_gas_left_hook};

/// Stack of the measuring thread: far more than the 100 levels of the largest frames need.
const THREAD_STACK: usize = 64 * 1024 * 1024;

/// `stack_model`: compile with the stack limits of the executor on (model V1_0, no depth limit),
/// to check that the injected counters do not change what the frame weights say.
#[derive(Default)]
pub struct Wasmer2 {
    pub stack_model: bool,
}

impl Engine for Wasmer2 {
    fn name(&self) -> String {
        format!(
            "wasmer 2.2.1 fork, singlepass{}",
            if self.stack_model {
                ", stack model on"
            } else {
                ""
            }
        )
    }

    fn stack_used_at_probe(&self, wasm: &[u8]) -> Result<usize, String> {
        let wasm = wasm.to_vec();
        let stack_model = self.stack_model;
        on_big_stack(move || {
            let top = stack_address();
            let used = Rc::new(Cell::new(0usize));
            let seen = used.clone();
            set_gas_left_hook(move || {
                seen.set(top - stack_address());
                0
            });
            let executor = new_executor(stack_model)?;
            let instance = executor
                .new_instance(&wasm, &options())
                .map_err(|e| e.to_string())?;
            instance.call("run").map_err(|e| e.to_string())?;
            match used.get() {
                0 => Err("the probe was never called".to_string()),
                a => Ok(a),
            }
        })
    }

    fn stack_used_at_nested_probe(&self, levels: usize) -> Result<usize, String> {
        let stack_model = self.stack_model;
        on_big_stack(move || {
            let nesting = Rc::new(Nesting {
                top: stack_address(),
                used: Cell::new(0),
                remaining: Cell::new(levels - 1),
                failed: Cell::new(false),
                stack_model,
                wasm: wat::parse_str(NESTED_CONTRACT).map_err(|e| e.to_string())?,
            });
            install_nested_hook(&nesting);
            let instance = new_executor(stack_model)?
                .new_instance(&nesting.wasm, &options())
                .map_err(|e| e.to_string())?;
            instance.call("run").map_err(|e| e.to_string())?;
            if nesting.failed.get() {
                return Err("a nested level failed".to_string());
            }
            match nesting.used.get() {
                0 => Err("the probe was never called".to_string()),
                a => Ok(a),
            }
        })
    }

    fn compile_stack_peak(&self, wasm: &[u8]) -> Result<usize, String> {
        let wasm = wasm.to_vec();
        let stack_model = self.stack_model;
        on_big_stack(move || {
            let executor = new_executor(stack_model)?;
            let (result, peak) =
                painted_peak(|| executor.new_instance(&wasm, &options()).map(|_| ()));
            result.map_err(|e| e.to_string())?;
            Ok(peak)
        })
    }
}

/// State of a chain of nested contracts, shared by the hooks of all the levels.
struct Nesting {
    top: usize,
    used: Cell<usize>,
    remaining: Cell<usize>,
    failed: Cell<bool>,
    stack_model: bool,
    wasm: Vec<u8>,
}

/// The hook is taken out while it runs, so each level installs it again for the next.
fn install_nested_hook(nesting: &Rc<Nesting>) {
    let nesting = nesting.clone();
    set_gas_left_hook(move || {
        if nesting.remaining.get() == 0 {
            nesting.used.set(nesting.top - stack_address());
            return 0;
        }
        nesting.remaining.set(nesting.remaining.get() - 1);
        install_nested_hook(&nesting);
        let ran = new_executor(nesting.stack_model)
            .and_then(|e| {
                e.new_instance(&nesting.wasm, &options())
                    .map_err(|e| e.to_string())
            })
            .and_then(|i| i.call("run").map_err(|e| e.to_string()));
        if ran.is_err() {
            nesting.failed.set(true);
        }
        0
    });
}

fn new_executor(stack_model: bool) -> Result<WasmerExecutor, String> {
    let mut executor = WasmerExecutor::new(Box::new(CallbackHooks::default()));
    executor
        .set_instance_config(InstanceConfig {
            stack_model_version: if stack_model {
                StackModelVersion::V1_0
            } else {
                StackModelVersion::Unconstrained
            },
            unmetered_locals: 100,
            max_memory_grow: 100,
            max_memory_grow_delta: 100,
            ..InstanceConfig::default()
        })
        .map_err(|e| e.to_string())?;
    Ok(executor)
}

fn options() -> CompilationOptionsLegacy {
    CompilationOptionsLegacy {
        gas_limit: u64::MAX / 2,
        opcode_trace: false,
    }
}

/// Runs `f` on a fresh thread with a roomy stack (each run has its own, so the top is known).
fn on_big_stack<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    std::thread::Builder::new()
        .stack_size(THREAD_STACK)
        .spawn(f)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the thread crashed".to_string())?
}

/// An address of the current stack frame.
#[inline(never)]
fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

/// Bytes of stack that painting covers below the caller: far more than a compilation needs.
const PAINTED: usize = 8 * 1024 * 1024;
/// Left unpainted below the caller, for the frames of this function itself.
const SLACK: usize = 4096;
const PAINT: u8 = 0xA5;

/// Runs `f` and returns how deep below this function it reached on the stack: the stack under it
/// is painted first, and the deepest byte that no longer has the paint is the peak. (A peak of
/// at most the slack means that `f` stayed in it.)
#[inline(never)]
fn painted_peak<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let sp = stack_address();
    let (start, end) = (sp - PAINTED, sp - SLACK);
    // SAFETY: the thread stack is `THREAD_STACK` bytes, far more than `PAINTED`, and the range is
    // below the frames in use.
    unsafe { std::ptr::write_bytes(start as *mut u8, PAINT, end - start) };
    let result = f();
    let mut at = start;
    // SAFETY: same range, still mapped.
    while at < end && unsafe { *(at as *const u8) } == PAINT {
        at += 1;
    }
    (result, sp - at)
}
