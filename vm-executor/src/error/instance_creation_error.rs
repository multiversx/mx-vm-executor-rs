use std::fmt::{self, Display, Formatter};

use crate::{FunctionLimit, StackModelError};

use super::{
    CodedError, ErrorCode, ForeignMessage, InstanceSetupError, PREFIX_INSTANCE_CREATION,
    ShortMessage, write_long,
};

pub const METERING_MIDDLEWARE: &str = "metering_middleware";
pub const MEMORY_GROW_LIMIT_MIDDLEWARE: &str = "MemoryGrowLimit";
pub const MEMORY_GROW_LIMIT_EXCEEDED: &str = "memory.grow limit exceeded";

/// What a refused value type is, see [`InstanceCreationError::ValueTypeNotAllowed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueTypeKind {
    /// `f32` or `f64`.
    Float,
    /// `v128` (SIMD).
    V128,
    /// `funcref`, `externref` or `exnref`.
    Reference,
    /// A block, loop or if with a function type (multi-value).
    MultiValueBlock,
    /// Any other type: one that the parser reads where a value type is expected, or one that a
    /// later wasmparser adds.
    Other,
}

impl ValueTypeKind {
    /// The reason of the short message: the kind is part of it.
    pub fn reason(self) -> &'static str {
        match self {
            ValueTypeKind::Float => "value type not allowed (float)",
            ValueTypeKind::V128 => "value type not allowed (v128)",
            ValueTypeKind::Reference => "value type not allowed (reference)",
            ValueTypeKind::MultiValueBlock => "value type not allowed (multi-value block)",
            ValueTypeKind::Other => "value type not allowed (other)",
        }
    }

    /// The name of the kind.
    pub fn name(self) -> &'static str {
        match self {
            ValueTypeKind::Float => "float",
            ValueTypeKind::V128 => "v128",
            ValueTypeKind::Reference => "reference",
            ValueTypeKind::MultiValueBlock => "multi-value block",
            ValueTypeKind::Other => "other",
        }
    }
}

/// Creating an instance from wasm bytes (`ExecutorLegacy::new_instance`): the checks before
/// compilation, compilation, then the steps shared with creation from the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceCreationError {
    // ---------------------------------------------------------------------------------------------
    // Module checks, before compilation (the prepass)
    // ---------------------------------------------------------------------------------------------
    /// The code is empty: checked before anything else.
    EmptyCode,

    /// The code does not start with the binary magic and version 1: text is refused here.
    NotBinaryWasm,

    /// wasmparser cannot read a section or entry. The details are its `BinaryReaderError` (a
    /// description and a byte offset).
    Malformed(ForeignMessage),

    /// A section id that the prepass does not know.
    UnknownSection { id: u8 },

    /// A module linking section.
    ModuleLinkingSection,

    /// A start function.
    StartFunctionNotAllowed,

    /// A value type other than `i32` and `i64`, or a block with a function type. One error, one
    /// code; the kind tells which, and is part of the short message (`value type not allowed
    /// (float)`).
    ValueTypeNotAllowed { kind: ValueTypeKind },

    /// An import other than a function (table, memory, global).
    NonFunctionImportNotAllowed,

    /// A table whose element type is not `funcref`.
    TableElementTypeNotFuncref,

    /// A table without a maximum.
    TableMaximumMissing,

    /// A table whose minimum is over its maximum.
    TableMinimumOverMaximum,

    /// A table whose maximum is over `MAX_TABLE_ELEMENTS`.
    TableMaximumOverLimit,

    /// A memory whose minimum is over its maximum. The validator refuses such a module too, but it
    /// runs after the prepass.
    MemoryMinimumOverMaximum,

    /// An operator that is not in the opcode version of the instance config. The details are the
    /// `Debug` text of wasmparser's `Operator` (its name and immediates).
    OperatorNotAllowed { operator: ForeignMessage },

    /// More `memory.grow` instructions than `MAX_MEMORY_GROW_INSTRUCTIONS`.
    MemoryGrowLimitExceeded,

    /// A function over a limit of the stack model. The details say which function and limit.
    FunctionOverLimit {
        function: usize,
        limit: FunctionLimit,
        value: u64,
        max: u64,
    },

    /// The stack model cannot weigh the functions of the module. The details are a
    /// `StackModelError::Malformed`: text of this crate (with indexes from the contract), the
    /// `Debug` text of a wasmparser `Operator`, or a wasmparser `BinaryReaderError`.
    NoFrameWeights(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Compilation
    // ---------------------------------------------------------------------------------------------
    /// Any compilation failure, whatever the reason: a validation error, a refusal of a middleware
    /// or of the code generator, a panic of the compiler. The compiler's own error is only logged:
    /// Singlepass compiles the functions of a module in parallel, and when several fail, which
    /// error it returns depends on the threads.
    CompilationFailed,

    // ---------------------------------------------------------------------------------------------
    // The host
    // ---------------------------------------------------------------------------------------------
    /// The host has no contract to give the executor, only a placeholder for it: a wasm file a
    /// test names but that does not exist (see [`crate::check_missing_wasm`]), or a contract that
    /// an executor of a test framework does not know. The details say which contract, in the
    /// host's words.
    ///
    /// Never reached by the released VM, which always has the code. A host that composes
    /// several executors matches on it to try the next one.
    ContractNotAvailable(ForeignMessage),

    /// The host has no executor for this context, only a [`crate::NoExecutor`] standing in for one. A bug of the
    /// host. Not `ContractNotAvailable`, so that a host composing executors does not take it
    /// for a contract it can look up elsewhere.
    NoExecutor,

    // ---------------------------------------------------------------------------------------------
    // Instantiation and the checks on the instance
    // ---------------------------------------------------------------------------------------------
    /// Reading the config, instantiation, and the checks on the instance.
    Setup(InstanceSetupError),
}

