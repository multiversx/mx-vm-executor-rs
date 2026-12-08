use super::{BREAKPOINT_VALUE_OUT_OF_GAS, Breakpoints, get_operator_cost};
use crate::we_helpers::{
    create_i64_global_index, get_global_value_u64, is_control_flow_operator, set_global_value_u64,
};
use multiversx_chain_vm_executor::OperatorCost;
use multiversx_chain_vm_executor::{GlobalAccessError, InstanceConfig, MAX_FUNCTION_LOCALS};
use std::sync::{Arc, Mutex};
use wasmer::sys::{FunctionMiddleware, MiddlewareReaderState, ModuleMiddleware};
use wasmer::wasmparser::{Operator, ValType};
use wasmer::{AsStoreMut, Instance, LocalFunctionIndex};
use wasmer_types::{GlobalIndex, MiddlewareError, ModuleInfo};

const METERING_POINTS_LIMIT: &str = "metering_points_limit";
const METERING_POINTS_USED: &str = "metering_points_used";
const POINTS_LIMIT_INIT: i64 = 0;

#[derive(Clone, Debug)]
struct MeteringGlobalIndexes {
    points_limit_global_index: GlobalIndex,
    points_used_global_index: GlobalIndex,
}

#[derive(Debug)]
pub(crate) struct Metering {
    instance_config: Arc<InstanceConfig>,
    breakpoints_middleware: Arc<Breakpoints>,
    global_indexes: Mutex<Option<MeteringGlobalIndexes>>,
}

impl Metering {
    pub(crate) fn new(
        instance_config: Arc<InstanceConfig>,
        breakpoints_middleware: Arc<Breakpoints>,
    ) -> Self {
        Self {
            instance_config,
            breakpoints_middleware,
            global_indexes: Mutex::new(None),
        }
    }

    pub fn get_points_limit_global_index(&self) -> GlobalIndex {
        self.global_indexes
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .points_limit_global_index
    }

    pub fn get_points_used_global_index(&self) -> GlobalIndex {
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

impl ModuleMiddleware for Metering {
    fn generate_function_middleware<'a>(
        &self,
        _local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware<'a> + 'a> {
        Box::new(FunctionMetering {
            accumulated_cost: Default::default(),
            locals_error: None,
            instance_config: self.instance_config.clone(),
            breakpoints_middleware: self.breakpoints_middleware.clone(),
            global_indexes: self.global_indexes.lock().unwrap().clone().unwrap(),
        })
    }

    fn transform_module_info(&self, module_info: &mut ModuleInfo) -> Result<(), MiddlewareError> {
        let mut global_indexes = self.global_indexes.lock().unwrap();

        *global_indexes = Some(MeteringGlobalIndexes {
            points_limit_global_index: create_i64_global_index(
                module_info,
                METERING_POINTS_LIMIT,
                POINTS_LIMIT_INIT,
            ),
            points_used_global_index: create_i64_global_index(module_info, METERING_POINTS_USED, 0),
        });

        Ok(())
    }
}

#[derive(Debug)]
struct FunctionMetering {
    accumulated_cost: u64,
    /// `locals_info` cannot fail, so the error is deferred to the first `feed`.
    locals_error: Option<MiddlewareError>,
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

impl<'a> FunctionMiddleware<'a> for FunctionMetering {
    /// Called once per function, with all its declared locals, whatever their grouping.
    ///
    /// So the locals are always metered as one count, like the Wasmer 2 backend does with
    /// [`InstanceConfig::meter_locals_per_function`] set. The legacy per-group metering cannot be
    /// reproduced here: the group boundaries are not visible.
    fn locals_info(&mut self, locals: &[ValType]) {
        let count = locals.len() as u32;
        if let Err(err) = check_local_count_exceeded(count) {
            self.locals_error = Some(err);
            return;
        }
        let metered_locals = count.saturating_sub(self.instance_config.unmetered_locals);
        let local_cost = self.instance_config.local_allocate_cost;
        self.accumulated_cost += metered_locals as u64 * local_cost as u64;
    }

    fn feed(
        &mut self,
        operator: Operator<'a>,
        state: &mut MiddlewareReaderState<'a>,
    ) -> Result<(), MiddlewareError> {
        if let Some(err) = self.locals_error.take() {
            return Err(err);
        }

        // Get the cost of the current operator, and add it to the accumulator.
        // This needs to be done before the metering logic, to prevent operators like `Call` from escaping metering in some
        // corner cases.
        let cost = get_operator_cost(&operator, &self.instance_config);
        match cost {
            OperatorCost::Illegal => {
                return Err(MiddlewareError::new(
                    "metering_middleware",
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
}

#[allow(dead_code)]
pub(crate) fn get_points_limit(
    instance: &Instance,
    store: &mut impl AsStoreMut,
) -> Result<u64, GlobalAccessError> {
    get_global_value_u64(instance, store, METERING_POINTS_LIMIT)
}

pub(crate) fn set_points_limit(
    instance: &Instance,
    store: &mut impl AsStoreMut,
    limit: u64,
) -> Result<(), GlobalAccessError> {
    set_global_value_u64(instance, store, METERING_POINTS_LIMIT, limit)
}

pub(crate) fn get_points_used(
    instance: &Instance,
    store: &mut impl AsStoreMut,
) -> Result<u64, GlobalAccessError> {
    get_global_value_u64(instance, store, METERING_POINTS_USED)
}

pub(crate) fn set_points_used(
    instance: &Instance,
    store: &mut impl AsStoreMut,
    points: u64,
) -> Result<(), GlobalAccessError> {
    set_global_value_u64(instance, store, METERING_POINTS_USED, points)
}

fn check_local_count_exceeded(count: u32) -> Result<(), MiddlewareError> {
    if count > MAX_FUNCTION_LOCALS {
        return Err(MiddlewareError::new(
            "metering_middleware",
            format!("maximum number of locals({MAX_FUNCTION_LOCALS}) exceeded({count})"),
        ));
    }

    Ok(())
}
