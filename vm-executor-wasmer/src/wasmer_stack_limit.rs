//! The stack limit middleware: bounds the native stack that a contract can use, in a way that
//! every node reproduces (see `projects/executor/PLAN-stack-tracking.md`).
//!
//! Singlepass has no call depth counter, wasm calls are only limited by the native thread stack,
//! so the reachable depth would depend on the platform and on the thread. This middleware counts
//! instead. Around every `call` and `call_indirect` of a function `F` it adds the **weight of
//! `F`** to a **frame weight** counter (a global): the estimated native frame of `F`, from the
//! frame table of the module (`wasmer_stack_frames`), plus a fixed host call weight when the
//! callee is an import (a synchronous contract call runs on top of it). It traps when the counter
//! is over the budget of the stack model (breakpoint 6), and subtracts the weight again when the
//! call returns.
//!
//! There is no separate depth limit: every counted frame weighs at least the base weight of the
//! model, so the budget already bounds the depth (budget / base weight).
//!
//! The running function itself, the innermost one, is not in the counter, so the limit is the
//! budget minus the heaviest frame of the module (the allowance): the counted frames plus any one
//! frame stay inside the budget. Only the caller is counted: the callee is counted when it calls
//! on, so indirect calls need no special case. A trap aborts the whole call, so nothing is
//! unwound; the counter is zeroed at every entry into the instance.
//!
//! The middleware runs after metering, so the injected operators cost no gas, and before the
//! breakpoints middleware, which turns the breakpoint value into an `unreachable`.
//!
//! Disabled (`StackModelVersion::Disabled`), it changes nothing. Enabled without a frame table
//! (the module check could not compute one) it refuses to compile the module: a module is never
//! compiled with stack limits on and no frame weights.

use std::{
    mem,
    sync::{Arc, Mutex},
};

use loupe::{MemoryUsage, MemoryUsageTracker};
use wasmer::{
    FunctionMiddleware, Instance, LocalFunctionIndex, MiddlewareError, MiddlewareReaderState,
    ModuleMiddleware, wasmparser::Operator,
};
use wasmer_types::{GlobalIndex, ModuleInfo};

use crate::{
    wasmer_breakpoints::{BREAKPOINT_VALUE_STACK_LIMIT, Breakpoints},
    wasmer_helpers::{MiddlewareWithProtectedGlobals, create_global_index, set_global_value_u64},
    wasmer_stack_frames::FrameTable,
    wasmer_stack_weight::StackModel,
};

const STACK_WEIGHT: &str = "stack_weight";

#[derive(Clone, Copy, Debug, MemoryUsage)]
struct StackGlobalIndexes {
    weight_global_index: GlobalIndex,
    /// Functions imported by the module: calls to them are host calls.
    imported_functions: usize,
}

#[derive(Debug)]
pub(crate) struct StackLimit {
    /// `None` when the stack model is disabled.
    model: Option<StackModel>,
    /// The weight of every defined function. `None` when it could not be computed.
    frame_table: Option<FrameTable>,
    breakpoints_middleware: Arc<Breakpoints>,
    global_indexes: Mutex<Option<StackGlobalIndexes>>,
}

impl StackLimit {
    pub(crate) fn new(
        model: Option<StackModel>,
        frame_table: Option<FrameTable>,
        breakpoints_middleware: Arc<Breakpoints>,
    ) -> Self {
        Self {
            model,
            frame_table,
            breakpoints_middleware,
            global_indexes: Mutex::new(None),
        }
    }
}

unsafe impl Send for StackLimit {}
unsafe impl Sync for StackLimit {}

impl MemoryUsage for StackLimit {
    fn size_of_val(&self, tracker: &mut dyn MemoryUsageTracker) -> usize {
        mem::size_of_val(self) + self.global_indexes.size_of_val(tracker)
            - mem::size_of_val(&self.global_indexes)
    }
}

