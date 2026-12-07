use std::fmt::{self, Display, Formatter};

use crate::{COMPILATION_FAILED, FunctionLimit, StackModelError};

use super::{
    CodedError, ErrorCode, ForeignMessage, InstanceSetupError, PREFIX_INSTANCE_CREATION,
    ShortMessage, format_with, write_long,
};

const COMPILE_ERROR_PREFIX: &str = "WebAssembly translation error";
pub const METERING_MIDDLEWARE: &str = "metering_middleware";
pub const MEMORY_GROW_LIMIT_MIDDLEWARE: &str = "MemoryGrowLimit";
pub const MEMORY_GROW_LIMIT_EXCEEDED: &str = "memory.grow limit exceeded";
const MALFORMED_MODULE: &str = "malformed contract code";
/// The legacy message of the `NoExecutor` variants, of both creation errors.
pub(crate) const NO_EXECUTOR: &str = "no executor: this context is not meant to run contracts";
const NO_FRAME_WEIGHTS: &str = "no frame weights for the contract: stack limits cannot be applied";
const FUNCTION_OVER_LIMIT: &str = "contract function is over the limits of the stack model";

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
    /// `contract code is empty`: with `centralized_errors`, before anything else.
    EmptyCode,

    /// `contract code is not a binary WebAssembly module (magic and version 1 expected)`
    NotBinaryWasm,

    /// OPEN: `WebAssembly translation error: Error when converting wat: {message}`, where the
    /// message is the `wat` crate's error. Only without `disallow_text_format`. Deterministic.
    WatConversion(ForeignMessage),

    /// OPEN: `malformed contract code: {message}`, where the message is wasmparser's
    /// `BinaryReaderError` (a description and a byte offset). Deterministic for one wasmparser
    /// version.
    Malformed(ForeignMessage),

    /// `malformed contract code: unknown section id {id}`
    UnknownSection { id: u8 },

    /// `malformed contract code: module linking sections are not supported`
    ModuleLinkingSection,

    /// `start function is not allowed in smart contracts`
    StartFunctionNotAllowed,

    /// With `value_type_whitelist`, which allows `i32` and `i64` only: a value type outside the
    /// whitelist, or a block with a function type. One error, one code; the kind tells which, and
    /// is part of the short message (`value type not allowed (float)`). Its legacy
    /// message depends on the kind (the flag is not released: legacy never reaches it).
    ValueTypeNotAllowed { kind: ValueTypeKind },

    /// `only function imports are allowed in smart contracts`
    NonFunctionImportNotAllowed,

    /// `table element type must be funcref`
    TableElementTypeNotFuncref,

    /// `table must declare a maximum size`
    TableMaximumMissing,

    /// `table minimum exceeds its maximum`
    TableMinimumOverMaximum,

    /// `table maximum exceeds the allowed limit`
    TableMaximumOverLimit,

    /// `memory minimum exceeds its maximum`. The validator refuses such a module too: without
    /// `centralized_errors` it runs first, and this error is never reached.
    MemoryMinimumOverMaximum,

    /// OPEN: `WebAssembly translation error: Error in middleware metering_middleware: Unsupported
    /// operator: {operator}`, where the operator is the `Debug` text of wasmparser's `Operator`
    /// (its name and immediates, from the contract). Deterministic for one wasmparser version.
    OperatorNotAllowed { operator: ForeignMessage },

    /// `WebAssembly translation error: Error in middleware MemoryGrowLimit: memory.grow limit
    /// exceeded`
    MemoryGrowLimitExceeded,

    /// `contract function is over the limits of the stack model: function {function}: {limit}
    /// {value} is over the limit of {max}`
    FunctionOverLimit {
        function: usize,
        limit: FunctionLimit,
        value: u64,
        max: u64,
    },

    /// OPEN: `no frame weights for the contract: stack limits cannot be applied ({message})`. The
    /// message is a `StackModelError::Malformed`: either text of this crate (with indexes from the
    /// contract), the `Debug` text of a wasmparser `Operator`, or a wasmparser `BinaryReaderError`.
    /// Deterministic for one wasmparser version.
    NoFrameWeights(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Compilation
    // ---------------------------------------------------------------------------------------------
    /// `contract compilation failed`: any compilation failure, with `centralized_errors`.
    CompilationFailed,

    /// OPEN: Wasmer's `CompileError`, without `centralized_errors`: the validator's,
    /// a middleware's, or Singlepass's text. NOT deterministic: Singlepass compiles functions in
    /// parallel, and which failure is reported depends on the threads.
    Compilation(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // The host
    // ---------------------------------------------------------------------------------------------
    /// OPEN: the host has no contract to give the executor, only a placeholder for it: a wasm
    /// file a test names but that does not exist (see [`crate::check_missing_wasm`]), or a
    /// contract that an executor of a test framework does not know. The message says which
    /// contract, in the host's words.
    ///
    /// Never reached by the released VM, which always has the code. A host that composes
    /// several executors matches on it to try the next one.
    ContractNotAvailable(ForeignMessage),

    /// `no executor: this context is not meant to run contracts`: the host has no executor
    /// for this context, only a [`crate::FailingExecutor`] standing in for one. A bug of the
    /// host. Not `ContractNotAvailable`, so that a host composing executors does not take it
    /// for a contract it can look up elsewhere.
    NoExecutor,

    // ---------------------------------------------------------------------------------------------
    // Instantiation and the checks on the instance
    // ---------------------------------------------------------------------------------------------
    /// `{error}`: reading the config, instantiation, and the checks on the instance.
    Setup(InstanceSetupError),
}

impl InstanceCreationError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        use InstanceCreationError::*;
        match self {
            WatConversion(_)
            | Malformed(_)
            | OperatorNotAllowed { .. }
            | NoFrameWeights(_)
            | Compilation(_)
            | ContractNotAvailable(_) => false,
            Setup(error) => error.is_closed(),
            _ => true,
        }
    }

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
}

