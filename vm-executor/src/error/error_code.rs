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
//! the range of that error, at [`GlobalAccessError::code_offset`](super::GlobalAccessError::code_offset).

/// The numeric code of an error.
pub type ErrorCode = u32;

/// An error of the executor, with its numeric code.
pub trait CodedError: std::error::Error {
    /// The code of the error: see the module documentation.
    fn code(&self) -> ErrorCode;
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        ExecutorInitError, ForeignMessage, FunctionLimit, GlobalAccessError, InstanceCacheError,
        InstanceCreationError, InstanceFromCacheError, InstanceResetError, InstanceRuntimeError,
        InstanceSetupError,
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
        let cases: Vec<(Box<dyn CodedError>, ErrorCode)> = vec![
            (Box::new(ExecutorInitError::VMHooksAlreadySet), 101),
            (Box::new(ExecutorInitError::InstanceConfigWriteLock), 102),
            (Box::new(C::NotBinaryWasm), 201),
            (Box::new(C::WatConversion(foreign())), 202),
            (Box::new(C::Malformed(foreign())), 203),
            (Box::new(C::UnknownSection { id: 1 }), 204),
            (Box::new(C::ModuleLinkingSection), 205),
            (Box::new(C::StartFunctionNotAllowed), 206),
            (Box::new(C::RefTypesNotAllowed), 207),
            (Box::new(C::V128NotAllowed), 208),
            (Box::new(C::FloatNotAllowed), 209),
            (Box::new(C::NonFunctionImportNotAllowed), 210),
            (Box::new(C::TableElementTypeNotFuncref), 211),
            (Box::new(C::TableMaximumMissing), 212),
            (Box::new(C::TableMinimumOverMaximum), 213),
            (Box::new(C::TableMaximumOverLimit), 214),
            (
                Box::new(C::OperatorNotAllowed {
                    operator: foreign(),
                }),
                215,
            ),
            (Box::new(C::MemoryGrowLimitExceeded), 216),
            (
                Box::new(C::FunctionOverLimit {
                    function: 0,
                    limit: FunctionLimit::FrameWeight,
                    value: 2,
                    max: 1,
                }),
                217,
            ),
            (Box::new(C::NoFrameWeights(foreign())), 218),
            (Box::new(C::CompilationFailed), 230),
            (Box::new(C::Compilation(foreign())), 231),
            (Box::new(C::Setup(S::NoMemory)), 303),
            (Box::new(S::InstanceConfigReadLock), 301),
            (Box::new(S::Instantiation(foreign())), 302),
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
            (
                Box::new(InstanceFromCacheError::Setup(S::Instantiation(foreign()))),
                302,
            ),
            (Box::new(R::FunctionNotFound), 501),
            (Box::new(R::CallFailed(foreign())), 502),
            (Box::new(R::UnknownBreakpointValue), 503),
            (Box::new(R::MemoryGrow(foreign())), 504),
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
            (Box::new(InstanceResetError::InstanceConfigReadLock), 601),
            (Box::new(InstanceResetError::InstanceConfigChanged), 602),
            (Box::new(InstanceResetError::Failed(foreign())), 603),
            (Box::new(InstanceCacheError::Serialize(foreign())), 701),
        ];

        // no code stands for two different errors (a nested setup error has its setup code)
        let mut by_code: BTreeMap<ErrorCode, String> = BTreeMap::new();
        for (error, expected) in &cases {
            assert_eq!(error.code(), *expected, "{error:?}");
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
