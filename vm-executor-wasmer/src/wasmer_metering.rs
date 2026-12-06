use crate::executor_interface::InstanceConfig;
use crate::executor_interface::OperatorCost;
use crate::get_operator_cost;
use crate::wasmer_breakpoints::{BREAKPOINT_VALUE_OUT_OF_GAS, Breakpoints};
use crate::wasmer_helpers::{
    MiddlewareWithProtectedGlobals, create_i64_global_index, get_global_value_u64,
    is_control_flow_operator, set_global_value_u64,
};
use loupe::{MemoryUsage, MemoryUsageTracker};
use std::mem;
use std::sync::{Arc, Mutex};
use wasmer::wasmparser::Operator;
use wasmer::{
    FunctionMiddleware, Instance, LocalFunctionIndex, MiddlewareError, MiddlewareReaderState,
    ModuleMiddleware,
};
use wasmer_types::{GlobalIndex, ModuleInfo};

const METERING_POINTS_LIMIT: &str = "metering_points_limit";
const METERING_POINTS_USED: &str = "metering_points_used";
const MAX_LOCAL_COUNT: u32 = 4000;

#[derive(Clone, Debug, MemoryUsage)]
struct MeteringGlobalIndexes {
    points_limit_global_index: GlobalIndex,
    points_used_global_index: GlobalIndex,
}

#[derive(Debug)]
pub(crate) struct Metering {
    points_limit: u64,
    unmetered_locals: usize,
    instance_config: Arc<InstanceConfig>,
    breakpoints_middleware: Arc<Breakpoints>,
    global_indexes: Mutex<Option<MeteringGlobalIndexes>>,
}

impl Metering {
    pub(crate) fn new(
        points_limit: u64,
        unmetered_locals: usize,
        instance_config: Arc<InstanceConfig>,
        breakpoints_middleware: Arc<Breakpoints>,
    ) -> Self {
        Self {
            points_limit,
            unmetered_locals,
            instance_config,
            breakpoints_middleware,
            global_indexes: Mutex::new(None),
        }
    }

    fn get_points_limit_global_index(&self) -> GlobalIndex {
        self.global_indexes
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .points_limit_global_index
    }

    fn get_points_used_global_index(&self) -> GlobalIndex {
        self.global_indexes
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .points_used_global_index
    }
}

unsafe impl Send for Metering {}
unsafe impl Sync for Metering {}

impl MemoryUsage for Metering {
    fn size_of_val(&self, tracker: &mut dyn MemoryUsageTracker) -> usize {
        mem::size_of_val(self) + self.global_indexes.size_of_val(tracker)
            - mem::size_of_val(&self.global_indexes)
    }
}

impl ModuleMiddleware for Metering {
    fn generate_function_middleware(
        &self,
        _local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware> {
        Box::new(FunctionMetering {
            accumulated_cost: Default::default(),
            local_count: 0,
            unmetered_locals: self.unmetered_locals,
            instance_config: self.instance_config.clone(),
            breakpoints_middleware: self.breakpoints_middleware.clone(),
            global_indexes: self.global_indexes.lock().unwrap().clone().unwrap(),
        })
    }

    fn transform_module_info(&self, module_info: &mut ModuleInfo) {
        let mut global_indexes = self.global_indexes.lock().unwrap();

        let points_limit = self.points_limit as i64;

        *global_indexes = Some(MeteringGlobalIndexes {
            points_limit_global_index: create_i64_global_index(
                module_info,
                METERING_POINTS_LIMIT,
                points_limit,
            ),
            points_used_global_index: create_i64_global_index(module_info, METERING_POINTS_USED, 0),
        });
    }
}

impl MiddlewareWithProtectedGlobals for Metering {
    fn protected_globals(&self) -> Vec<u32> {
        vec![
            self.get_points_limit_global_index().as_u32(),
            self.get_points_used_global_index().as_u32(),
        ]
    }
}

#[derive(Debug)]
struct FunctionMetering {
    accumulated_cost: u64,
    /// The locals of this function fed so far, across all declaration groups.
    local_count: u32,
    unmetered_locals: usize,
    instance_config: Arc<InstanceConfig>,
    breakpoints_middleware: Arc<Breakpoints>,
    global_indexes: MeteringGlobalIndexes,
}

impl FunctionMetering {
    fn inject_points_used_increment(&self, state: &mut MiddlewareReaderState) {
        state.extend(&[
            Operator::GlobalGet {
                global_index: self.global_indexes.points_used_global_index.as_u32(),
            },
            Operator::I64Const {
                value: self.accumulated_cost as i64,
            },
            Operator::I64Add,
            Operator::GlobalSet {
                global_index: self.global_indexes.points_used_global_index.as_u32(),
            },
        ]);
    }