impl InstanceCreationError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceCreationError::*;
        match self {
            EmptyCode => f.write_str("contract code is empty"),
            NotBinaryWasm => f.write_str(
                "contract code is not a binary WebAssembly module (magic and version 1 expected)",
            ),
            WatConversion(message) => {
                write!(
                    f,
                    "{COMPILE_ERROR_PREFIX}: Error when converting wat: {message}"
                )
            }
            Malformed(message) => write!(f, "{MALFORMED_MODULE}: {message}"),
            UnknownSection { id } => write!(f, "{MALFORMED_MODULE}: unknown section id {id}"),
            ModuleLinkingSection => write!(
                f,
                "{MALFORMED_MODULE}: module linking sections are not supported"
            ),
            StartFunctionNotAllowed => {
                f.write_str("start function is not allowed in smart contracts")
            }
            ValueTypeNotAllowed { kind } => f.write_str(match kind {
                ValueTypeKind::Reference => {
                    "reference types in function signatures are not allowed in smart contracts"
                }
                ValueTypeKind::V128 => "v128 (SIMD) types are not allowed in smart contracts",
                ValueTypeKind::Float => "float types are not allowed in smart contracts",
                ValueTypeKind::MultiValueBlock | ValueTypeKind::Other => {
                    "value type is not allowed in smart contracts"
                }
            }),
            NonFunctionImportNotAllowed => {
                f.write_str("only function imports are allowed in smart contracts")
            }
            TableElementTypeNotFuncref => f.write_str("table element type must be funcref"),
            TableMaximumMissing => f.write_str("table must declare a maximum size"),
            TableMinimumOverMaximum => f.write_str("table minimum exceeds its maximum"),
            TableMaximumOverLimit => f.write_str("table maximum exceeds the allowed limit"),
            MemoryMinimumOverMaximum => f.write_str("memory minimum exceeds its maximum"),
            OperatorNotAllowed { operator } => write!(
                f,
                "{COMPILE_ERROR_PREFIX}: Error in middleware {METERING_MIDDLEWARE}: Unsupported operator: {operator}"
            ),
            MemoryGrowLimitExceeded => write!(
                f,
                "{COMPILE_ERROR_PREFIX}: Error in middleware {MEMORY_GROW_LIMIT_MIDDLEWARE}: {MEMORY_GROW_LIMIT_EXCEEDED}"
            ),
            FunctionOverLimit {
                function,
                limit,
                value,
                max,
            } => write!(
                f,
                "{FUNCTION_OVER_LIMIT}: function {function}: {} {value} is over the limit of {max}",
                limit.name()
            ),
            NoFrameWeights(message) => write!(f, "{NO_FRAME_WEIGHTS} ({message})"),

            CompilationFailed => f.write_str(COMPILATION_FAILED),
            Compilation(message) => message.fmt(f),

            ContractNotAvailable(message) => message.fmt(f),
            NoExecutor => f.write_str(NO_EXECUTOR),

            Setup(error) => error.fmt_legacy(f),
        }
    }

    /// The details of the long message.
    fn details(&self) -> Option<String> {
        use InstanceCreationError::*;
        match self {
            WatConversion(message)
            | Malformed(message)
            | NoFrameWeights(message)
            | Compilation(message)
            | ContractNotAvailable(message) => Some(message.0.clone()),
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
            WatConversion(_) => ErrorCode::WatConversion,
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
            Compilation(_) => ErrorCode::Compilation,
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
            WatConversion(_) => "invalid text format",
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
            Compilation(_) => "compiler error",
            ContractNotAvailable(_) => "contract not available",
            NoExecutor => "no executor",
            Setup(error) => error.reason(),
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_CREATION,
            reason,
        }
    }

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
    }
}

