use loupe::{MemoryUsage, MemoryUsageTracker};
use std::fs::{self, File};
use std::io::Write;
use std::mem;
use wasmer::LocalFunctionIndex;
use wasmer::sys::{FunctionMiddleware, MiddlewareReaderState, ModuleMiddleware};
use wasmer::wasmparser::Operator;
use wasmer_types::{MiddlewareError, ModuleInfo};

const OPCODE_TRACE_PATH: &str = "opcode.trace2";

/// Logs every operator of every function, as it is compiled, to `opcode.trace2` in the working
/// directory.
/// Debugging aid only, enabled by
/// [`ExperimentalExecutor::with_opcode_trace`](crate::ExperimentalExecutor::with_opcode_trace).
#[derive(Debug)]
pub struct OpcodeTracer {}

impl OpcodeTracer {
    pub(crate) fn new() -> Self {
        File::create(OPCODE_TRACE_PATH).unwrap();
        Self {}
    }
}

unsafe impl Send for OpcodeTracer {}
unsafe impl Sync for OpcodeTracer {}

impl MemoryUsage for OpcodeTracer {
    fn size_of_val(&self, _tracker: &mut dyn MemoryUsageTracker) -> usize {
        mem::size_of_val(self)
    }
}

impl ModuleMiddleware for OpcodeTracer {
    fn generate_function_middleware<'a>(
        &self,
        local_function_index: LocalFunctionIndex,
    ) -> Box<dyn FunctionMiddleware<'a> + 'a> {
        let file = fs::OpenOptions::new()
            .append(true)
            .open(OPCODE_TRACE_PATH)
            .unwrap();

        Box::new(FunctionOpcodeTracer {
            output_file: file,
            local_function_index: local_function_index.as_u32(),
            counter: 0,
        })
    }

    fn transform_module_info(&self, _module_info: &mut ModuleInfo) -> Result<(), MiddlewareError> {
        Ok(())
    }
}

#[derive(Debug)]
struct FunctionOpcodeTracer {
    output_file: File,
    local_function_index: u32,
    counter: u32,
}

impl FunctionOpcodeTracer {
    fn trace_operator(&mut self, operator: &Operator) {
        self.output_file
            .write_all(
                format!(
                    "[fn: {:08b}({}), operator: {:08b}({})]\t{:?}\n",
                    self.local_function_index,
                    self.local_function_index,
                    self.counter,
                    self.counter,
                    operator
                )
                .as_bytes(),
            )
            .unwrap();
        self.counter += 1;
    }
}

impl<'a> FunctionMiddleware<'a> for FunctionOpcodeTracer {
    fn feed(
        &mut self,
        operator: Operator<'a>,
        state: &mut MiddlewareReaderState<'a>,
    ) -> Result<(), MiddlewareError> {
        self.trace_operator(&operator);

        state.push_operator(operator);

        Ok(())
    }
}
