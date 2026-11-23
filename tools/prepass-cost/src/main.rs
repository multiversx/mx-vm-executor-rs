//! What the prepass of the executor costs next to compiling a module (see the plan,
//! `projects/executor/PLAN-stack-tracking.md`): the checks alone, the checks with the frame
//! weights of the stack model, and the whole compilation, over the largest codes of a directory.
//!
//! `cargo run --release -p prepass-cost -- <dir with .wasm files> [number of codes, default 300]`
//!
//! The codes are the largest of the directory (the pool of codes on chain, for example). Only a
//! cache miss pays the prepass: a module loaded from the cache is not checked again.
//!
//! A code given as WebAssembly text is assembled first, outside the measurement, and both the
//! prepass and the compilation get the binary: the conversion is not part of what is measured.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, StackModelVersion,
    VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::{WasmerExecutor, run_prepass};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn timed<T>(total: &mut Duration, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = f();
    *total += start.elapsed();
    result
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args
        .next()
        .expect("usage: prepass-cost <dir with .wasm files> [count]");
    let count: usize = args.next().map_or(300, |v| v.parse().expect("count"));

    let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .expect("the directory")
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "wasm"))
        .map(|e| (e.metadata().unwrap().len(), e.path()))
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    files.truncate(count);

    let stack_model_off = InstanceConfig::default();
    let stack_model_on = InstanceConfig {
        stack_model_version: StackModelVersion::V1_0,
        unmetered_locals: 100,
        ..InstanceConfig::default()
    };
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(stack_model_on.clone())
        .unwrap();
    let options = CompilationOptionsLegacy {
        gas_limit: u64::MAX / 2,
        opcode_trace: false,
    };

    let (mut checks, mut with_weights, mut compile) =
        (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    let (mut bytes, mut compiled) = (0u64, 0usize);
    for (size, path) in &files {
        let code = std::fs::read(path).unwrap();
        // binary codes are returned as they are
        let Ok(wasm) = wat::parse_bytes(&code) else {
            continue;
        };
        let passed = timed(&mut checks, || run_prepass(&wasm, &stack_model_off)).is_ok();
        timed(&mut with_weights, || {
            run_prepass(&wasm, &stack_model_on).ok()
        });
        if !passed {
            continue;
        }
        bytes += size;
        if timed(&mut compile, || executor.new_instance(&wasm, &options)).is_ok() {
            compiled += 1;
        }
    }

    println!(
        "{} codes, {:.1} MB, the largest first ({compiled} compiled):",
        files.len(),
        bytes as f64 / 1e6
    );
    println!("  prepass, stack model off:  {:8.1} ms", ms(checks));
    println!(
        "  prepass, stack model on:   {:8.1} ms  (+{:.1} ms for the frame weights)",
        ms(with_weights),
        ms(with_weights) - ms(checks)
    );
    println!(
        "  full compile, model on:    {:8.1} ms  (the prepass with weights is {:.1}% of it)",
        ms(compile),
        100.0 * ms(with_weights) / ms(compile)
    );
}