impl From<InstanceSetupError> for InstanceCreationError {
    fn from(error: InstanceSetupError) -> Self {
        InstanceCreationError::Setup(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foreign(text: &str) -> ForeignMessage {
        ForeignMessage(text.to_string())
    }

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use InstanceCreationError::*;
        let cases: Vec<(InstanceCreationError, &str)> = vec![
            (EmptyCode, "contract code is empty"),
            (
                NotBinaryWasm,
                "contract code is not a binary WebAssembly module (magic and version 1 expected)",
            ),
            (
                WatConversion(foreign("expected `(`")),
                "WebAssembly translation error: Error when converting wat: expected `(`",
            ),
            (
                Malformed(foreign("unexpected end (at offset 0x8)")),
                "malformed contract code: unexpected end (at offset 0x8)",
            ),
            (
                UnknownSection { id: 13 },
                "malformed contract code: unknown section id 13",
            ),
            (
                ModuleLinkingSection,
                "malformed contract code: module linking sections are not supported",
            ),
            (
                StartFunctionNotAllowed,
                "start function is not allowed in smart contracts",
            ),
            (
                ValueTypeNotAllowed {
                    kind: ValueTypeKind::Reference,
                },
                "reference types in function signatures are not allowed in smart contracts",
            ),
            (
                ValueTypeNotAllowed {
                    kind: ValueTypeKind::V128,
                },
                "v128 (SIMD) types are not allowed in smart contracts",
            ),
            (
                ValueTypeNotAllowed {
                    kind: ValueTypeKind::Float,
                },
                "float types are not allowed in smart contracts",
            ),
            (
                ValueTypeNotAllowed {
                    kind: ValueTypeKind::MultiValueBlock,
                },
                "value type is not allowed in smart contracts",
            ),
            (
                ValueTypeNotAllowed {
                    kind: ValueTypeKind::Other,
                },
                "value type is not allowed in smart contracts",
            ),
            (
                NonFunctionImportNotAllowed,
                "only function imports are allowed in smart contracts",
            ),
            (
                TableElementTypeNotFuncref,
                "table element type must be funcref",
            ),
            (TableMaximumMissing, "table must declare a maximum size"),
            (TableMinimumOverMaximum, "table minimum exceeds its maximum"),
            (
                TableMaximumOverLimit,
                "table maximum exceeds the allowed limit",
            ),
            (
                MemoryMinimumOverMaximum,
                "memory minimum exceeds its maximum",
            ),
            (
                OperatorNotAllowed {
                    operator: foreign("F32Add"),
                },
                "WebAssembly translation error: Error in middleware metering_middleware: Unsupported operator: F32Add",
            ),
            (
                MemoryGrowLimitExceeded,
                "WebAssembly translation error: Error in middleware MemoryGrowLimit: memory.grow limit exceeded",
            ),
            (
                FunctionOverLimit {
                    function: 3,
                    limit: FunctionLimit::ControlDepth,
                    value: 1025,
                    max: 1024,
                },
                "contract function is over the limits of the stack model: function 3: control depth 1025 is over the limit of 1024",
            ),
            (
                NoFrameWeights(foreign("operand stack underflow")),
                "no frame weights for the contract: stack limits cannot be applied (operand stack underflow)",
            ),
            (CompilationFailed, "contract compilation failed"),
            (
                Compilation(foreign("Validation error: x")),
                "Validation error: x",
            ),
            (
                ContractNotAvailable(foreign("Contract MISSING:x.wasm")),
                "Contract MISSING:x.wasm",
            ),
            (
                NoExecutor,
                "no executor: this context is not meant to run contracts",
            ),
            (
                Setup(InstanceSetupError::NoMemory),
                "no memory declared in smart contract",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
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
