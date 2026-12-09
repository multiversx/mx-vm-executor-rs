//! The numeric codes of the errors, which the C API returns, so that the host can tell the errors
//! apart without reading their text.
//!
//! The codes are part of the interface with the host: a code is never reused for another error.
//! They are grouped by operation, one range of 100 per error type:
//!
//! | Range | Type |
//! |---|---|
//! | 1-3 | the C API itself: 1 is success, 2 an error of the C API (a null pointer, an invalid argument), 3 a panic |
//! | 1xx | [`ExecutorInitError`](super::ExecutorInitError) |
//! | 2xx | [`InstanceCreationError`](super::InstanceCreationError) |
//! | 3xx | [`InstanceSetupError`](super::InstanceSetupError), in a creation from wasm or from the cache |
//! | 4xx | [`InstanceFromCacheError`](super::InstanceFromCacheError) |
//! | 5xx | [`InstanceRuntimeError`](super::InstanceRuntimeError) |
//! | 6xx | [`InstanceResetError`](super::InstanceResetError) |
//! | 7xx | [`InstanceCacheError`](super::InstanceCacheError) |
//!
//! A [`GlobalAccessError`](super::GlobalAccessError) inside another error takes a range of 10 in
//! the range of that error, and so does a [`MemoryError`](crate::MemoryError) in
//! [`InstanceRuntimeError::Memory`](super::InstanceRuntimeError::Memory).
//!
//! All the codes are the variants of one enum, [`ErrorCode`], with explicit discriminants: the
//! compiler refuses two variants with the same number. The C API converts it to an integer, and
//! its header exports it (`enum vm_exec_error_code`, `VM_EXEC_ERROR_CODE_EMPTY_CODE`, ...: see
//! `c-api/build.rs`), so the host takes the codes from the header rather than copying them.

//!
//! # Messages
//!
//! Every error has two texts:
//!
//! * the **short message**, for the VM, which may pass it on to contracts:
//!   `<prefix>: <reason>`, see [`ShortMessage`]. It depends on the code only (and on the kind,
//!   for a refused value type, from a fixed list): the same on every
//!   node, and at most [`MAX_SHORT_MESSAGE_LEN`] bytes, so it can cross the C API in a fixed
//!   buffer;
//! * the **long message**, its `Display`, for tooling and logs (and for the VM before
//!   `InstanceConfig::centralized_errors`, which gives the texts of the released VM): it holds the
//!   details, such as the names, the offsets, and the text of Wasmer or wasmparser.

use std::fmt::{self, Display, Formatter};

