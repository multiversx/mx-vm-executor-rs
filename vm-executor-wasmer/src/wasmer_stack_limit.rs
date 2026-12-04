//! The stack limit middleware: bounds the native stack that a contract can use, in a way that
//! every node reproduces (see `projects/executor/PLAN-stack-tracking.md`).
//!
//! Singlepass has no call depth counter, wasm calls are only limited by the native thread stack,
//! so the reachable depth would depend on the platform and on the thread. This middleware counts
//! instead. Around every `call` and `call_indirect` of a function `F` it adds the **weight of
//! `F`** to a **frame weight** counter (a global): the estimated native frame of `F`, from the
//! frame table of the module (`wasmer_stack_frames`). Calls of imports are not counted: they run
//! host code, and a synchronous contract call made from there runs another instance, with its own
//! counter (see "No host call weight" in the plan). It traps when the counter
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
//! Unconstrained (`StackModelVersion::Unconstrained`), it changes nothing. With the stack model on,
//! the prepass refuses any module it cannot compute a frame table for; should a function still
//! lack a weight here, the middleware refuses to compile it: a module is never compiled with stack
//! limits on and no frame weights.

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
    executor_interface::{StackModel, StackModelVersion},
    wasmer_breakpoints::{BREAKPOINT_VALUE_STACK_LIMIT, Breakpoints},
    wasmer_helpers::{
        MiddlewareWithProtectedGlobals, create_i64_global_index, set_global_value_u64,
    },
    wasmer_module_prepass::StackLimitPlan,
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
    module_stack: StackLimitPlan,
    breakpoints_middleware: Arc<Breakpoints>,
    global_indexes: Mutex<Option<StackGlobalIndexes>>,
}

impl StackLimit {
    pub(crate) fn new(
        module_stack: StackLimitPlan,
        breakpoints_middleware: Arc<Breakpoints>,
    ) -> Self {
        Self {
            module_stack,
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
        let module = match &self.module_stack {
            StackLimitPlan::Unconstrained => return Box::new(FunctionStackLimit::Unconstrained),
            StackLimitPlan::Enforced(module) => module,
        };
        // Enforced, so neither may be missing: refuse to compile rather than compile without
        // the limit.
        let global_indexes = *self.global_indexes.lock().unwrap();
        let function_weight = module
            .frame_table
            .weights
            .get(local_function_index.as_u32() as usize)
            .copied();
        let (Some(global_indexes), Some(function_weight)) = (global_indexes, function_weight)
        else {
            return Box::new(FunctionStackLimit::MissingFrameWeight);
        };
        Box::new(FunctionStackLimit::Enabled {
            function_weight,
            weight_limit: module.weight_limit(),
            model: module.model,
            breakpoints_middleware: self.breakpoints_middleware.clone(),
            global_indexes,
        })
    }

    fn transform_module_info(&self, module_info: &mut ModuleInfo) {
        if matches!(self.module_stack, StackLimitPlan::Unconstrained) {
            return;
        }
        *self.global_indexes.lock().unwrap() = Some(StackGlobalIndexes {
            weight_global_index: create_i64_global_index(module_info, STACK_WEIGHT, 0),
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
    Unconstrained,
    /// Enabled, but the function has no weight in the frame table (should not happen: the
    /// prepass refuses such modules).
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
            FunctionStackLimit::Unconstrained => {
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

        match &operator {
            // a call of an import runs host code, never this instance's wasm: the caller is the
            // innermost wasm frame, which the allowance covers (see the module docs)
            Operator::Call { function_index }
                if (*function_index as usize) < indexes.imported_functions =>
            {
                state.push_operator(operator);
                return Ok(());
            }
            Operator::Call { .. } | Operator::CallIndirect { .. } => {}
            _ => {
                state.push_operator(operator);
                return Ok(());
            }
        }

        let weight = function_weight.min(i64::MAX as u64) as i64;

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

/// Zeroes the counter of an instance compiled with the stack limit: a trap does not unwind it, so
/// every entry into the instance starts from zero.
///
/// `version` is the one the instance was compiled under (for a cached module, the config encoded
/// in the cache, checked at load). Only with the model on did the middleware inject the counter and
/// export it as `stack_weight`, replacing any export of that name. With the model off the name may
/// be a global of the contract itself, so nothing is written: a call changes no global of the
/// module, as before the stack model existed. With the model on, the counter must be there: an
/// instance whose counter cannot be reset is not run.
pub(crate) fn reset_stack_counters(
    instance: &Instance,
    version: StackModelVersion,
) -> Result<(), crate::executor_interface::InstanceRuntimeError> {
    if version == StackModelVersion::Unconstrained {
        return Ok(());
    }
    set_global_value_u64(instance, STACK_WEIGHT, 0)
        .map_err(crate::executor_interface::InstanceRuntimeError::StackCounterReset)
}
