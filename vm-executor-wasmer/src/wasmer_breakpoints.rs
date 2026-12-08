use std::mem;
use std::sync::Mutex;

use loupe::{MemoryUsage, MemoryUsageTracker};
use wasmer::wasmparser::{Operator, Type as WpType, TypeOrFuncType as WpTypeOrFuncType};
use wasmer::{
    FunctionMiddleware, Instance, LocalFunctionIndex, MiddlewareError, MiddlewareReaderState,
    ModuleMiddleware,
};
use wasmer_types::{GlobalIndex, ModuleInfo};

use crate::wasmer_helpers::{
    MiddlewareWithProtectedGlobals, create_i64_global_index, get_global_value_u64,
    is_control_flow_operator, set_global_value_u64,
};

const BREAKPOINT_VALUE: &str = "breakpoint_value";

pub(crate) const BREAKPOINT_VALUE_NO_BREAKPOINT: u64 = 0;
pub(crate) const BREAKPOINT_VALUE_OUT_OF_GAS: u64 = 4;
pub(crate) const BREAKPOINT_VALUE_MEMORY_LIMIT: u64 = 5;
pub(crate) const BREAKPOINT_VALUE_STACK_LIMIT: u64 = 6;

/// The value a host-requested stop writes.
///
/// Deliberately outside `BreakpointValueLegacy`, whose seven values (0 to 6) are all spoken
/// for. Nothing but `InstanceStopHandle::request_stop` writes it, and the only reader turns it
/// straight into `InstanceCallResult::Interrupted`. The legacy interface never sees it.
pub(crate) const BREAKPOINT_VALUE_HOST_REQUESTED_STOP: u64 = 7;

#[derive(Clone, Debug, MemoryUsage)]
struct BreakpointsGlobalIndex {
    breakpoint_value_global_index: GlobalIndex,
}

#[derive(Debug)]
pub(crate) struct Breakpoints {
    global_index: Mutex<Option<BreakpointsGlobalIndex>>,
}

impl Breakpoints {
    pub(crate) fn new() -> Self {
        Self {
            global_index: Mutex::new(None),
        }
    }

    pub(crate) fn inject_breakpoint_condition(
        &self,
        state: &mut MiddlewareReaderState,
        breakpoint_value: u64,
    ) {
        state.extend(&[
            Operator::If {
                ty: WpTypeOrFuncType::Type(WpType::EmptyBlockType),
            },
            Operator::I64Const {
                value: breakpoint_value as i64,
            },
            Operator::GlobalSet {
                global_index: self.get_breakpoint_value_global_index().as_u32(),
            },
            Operator::End,
        ]);
    }

    fn get_breakpoint_value_global_index(&self) -> GlobalIndex {
        self.global_index
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .breakpoint_value_global_index
    }
}

unsafe impl Send for Breakpoints {}
unsafe impl Sync for Breakpoints {}

impl MemoryUsage for Breakpoints {
    fn size_of_val(&self, tracker: &mut dyn MemoryUsageTracker) -> usize {
        mem::size_of_val(self) + self.global_index.size_of_val(tracker)
            - mem::size_of_val(&self.global_index)
    }
}

impl ModuleMiddleware for Breakpoints {
    fn generate_function_middleware(
        &self,
        _local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware> {
        Box::new(FunctionBreakpoints {
            global_index: self.global_index.lock().unwrap().clone().unwrap(),
        })
    }

    fn transform_module_info(&self, module_info: &mut ModuleInfo) {
        let mut global_index = self.global_index.lock().unwrap();

        *global_index = Some(BreakpointsGlobalIndex {
            breakpoint_value_global_index: create_i64_global_index(
                module_info,
                BREAKPOINT_VALUE,
                BREAKPOINT_VALUE_NO_BREAKPOINT as i64,
            ),
        });
    }
}

impl MiddlewareWithProtectedGlobals for Breakpoints {
    fn protected_globals(&self) -> Vec<u32> {
        vec![self.get_breakpoint_value_global_index().as_u32()]
    }
}

#[derive(Debug)]
struct FunctionBreakpoints {
    global_index: BreakpointsGlobalIndex,
}

impl FunctionBreakpoints {
    fn inject_breakpoint_condition_check(&self, state: &mut MiddlewareReaderState) {
        state.extend(&[
            Operator::GlobalGet {
                global_index: self.global_index.breakpoint_value_global_index.as_u32(),
            },
            Operator::I64Const {
                value: BREAKPOINT_VALUE_NO_BREAKPOINT as i64,
            },
            Operator::I64Ne,
            Operator::If {
                ty: WpTypeOrFuncType::Type(WpType::EmptyBlockType),
            },
            Operator::Unreachable,
            Operator::End,
        ]);
    }
}

impl FunctionMiddleware for FunctionBreakpoints {
    fn feed<'b>(
        &mut self,
        operator: Operator<'b>,
        state: &mut MiddlewareReaderState<'b>,
    ) -> Result<(), MiddlewareError> {
        let must_add_breakpoint = is_control_flow_operator(&operator);

        state.push_operator(operator);

        if must_add_breakpoint {
            self.inject_breakpoint_condition_check(state)
        }

        Ok(())
    }
}

pub(crate) fn set_breakpoint_value(
    instance: &Instance,
    value: u64,
) -> Result<(), crate::executor_interface::GlobalAccessError> {
    set_global_value_u64(instance, BREAKPOINT_VALUE, value)
}

pub(crate) fn get_breakpoint_value(
    instance: &Instance,
) -> Result<u64, crate::executor_interface::GlobalAccessError> {
    get_global_value_u64(instance, BREAKPOINT_VALUE)
}