impl ModuleMiddleware for StackLimit {
    fn generate_function_middleware(
        &self,
        local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware> {
        let (Some(model), Some(global_indexes)) =
            (self.model, *self.global_indexes.lock().unwrap())
        else {
            return Box::new(FunctionStackLimit::Disabled);
        };

        let weight: Option<(u64, u64)> = self.frame_table.as_ref().and_then(|table| {
            let function_weight = table
                .weights
                .get(local_function_index.as_u32() as usize)
                .copied()?;
            Some((
                function_weight,
                model.max_weight.saturating_sub(table.allowance()),
            ))
        });
        match weight {
            Some((function_weight, weight_limit)) => Box::new(FunctionStackLimit::Enabled {
                function_weight,
                weight_limit,
                model,
                breakpoints_middleware: self.breakpoints_middleware.clone(),
                global_indexes,
            }),
            None => Box::new(FunctionStackLimit::MissingFrameWeight),
        }
    }

    fn transform_module_info(&self, module_info: &mut ModuleInfo) {
        if self.model.is_none() {
            return;
        }
        *self.global_indexes.lock().unwrap() = Some(StackGlobalIndexes {
            weight_global_index: create_global_index(module_info, STACK_WEIGHT, 0),
            imported_functions: module_info.num_imported_functions,
        });
    }
}

impl MiddlewareWithProtectedGlobals for StackLimit {
    fn protected_globals(&self) -> Vec<u32> {
        match *self.global_indexes.lock().unwrap() {
            Some(indexes) => vec![indexes.weight_global_index.as_u32()],
            None => vec![],
        }
    }
}

#[derive(Debug)]
enum FunctionStackLimit {
    Disabled,
    /// Enabled, but the function has no weight in the frame table.
    MissingFrameWeight,
    Enabled {
        function_weight: u64,
        /// The frame weight over which the call traps: the budget minus the allowance. Only
        /// checked when the budget is not 0.
        weight_limit: u64,
        model: StackModel,
        breakpoints_middleware: Arc<Breakpoints>,
        global_indexes: StackGlobalIndexes,
    },
}

/// `global = global + delta` (or minus), on an `i64` global.
fn add_to_global(state: &mut MiddlewareReaderState, global: GlobalIndex, delta: i64, sub: bool) {
    state.extend(&[
        Operator::GlobalGet {
            global_index: global.as_u32(),
        },
        Operator::I64Const { value: delta },
        if sub {
            Operator::I64Sub
        } else {
            Operator::I64Add
        },
        Operator::GlobalSet {
            global_index: global.as_u32(),
        },
    ]);
}

impl FunctionMiddleware for FunctionStackLimit {
    fn feed<'b>(
        &mut self,
        operator: Operator<'b>,
        state: &mut MiddlewareReaderState<'b>,
    ) -> Result<(), MiddlewareError> {
        let (function_weight, weight_limit, model, breakpoints_middleware, indexes) = match self {
            FunctionStackLimit::Disabled => {
                state.push_operator(operator);
                return Ok(());
            }
            FunctionStackLimit::MissingFrameWeight => {
                return Err(MiddlewareError::new(
                    "stack_limit_middleware",
                    "no frame weight for the function: stack limits cannot be applied",
                ));
            }
            FunctionStackLimit::Enabled {
                function_weight,
                weight_limit,
                model,
                breakpoints_middleware,
                global_indexes,
            } => (
                *function_weight,
                *weight_limit,
                model,
                breakpoints_middleware,
                global_indexes,
            ),
        };

        let callee_is_import = match &operator {
            Operator::Call { function_index } => {
                (*function_index as usize) < indexes.imported_functions
            }
            Operator::CallIndirect { .. } => false,
            _ => {
                state.push_operator(operator);
                return Ok(());
            }
        };

        let weight = function_weight
            .saturating_add(if callee_is_import {
                model.host_call_weight
            } else {
                0
            })
            .min(i64::MAX as u64) as i64;

        add_to_global(state, indexes.weight_global_index, weight, false);
        if model.max_weight != 0 {
            state.extend(&[
                Operator::GlobalGet {
                    global_index: indexes.weight_global_index.as_u32(),
                },
                Operator::I64Const {
                    value: weight_limit.min(i64::MAX as u64) as i64,
                },
                Operator::I64GtU,
            ]);
            breakpoints_middleware.inject_breakpoint_condition(state, BREAKPOINT_VALUE_STACK_LIMIT);
        }

        state.push_operator(operator);

        add_to_global(state, indexes.weight_global_index, weight, true);
        Ok(())
    }
}

/// Zeroes the counter of the instance, if it has one: a trap does not unwind it, so every entry
/// into the instance starts from zero.
pub(crate) fn reset_stack_counters(instance: &Instance) {
    let _ = set_global_value_u64(instance, STACK_WEIGHT, 0);
}