/// The code of an error: one variant per error, the number is the one the C API returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum ErrorCode {
    // ExecutorInitError
    VMHooksAlreadySet = 101,
    InstanceConfigWriteLock = 102,

    // InstanceCreationError: the checks before compilation, and compilation
    EmptyCode = 201,
    NotBinaryWasm = 202,
    // Retired: no error has this code any more (text contracts are always refused, as
    // `NotBinaryWasm`). Kept so that the C header does not change, and so that the number is not
    // reused.
    WatConversion = 203,
    Malformed = 204,
    UnknownSection = 205,
    ModuleLinkingSection = 206,
    StartFunctionNotAllowed = 207,
    ValueTypeNotAllowed = 208,
    NonFunctionImportNotAllowed = 209,
    TableElementTypeNotFuncref = 210,
    TableMaximumMissing = 211,
    TableMinimumOverMaximum = 212,
    TableMaximumOverLimit = 213,
    OperatorNotAllowed = 214,
    MemoryGrowLimitExceeded = 215,
    FunctionOverLimit = 216,
    NoFrameWeights = 217,
    MemoryMinimumOverMaximum = 218,
    CompilationFailed = 230,
    Compilation = 231,
    ContractNotAvailable = 240,
    NoExecutor = 241,

    // InstanceSetupError: shared by the creation from wasm and from the cache
    SetupInstanceConfigReadLock = 301,
    Instantiation = 302,
    NoMemory = 303,
    MultipleMemories = 304,
    MemoryTooLarge = 305,
    InvalidExportName = 306,
    UnknownImport = 307,
    IncompatibleImport = 308,
    SetupGlobalMissing = 311,
    SetupGlobalIncompatibleType = 312,
    SetupGlobalNotI64 = 313,
    SetupGlobalSet = 314,

    // InstanceFromCacheError
    CacheHeaderMissing = 401,
    CacheHeaderTruncated = 402,
    CacheHeaderCorrupted = 403,
    CacheConfigMismatch = 404,
    CacheDeserialize = 405,
    CacheArtifactEmpty = 406,
    FromCacheNoExecutor = 407,

    // InstanceRuntimeError
    FunctionNotFound = 501,
    CallFailed = 502,
    UnknownBreakpointValue = 503,
    MemoryGrow = 504,
    InstanceDropped = 505,
    EarlyExitNotSupported = 506,
    RuntimeGlobalMissing = 511,
    RuntimeGlobalIncompatibleType = 512,
    RuntimeGlobalNotI64 = 513,
    RuntimeGlobalSet = 514,
    StackCounterMissing = 521,
    StackCounterIncompatibleType = 522,
    StackCounterNotI64 = 523,
    StackCounterSet = 524,
    MemoryBadBounds = 531,
    MemoryBadBoundsLower = 532,
    MemoryBadBoundsUpper = 533,
    MemoryNegativeLength = 534,

    // InstanceResetError
    ResetInstanceConfigReadLock = 601,
    InstanceConfigChanged = 602,
    ResetFailed = 603,

    // InstanceCacheError
    CacheSerialize = 701,
}

impl ErrorCode {
    /// The number of the code, as the C API returns it.
    pub fn as_u32(self) -> u32 {
        self as u32
    }
}

impl Display for ErrorCode {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.as_u32())
    }
}

/// The maximum length of a short message, in bytes: it fits a buffer of 128 bytes with its NUL.
pub const MAX_SHORT_MESSAGE_LEN: usize = 127;

/// The prefix of the short messages of [`ExecutorInitError`](super::ExecutorInitError).
pub const PREFIX_EXECUTOR_INIT: &str = "could not init executor";
/// The prefix of the short messages of [`InstanceCreationError`](super::InstanceCreationError),
/// and of the [`InstanceSetupError`](super::InstanceSetupError) it contains.
pub const PREFIX_INSTANCE_CREATION: &str = "could not create wasmer instance";
/// The prefix of the short messages of [`InstanceFromCacheError`](super::InstanceFromCacheError),
/// and of the [`InstanceSetupError`](super::InstanceSetupError) it contains.
pub const PREFIX_INSTANCE_FROM_CACHE: &str = "could not load cached wasmer instance";
/// The prefix of the short messages of [`InstanceRuntimeError`](super::InstanceRuntimeError).
pub const PREFIX_INSTANCE_RUNTIME: &str = "wasmer instance runtime error";
/// The prefix of the short messages of [`InstanceResetError`](super::InstanceResetError).
pub const PREFIX_INSTANCE_RESET: &str = "could not reset wasmer instance";
/// The prefix of the short messages of [`InstanceCacheError`](super::InstanceCacheError).
pub const PREFIX_INSTANCE_CACHE: &str = "could not cache wasmer instance";

/// The short message of an error: `<prefix>: <reason>`.
///
/// The prefix names the operation that failed (one per error type), the reason the error (one
/// per code, or one per kind for `ValueTypeNotAllowed`): short, lowercase, and fixed, with
/// nothing from the contract or from the libraries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortMessage {
    pub prefix: &'static str,
    pub reason: &'static str,
}

impl Display for ShortMessage {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.prefix, self.reason)
    }
}

/// An error of the executor, with its numeric code and its short message. Its long message is
/// its `Display`.
pub trait CodedError: std::error::Error {
    /// The code of the error: see the module documentation.
    fn code(&self) -> ErrorCode;

    /// The short message of the error, for the VM: see the module documentation.
    fn short_message(&self) -> ShortMessage;

