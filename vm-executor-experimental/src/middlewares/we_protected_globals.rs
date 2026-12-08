use std::{mem, sync::Arc};

use loupe::{MemoryUsage, MemoryUsageTracker};
use wasmer::{
    LocalFunctionIndex,
    sys::{FunctionMiddleware, MiddlewareReaderState, ModuleMiddleware},
    wasmparser::Operator,
};
use wasmer_types::{MiddlewareError, ModuleInfo};

use super::MiddlewareWithProtectedGlobals;

/// Rejects modules that write to the globals the other middlewares rely on (the points
/// counter, the breakpoint, the `memory.grow` state), so that a contract cannot reset its own
/// gas or clear its own breakpoint.
#[derive(Debug)]
pub struct ProtectedGlobals {
    protected_middlewares: Vec<Arc<dyn MiddlewareWithProtectedGlobals>>,
}

impl ProtectedGlobals {
    pub(crate) fn new(protected_middlewares: Vec<Arc<dyn MiddlewareWithProtectedGlobals>>) -> Self {
        Self {
            protected_middlewares,
        }
    }

    fn get_protected_globals(&self) -> Vec<u32> {
        let mut protected_globals = vec![];
        for middleware in &self.protected_middlewares {
            protected_globals.extend(middleware.protected_globals())
        }
        protected_globals
    }
}

unsafe impl Send for ProtectedGlobals {}
unsafe impl Sync for ProtectedGlobals {}

impl MemoryUsage for ProtectedGlobals {
    fn size_of_val(&self, _tracker: &mut dyn MemoryUsageTracker) -> usize {
        mem::size_of_val(self)
    }
}

impl ModuleMiddleware for ProtectedGlobals {
    fn generate_function_middleware<'a>(
        &self,
        _local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware<'a> + 'a> {
        Box::new(FunctionProtectedGlobals {
            protected_globals: self.get_protected_globals(),
        })
    }

    fn transform_module_info(&self, _module_info: &mut ModuleInfo) -> Result<(), MiddlewareError> {
        Ok(())
    }
}

#[derive(Debug)]
struct FunctionProtectedGlobals {
    protected_globals: Vec<u32>,
}

impl FunctionProtectedGlobals {
    fn check_protected_globals_invalid_access(
        &self,
        operator: &Operator,
    ) -> Result<(), MiddlewareError> {
        let Operator::GlobalSet { global_index } = *operator else {
            return Ok(());
        };

        if self.protected_globals.contains(&global_index) {
            return Err(MiddlewareError::new(
                "protected_globals_middleware",
                "protected globals invalid access",
            ));
        }

        Ok(())
    }
}

impl<'a> FunctionMiddleware<'a> for FunctionProtectedGlobals {
    fn feed(
        &mut self,
        operator: Operator<'a>,
        state: &mut MiddlewareReaderState<'a>,
    ) -> Result<(), MiddlewareError> {
        self.check_protected_globals_invalid_access(&operator)?;

        state.push_operator(operator);

        Ok(())
    }
}