    fn inject_out_of_gas_check(&self, state: &mut MiddlewareReaderState) {
        state.extend(&[
            Operator::GlobalGet {
                global_index: self.global_indexes.points_used_global_index.as_u32(),
            },
            Operator::GlobalGet {
                global_index: self.global_indexes.points_limit_global_index.as_u32(),
            },
            Operator::I64GeU,
        ]);
        self.breakpoints_middleware
            .inject_breakpoint_condition(state, BREAKPOINT_VALUE_OUT_OF_GAS);
    }
}

impl FunctionMiddleware for FunctionMetering {
    fn feed<'b>(
        &mut self,
        operator: Operator<'b>,
        state: &mut MiddlewareReaderState<'b>,
    ) -> Result<(), MiddlewareError> {
        // Get the cost of the current operator, and add it to the accumulator.
        // This needs to be done before the metering logic, to prevent operators like `Call` from escaping metering in some
        // corner cases.
        let cost = get_operator_cost(&operator, &self.instance_config);
        match cost {
            OperatorCost::Illegal => {
                return Err(MiddlewareError::new(
                    crate::executor_interface::METERING_MIDDLEWARE,
                    format!("Unsupported operator: {operator:?}"),
                ));
            }
            OperatorCost::Base(base) => self.accumulated_cost += base as u64,
        }

        if is_control_flow_operator(&operator) {
            self.inject_points_used_increment(state);
            self.inject_out_of_gas_check(state);

            self.accumulated_cost = 0;
        }

        state.push_operator(operator);

        Ok(())
    }

    /// Called once per local declaration group, with the number of locals in the group.
    fn feed_local_count(&mut self, count: u32) -> Result<(), MiddlewareError> {
        check_local_count_exceeded(count)?;

        if self.instance_config.meter_locals_per_function {
            self.meter_locals_per_function(count)
        } else {
            self.meter_locals_per_group(count);
            Ok(())
        }
    }
}

impl FunctionMetering {
    /// Charges the locals of the function as one count, whatever the grouping: each group is
    /// charged for the locals it adds beyond the function's unmetered allowance.
    fn meter_locals_per_function(&mut self, count: u32) -> Result<(), MiddlewareError> {
        let before = self.local_count;
        let after = before.saturating_add(count);
        check_local_count_exceeded(after)?;
        self.local_count = after;

        let unmetered_locals = self.unmetered_locals as u64;
        let metered_before = (before as u64).saturating_sub(unmetered_locals);
        let metered_after = (after as u64).saturating_sub(unmetered_locals);
        let local_cost = self.instance_config.local_allocate_cost as u64;
        self.accumulated_cost += (metered_after - metered_before) * local_cost;

        Ok(())
    }

    /// Legacy: every group is charged on its own, with the full unmetered allowance. Kept
    /// unchanged, since contracts compiled under it must keep their gas cost.
    fn meter_locals_per_group(&mut self, count: u32) {
        let unmetered_locals = self.unmetered_locals as u32;
        if count > unmetered_locals {
            let metered_locals = count - unmetered_locals;
            let local_cost = self.instance_config.local_allocate_cost;
            let metered_locals_cost = metered_locals * local_cost;
            self.accumulated_cost += metered_locals_cost as u64;
        }
    }
}

pub(crate) fn set_points_limit(
    instance: &Instance,
    limit: u64,
) -> Result<(), crate::executor_interface::GlobalAccessError> {
    set_global_value_u64(instance, METERING_POINTS_LIMIT, limit)
}

pub(crate) fn set_points_used(
    instance: &Instance,
    points: u64,
) -> Result<(), crate::executor_interface::GlobalAccessError> {
    set_global_value_u64(instance, METERING_POINTS_USED, points)
}

pub(crate) fn get_points_used(
    instance: &Instance,
) -> Result<u64, crate::executor_interface::GlobalAccessError> {
    get_global_value_u64(instance, METERING_POINTS_USED)
}

fn check_local_count_exceeded(count: u32) -> Result<(), MiddlewareError> {
    if count > MAX_LOCAL_COUNT {
        return Err(MiddlewareError::new(
            crate::executor_interface::METERING_MIDDLEWARE,
            format!("maximum number of locals({MAX_LOCAL_COUNT}) exceeded({count})"),
        ));
    }

    Ok(())
}