    /// The message of the released VM, frozen: what the VM gives without
    /// `InstanceConfig::centralized_errors`. A node replaying the blocks from before that flag
    /// needs these texts as they were, so they never change.
    fn legacy_message(&self) -> String;
}

/// Writes a formatting function to a string: the legacy messages are written by such functions.
pub(crate) fn format_with(write: impl Fn(&mut Formatter) -> fmt::Result) -> String {
    struct FormatWith<W>(W);
    impl<W: Fn(&mut Formatter) -> fmt::Result> Display for FormatWith<W> {
        fn fmt(&self, f: &mut Formatter) -> fmt::Result {
            (self.0)(f)
        }
    }
    FormatWith(write).to_string()
}

/// Writes a long message: the short message, then the details, if any.
pub(crate) fn write_long(
    f: &mut Formatter,
    short: ShortMessage,
    details: Option<String>,
) -> fmt::Result {
    match details {
        Some(details) => write!(f, "{short}: {details}"),
        None => write!(f, "{short}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        ExecutorInitError, ForeignMessage, FunctionLimit, GlobalAccessError, InstanceCacheError,
        InstanceCreationError, InstanceFromCacheError, InstanceResetError, InstanceRuntimeError,
        InstanceSetupError, MemoryError, ValueTypeKind,
    };

    use super::*;

    fn foreign() -> ForeignMessage {
        ForeignMessage("x".to_string())
    }

    fn missing() -> GlobalAccessError {
        GlobalAccessError::Missing {
            name: "x".to_string(),
        }
    }

    /// The codes are part of the interface with the host: this pins every one of them.
    #[test]
    fn codes_are_the_specified_ones() {
        use InstanceCreationError as C;
        use InstanceRuntimeError as R;
        use InstanceSetupError as S;
        let cases: Vec<(Box<dyn CodedError>, u32)> = vec![
            (Box::new(ExecutorInitError::VMHooksAlreadySet), 101),
            (Box::new(ExecutorInitError::InstanceConfigWriteLock), 102),
            (Box::new(C::EmptyCode), 201),
            (Box::new(C::NotBinaryWasm), 202),
            (Box::new(C::Malformed(foreign())), 204),
            (Box::new(C::UnknownSection { id: 1 }), 205),
            (Box::new(C::ModuleLinkingSection), 206),
            (Box::new(C::StartFunctionNotAllowed), 207),
            (
                Box::new(C::ValueTypeNotAllowed {
                    kind: ValueTypeKind::Float,
                }),
                208,
            ),
            (
                Box::new(C::ValueTypeNotAllowed {
                    kind: ValueTypeKind::Other,
                }),
                208,
            ),
            (Box::new(C::NonFunctionImportNotAllowed), 209),
            (Box::new(C::TableElementTypeNotFuncref), 210),
            (Box::new(C::TableMaximumMissing), 211),
            (Box::new(C::TableMinimumOverMaximum), 212),
            (Box::new(C::TableMaximumOverLimit), 213),
            (
                Box::new(C::OperatorNotAllowed {
                    operator: foreign(),
                }),
                214,
            ),
            (Box::new(C::MemoryGrowLimitExceeded), 215),
            (
                Box::new(C::FunctionOverLimit {
                    function: 0,
                    limit: FunctionLimit::FrameWeight,
                    value: 2,
                    max: 1,
                }),
                216,
            ),
            (Box::new(C::NoFrameWeights(foreign())), 217),
            (Box::new(C::MemoryMinimumOverMaximum), 218),
            (Box::new(C::CompilationFailed), 230),
            (Box::new(C::Compilation(foreign())), 231),
            (Box::new(C::ContractNotAvailable(foreign())), 240),
            (Box::new(C::NoExecutor), 241),
            (Box::new(C::Setup(S::NoMemory)), 303),
            (Box::new(S::InstanceConfigReadLock), 301),
            (Box::new(S::Instantiation(foreign())), 302),
            (Box::new(S::UnknownImport(foreign())), 307),
            (Box::new(S::IncompatibleImport(foreign())), 308),
            (Box::new(S::NoMemory), 303),
            (Box::new(S::MultipleMemories), 304),
            (Box::new(S::MemoryTooLarge), 305),
            (
                Box::new(S::InvalidExportName {
                    name: "x".to_string(),
                }),
                306,
            ),
            (Box::new(S::Global(missing())), 311),
            (
                Box::new(S::Global(GlobalAccessError::IncompatibleType)),
                312,
            ),
            (Box::new(S::Global(GlobalAccessError::NotI64)), 313),
            (Box::new(S::Global(GlobalAccessError::Set(foreign()))), 314),
            (Box::new(InstanceFromCacheError::CacheHeaderMissing), 401),
            (Box::new(InstanceFromCacheError::CacheHeaderTruncated), 402),
            (Box::new(InstanceFromCacheError::CacheHeaderCorrupted), 403),
            (Box::new(InstanceFromCacheError::CacheConfigMismatch), 404),
            (
                Box::new(InstanceFromCacheError::CacheDeserialize(foreign())),
                405,
            ),
            (Box::new(InstanceFromCacheError::CacheArtifactEmpty), 406),
            (Box::new(InstanceFromCacheError::NoExecutor), 407),
            (
                Box::new(InstanceFromCacheError::Setup(S::Instantiation(foreign()))),
                302,
            ),
            (Box::new(R::FunctionNotFound), 501),
            (Box::new(R::CallFailed(foreign())), 502),
            (Box::new(R::UnknownBreakpointValue), 503),
            (Box::new(R::MemoryGrow(foreign())), 504),
            (Box::new(R::InstanceDropped), 505),
            (Box::new(R::EarlyExitNotSupported), 506),
            (Box::new(R::Global(missing())), 511),
            (
                Box::new(R::Global(GlobalAccessError::IncompatibleType)),
                512,
            ),
            (Box::new(R::Global(GlobalAccessError::NotI64)), 513),
            (Box::new(R::Global(GlobalAccessError::Set(foreign()))), 514),
            (Box::new(R::StackCounterReset(missing())), 521),
            (
                Box::new(R::StackCounterReset(GlobalAccessError::IncompatibleType)),
                522,
            ),
            (
                Box::new(R::StackCounterReset(GlobalAccessError::NotI64)),
                523,
            ),
            (
                Box::new(R::StackCounterReset(GlobalAccessError::Set(foreign()))),
                524,
            ),
            (Box::new(R::Memory(MemoryError::BadBounds)), 531),
            (Box::new(R::Memory(MemoryError::BadBoundsLower)), 532),
            (Box::new(R::Memory(MemoryError::BadBoundsUpper)), 533),
            (Box::new(R::Memory(MemoryError::NegativeLength)), 534),
            (Box::new(InstanceResetError::InstanceConfigReadLock), 601),
            (Box::new(InstanceResetError::InstanceConfigChanged), 602),
            (Box::new(InstanceResetError::Failed(foreign())), 603),
            (Box::new(InstanceCacheError::Serialize(foreign())), 701),
        ];

        // the short messages: pinned, at most MAX_SHORT_MESSAGE_LEN bytes, and no two codes share
        // one (a setup error has one per operation it is part of)
        let shorts: Vec<String> = cases
            .iter()
            .map(|(error, code)| format!("{code} {}", error.short_message()))
            .collect();
        let expected = [
            "101 could not init executor: vm hooks already set",
            "102 could not init executor: config lock poisoned",
            "201 could not create wasmer instance: empty code",
            "202 could not create wasmer instance: not a wasm binary",
            "204 could not create wasmer instance: malformed code",
            "205 could not create wasmer instance: unknown section",
            "206 could not create wasmer instance: module linking not allowed",
            "207 could not create wasmer instance: start function not allowed",
            "208 could not create wasmer instance: value type not allowed (float)",
            "208 could not create wasmer instance: value type not allowed (other)",
            "209 could not create wasmer instance: non-function import not allowed",
            "210 could not create wasmer instance: invalid table element type",
            "211 could not create wasmer instance: table maximum missing",
            "212 could not create wasmer instance: table minimum over maximum",
            "213 could not create wasmer instance: table maximum over limit",
            "214 could not create wasmer instance: opcode not allowed",
            "215 could not create wasmer instance: too many memory grow instructions",
            "216 could not create wasmer instance: function over stack limits",
            "217 could not create wasmer instance: stack model not applicable",
            "218 could not create wasmer instance: memory minimum over maximum",
            "230 could not create wasmer instance: compilation failed",
            "231 could not create wasmer instance: compiler error",
            "240 could not create wasmer instance: contract not available",
            "241 could not create wasmer instance: no executor",
            "303 could not create wasmer instance: no memory",
            "301 could not create wasmer instance: config lock poisoned",
            "302 could not create wasmer instance: instantiation failed",
            "307 could not create wasmer instance: unknown import",
            "308 could not create wasmer instance: import signature mismatch",
            "303 could not create wasmer instance: no memory",
            "304 could not create wasmer instance: multiple memories",
            "305 could not create wasmer instance: memory too large",
            "306 could not create wasmer instance: invalid export name",
            "311 could not create wasmer instance: missing export",
            "312 could not create wasmer instance: incompatible export type",
            "313 could not create wasmer instance: export value not i64",
            "314 could not create wasmer instance: global set failed",
            "401 could not load cached wasmer instance: cache header missing",
            "402 could not load cached wasmer instance: cache header truncated",
            "403 could not load cached wasmer instance: cache header corrupted",
            "404 could not load cached wasmer instance: cache config mismatch",
            "405 could not load cached wasmer instance: deserialization failed",
            "406 could not load cached wasmer instance: cache artifact empty",
            "407 could not load cached wasmer instance: no executor",
            "302 could not load cached wasmer instance: instantiation failed",
            "501 wasmer instance runtime error: function not found",
            "502 wasmer instance runtime error: call failed",
            "503 wasmer instance runtime error: unknown breakpoint",
            "504 wasmer instance runtime error: memory grow failed",
            "505 wasmer instance runtime error: instance dropped",
            "506 wasmer instance runtime error: early exit not supported",
            "511 wasmer instance runtime error: missing export",
            "512 wasmer instance runtime error: incompatible export type",
            "513 wasmer instance runtime error: export value not i64",
            "514 wasmer instance runtime error: global set failed",
            "521 wasmer instance runtime error: stack counter missing",
            "522 wasmer instance runtime error: stack counter type mismatch",
            "523 wasmer instance runtime error: stack counter not i64",
            "524 wasmer instance runtime error: stack counter set failed",
            "531 wasmer instance runtime error: memory bad bounds",
            "532 wasmer instance runtime error: memory bad bounds (lower)",
            "533 wasmer instance runtime error: memory bad bounds (upper)",
            "534 wasmer instance runtime error: memory negative length",
            "601 could not reset wasmer instance: config lock poisoned",
            "602 could not reset wasmer instance: config changed",
            "603 could not reset wasmer instance: reset failed",
            "701 could not cache wasmer instance: serialization failed",
        ];
        assert_eq!(shorts, expected);
        let mut by_message: BTreeMap<String, u32> = BTreeMap::new();
        for (error, code) in &cases {
            let short = error.short_message().to_string();
            assert!(short.len() <= MAX_SHORT_MESSAGE_LEN, "{short}");
            assert!(short.is_ascii(), "{short}");
            if let Some(previous) = by_message.insert(short.clone(), *code) {
                assert_eq!(previous, *code, "{short} is used by two codes");
            }
        }

        // no code stands for two different errors (a nested setup error has its setup code)
        let mut by_code: BTreeMap<u32, String> = BTreeMap::new();
        for (error, expected) in &cases {
            assert_eq!(error.code().as_u32(), *expected, "{error:?}");
            let kind = format!("{error:?}");
            let kind = kind
                .trim_start_matches("Setup(")
                .split(['(', ' '])
                .next()
                .unwrap()
                .trim_end_matches(')')
                .to_string();
            if let Some(previous) = by_code.insert(*expected, kind.clone()) {
                assert_eq!(previous, kind, "code {expected} is used twice");
            }
        }
    }
}