impl InstanceCreationError {
    /// The error of a function over the limits of the stack model, `None` for a malformed module.
    pub fn function_over_limit(error: &StackModelError) -> Option<Self> {
        match *error {
            StackModelError::LimitExceeded {
                function,
                limit,
                value,
                max,
            } => Some(InstanceCreationError::FunctionOverLimit {
                function,
                limit,
                value,
                max,
            }),
            StackModelError::Malformed(_) => None,
        }
    }

    /// The details of the long message.
    fn details(&self) -> Option<String> {
        use InstanceCreationError::*;
        match self {
            Malformed(message) | NoFrameWeights(message) | ContractNotAvailable(message) => {
                Some(message.0.clone())
            }
            UnknownSection { id } => Some(format!("id {id}")),
            OperatorNotAllowed { operator } => Some(operator.0.clone()),
            FunctionOverLimit {
                function,
                limit,
                value,
                max,
            } => Some(format!(
                "function {function}: {} {value} is over the limit of {max}",
                limit.name()
            )),
            Setup(error) => error.details(),
            _ => None,
        }
    }
}

impl Display for InstanceCreationError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write_long(f, self.short_message(), self.details())
    }
}

impl std::error::Error for InstanceCreationError {}

impl CodedError for InstanceCreationError {
    fn code(&self) -> ErrorCode {
        use InstanceCreationError::*;
        match self {
            EmptyCode => ErrorCode::EmptyCode,
            NotBinaryWasm => ErrorCode::NotBinaryWasm,
            Malformed(_) => ErrorCode::Malformed,
            UnknownSection { .. } => ErrorCode::UnknownSection,
            ModuleLinkingSection => ErrorCode::ModuleLinkingSection,
            StartFunctionNotAllowed => ErrorCode::StartFunctionNotAllowed,
            ValueTypeNotAllowed { .. } => ErrorCode::ValueTypeNotAllowed,
            NonFunctionImportNotAllowed => ErrorCode::NonFunctionImportNotAllowed,
            TableElementTypeNotFuncref => ErrorCode::TableElementTypeNotFuncref,
            TableMaximumMissing => ErrorCode::TableMaximumMissing,
            TableMinimumOverMaximum => ErrorCode::TableMinimumOverMaximum,
            TableMaximumOverLimit => ErrorCode::TableMaximumOverLimit,
            MemoryMinimumOverMaximum => ErrorCode::MemoryMinimumOverMaximum,
            OperatorNotAllowed { .. } => ErrorCode::OperatorNotAllowed,
            MemoryGrowLimitExceeded => ErrorCode::MemoryGrowLimitExceeded,
            FunctionOverLimit { .. } => ErrorCode::FunctionOverLimit,
            NoFrameWeights(_) => ErrorCode::NoFrameWeights,
            CompilationFailed => ErrorCode::CompilationFailed,
            ContractNotAvailable(_) => ErrorCode::ContractNotAvailable,
            NoExecutor => ErrorCode::NoExecutor,
            Setup(error) => error.code(),
        }
    }

    fn short_message(&self) -> ShortMessage {
        use InstanceCreationError::*;
        let reason = match self {
            EmptyCode => "empty code",
            NotBinaryWasm => "not a wasm binary",
            Malformed(_) => "malformed code",
            UnknownSection { .. } => "unknown section",
            ModuleLinkingSection => "module linking not allowed",
            StartFunctionNotAllowed => "start function not allowed",
            ValueTypeNotAllowed { kind } => kind.reason(),
            NonFunctionImportNotAllowed => "non-function import not allowed",
            TableElementTypeNotFuncref => "invalid table element type",
            TableMaximumMissing => "table maximum missing",
            TableMinimumOverMaximum => "table minimum over maximum",
            TableMaximumOverLimit => "table maximum over limit",
            MemoryMinimumOverMaximum => "memory minimum over maximum",
            OperatorNotAllowed { .. } => "opcode not allowed",
            MemoryGrowLimitExceeded => "too many memory grow instructions",
            FunctionOverLimit { .. } => "function over stack limits",
            NoFrameWeights(_) => "stack model not applicable",
            CompilationFailed => "compilation failed",
            ContractNotAvailable(_) => "contract not available",
            NoExecutor => "no executor",
            Setup(error) => error.reason(),
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_CREATION,
            reason,
        }
    }
}

impl From<InstanceSetupError> for InstanceCreationError {
    fn from(error: InstanceSetupError) -> Self {
        InstanceCreationError::Setup(error)
    }
}

#[cfg(test)]
mod long_message_tests {
    use super::*;

    /// The long message, for tooling: the short message, then the details.
    #[test]
    fn long_messages() {
        let cases: Vec<(InstanceCreationError, &str)> = vec![
            (
                InstanceCreationError::EmptyCode,
                "could not create wasmer instance: empty code",
            ),
            (
                InstanceCreationError::Malformed(ForeignMessage(
                    "Unexpected EOF (at offset 10)".into(),
                )),
                "could not create wasmer instance: malformed code: Unexpected EOF (at offset 10)",
            ),
            (
                InstanceCreationError::Setup(InstanceSetupError::InvalidExportName {
                    name: "bad-name".into(),
                }),
                "could not create wasmer instance: invalid export name: bad-name",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected);
        }
    }
}
