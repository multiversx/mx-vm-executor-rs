use std::fmt::{self, Display, Formatter};

use crate::{COMPILATION_FAILED, FunctionLimit, StackModelError};

use super::{ForeignMessage, GlobalAccessError};

pub const COMPILE_ERROR_PREFIX: &str = "WebAssembly translation error";
pub const METERING_MIDDLEWARE: &str = "metering_middleware";
pub const MEMORY_GROW_LIMIT_MIDDLEWARE: &str = "MemoryGrowLimit";
pub const MEMORY_GROW_LIMIT_EXCEEDED: &str = "memory.grow limit exceeded";
pub const MALFORMED_MODULE: &str = "malformed contract code";
pub const NO_FRAME_WEIGHTS: &str =
    "no frame weights for the contract: stack limits cannot be applied";
pub const FUNCTION_OVER_LIMIT: &str = "contract function is over the limits of the stack model";

/// Creating an instance (`ExecutorLegacy::new_instance`, `ExecutorLegacy::new_instance_from_cache`):
/// the checks before compilation, compilation, the cache, instantiation and the checks on the
/// instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceCreationError {
    // ---------------------------------------------------------------------------------------------
    // Configuration
    // ---------------------------------------------------------------------------------------------
    /// `failed to acquire lock for reading instance config` (a poisoned lock).
    InstanceConfigReadLock,

    // ---------------------------------------------------------------------------------------------
    // Module checks, before compilation (the prepass)
    // ---------------------------------------------------------------------------------------------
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

    /// `reference types in function signatures are not allowed in smart contracts`
    RefTypesNotAllowed,

    /// `v128 (SIMD) types are not allowed in smart contracts`
    V128NotAllowed,

    /// `float types are not allowed in smart contracts`
    FloatNotAllowed,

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
    /// `contract compilation failed`: any compilation failure, with `uniform_compile_error`.
    CompilationFailed,

    /// OPEN: Wasmer's `CompileError`, without `uniform_compile_error`: the validator's,
    /// a middleware's, or Singlepass's text. NOT deterministic: Singlepass compiles functions in
    /// parallel, and which failure is reported depends on the threads.
    Compilation(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Cache
    // ---------------------------------------------------------------------------------------------
    /// `cached module has no instance config header`
    CacheHeaderMissing,

    /// `cached module header is truncated`
    CacheHeaderTruncated,

    /// `cached module header is corrupted`
    CacheHeaderCorrupted,

    /// `cached module was compiled under a different instance config`
    CacheConfigMismatch,

    /// OPEN: Wasmer's `DeserializeError`. The cache is local to the node, so this can differ
    /// between nodes (a corrupted entry).
    CacheDeserialize(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Instantiation and the checks on the instance
    // ---------------------------------------------------------------------------------------------
    /// OPEN: Wasmer's `InstantiationError`. For a link error, the text holds the import's module and
    /// field names, from the contract (`Error while importing "{module}"."{name}": ...`).
    /// Deterministic.
    Instantiation(ForeignMessage),

    /// `{error}`: setting the initial points limit (the gas limit of the compilation options).
    Global(GlobalAccessError),

    /// `no memory declared in smart contract`
    NoMemory,

    /// `more than one memory declared in smart contract`
    MultipleMemories,

    /// `memory size exceeds maximum allowed`
    MemoryTooLarge,

    /// OPEN (contract-controlled): `invalid function (invalid name): {name}`, the exported name as
    /// written in the contract, with NUL written as `\0`. Deterministic.
    InvalidExportName { name: String },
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
            | CacheDeserialize(_)
            | Instantiation(_)
            | InvalidExportName { .. } => false,
            Global(error) => error.is_closed(),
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

impl Display for InstanceCreationError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceCreationError::*;
        match self {
            InstanceConfigReadLock => {
                f.write_str("failed to acquire lock for reading instance config")
            }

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
            RefTypesNotAllowed => f.write_str(
                "reference types in function signatures are not allowed in smart contracts",
            ),
            V128NotAllowed => f.write_str("v128 (SIMD) types are not allowed in smart contracts"),
            FloatNotAllowed => f.write_str("float types are not allowed in smart contracts"),
            NonFunctionImportNotAllowed => {
                f.write_str("only function imports are allowed in smart contracts")
            }
            TableElementTypeNotFuncref => f.write_str("table element type must be funcref"),
            TableMaximumMissing => f.write_str("table must declare a maximum size"),
            TableMinimumOverMaximum => f.write_str("table minimum exceeds its maximum"),
            TableMaximumOverLimit => f.write_str("table maximum exceeds the allowed limit"),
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

            CacheHeaderMissing => f.write_str("cached module has no instance config header"),
            CacheHeaderTruncated => f.write_str("cached module header is truncated"),
            CacheHeaderCorrupted => f.write_str("cached module header is corrupted"),
            CacheConfigMismatch => {
                f.write_str("cached module was compiled under a different instance config")
            }
            CacheDeserialize(message) => message.fmt(f),

            Instantiation(message) => message.fmt(f),
            Global(error) => error.fmt(f),
            NoMemory => f.write_str("no memory declared in smart contract"),
            MultipleMemories => f.write_str("more than one memory declared in smart contract"),
            MemoryTooLarge => f.write_str("memory size exceeds maximum allowed"),
            InvalidExportName { name } => write!(
                f,
                "invalid function (invalid name): {}",
                name.replace('\0', "\\0")
            ),
        }
    }
}

impl std::error::Error for InstanceCreationError {}

impl From<GlobalAccessError> for InstanceCreationError {
    fn from(error: GlobalAccessError) -> Self {
        InstanceCreationError::Global(error)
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
            (
                InstanceConfigReadLock,
                "failed to acquire lock for reading instance config",
            ),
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
                RefTypesNotAllowed,
                "reference types in function signatures are not allowed in smart contracts",
            ),
            (
                V128NotAllowed,
                "v128 (SIMD) types are not allowed in smart contracts",
            ),
            (
                FloatNotAllowed,
                "float types are not allowed in smart contracts",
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
                CacheHeaderMissing,
                "cached module has no instance config header",
            ),
            (CacheHeaderTruncated, "cached module header is truncated"),
            (CacheHeaderCorrupted, "cached module header is corrupted"),
            (
                CacheConfigMismatch,
                "cached module was compiled under a different instance config",
            ),
            (CacheDeserialize(foreign("d")), "d"),
            (Instantiation(foreign("link error")), "link error"),
            (
                Global(GlobalAccessError::Missing {
                    name: "points_limit".to_string(),
                }),
                "Missing export points_limit",
            ),
            (NoMemory, "no memory declared in smart contract"),
            (
                MultipleMemories,
                "more than one memory declared in smart contract",
            ),
            (MemoryTooLarge, "memory size exceeds maximum allowed"),
            (
                InvalidExportName {
                    name: "a\0b".to_string(),
                },
                "invalid function (invalid name): a\\0b",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
