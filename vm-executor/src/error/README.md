# Executor errors

Every error that the executor reports to the VM. Each has a numeric code and two texts:

| Message | Method | For | Rules |
|---|---|---|---|
| short | `short_message` | the VM, which can put it in consensus-visible output: the `ReturnMessage` of a failed deploy or call (and from there, a callback's argument and its gas), or the `internalVMErrors` log | `<prefix>: <reason>`: the prefix names the operation (one per type), the reason the error (one per code; a refused value type adds its kind, from a fixed list). Fixed, lowercase ASCII, nothing from the contract or the libraries, at most `MAX_SHORT_MESSAGE_LEN` (127) bytes, so that it crosses the C API in a buffer of 128 bytes (`VM_EXEC_MESSAGE_BUFFER_LEN`). Part of the specification: it must not change unless the VM has a flag that switches to the new text. The test `codes_are_the_specified_ones` (in `error_code.rs`) pins every one |
| long | `Display` | tooling and logs (the framework, the node's logs) | the short message, then the details, if any: names, ids, limits, the text of Wasmer or wasmparser (a `ForeignMessage`). Free to change |

The definitions are in this directory, one file per operation.

The prefixes:

| Type | Prefix |
|---|---|
| `ExecutorInitError` | `could not init executor` |
| `InstanceCreationError`, and the `InstanceSetupError` in it | `could not create wasmer instance` |
| `InstanceFromCacheError`, and the `InstanceSetupError` in it | `could not load cached wasmer instance` |
| `InstanceRuntimeError` | `wasmer instance runtime error` |
| `InstanceResetError` | `could not reset wasmer instance` |
| `InstanceCacheError` | `could not cache wasmer instance` |

Every C API function that can fail returns the code, and writes the error in two places: the short
message in the `vm_exec_error_t` that the caller passes (a buffer of 128 bytes, which any short
message fits), and the long message as the last error of the thread (`vm_exec_last_error_message`).

Every short message (a setup error, 3xx, has one per operation it is part of):

| Code | Short message |
|---|---|
| 101 | `could not init executor: vm hooks already set` |
| 102 | `could not init executor: config lock poisoned` |
| 201 | `could not create wasmer instance: empty code` |
| 202 | `could not create wasmer instance: not a wasm binary` |
| 203 | retired: no error has it any more (text is refused as 202) |
| 204 | `could not create wasmer instance: malformed code` |
| 205 | `could not create wasmer instance: unknown section` |
| 206 | `could not create wasmer instance: module linking not allowed` |
| 207 | `could not create wasmer instance: start function not allowed` |
| 208 | `could not create wasmer instance: value type not allowed (<kind>)`, with the kind `float`, `v128`, `reference`, `multi-value block` or `other` |
| 209 | `could not create wasmer instance: non-function import not allowed` |
| 210 | `could not create wasmer instance: invalid table element type` |
| 211 | `could not create wasmer instance: table maximum missing` |
| 212 | `could not create wasmer instance: table minimum over maximum` |
| 213 | `could not create wasmer instance: table maximum over limit` |
| 214 | `could not create wasmer instance: opcode not allowed` |
| 215 | `could not create wasmer instance: too many memory grow instructions` |
| 216 | `could not create wasmer instance: function over stack limits` |
| 217 | `could not create wasmer instance: stack model not applicable` |
| 218 | `could not create wasmer instance: memory minimum over maximum` |
| 230 | `could not create wasmer instance: compilation failed` |
| 231 | retired: no error has it any more (every compilation failure is 230) |
| 240 | `could not create wasmer instance: contract not available` |
| 241 | `could not create wasmer instance: no executor` |
| 303 | `could not create wasmer instance: no memory` |
| 301 | `could not create wasmer instance: config lock poisoned` |
| 302 | `could not create wasmer instance: instantiation failed` |
| 307 | `could not create wasmer instance: unknown import` |
| 308 | `could not create wasmer instance: import signature mismatch` |
| 304 | `could not create wasmer instance: multiple memories` |
| 305 | `could not create wasmer instance: memory too large` |
| 306 | `could not create wasmer instance: invalid export name` |
| 311 | `could not create wasmer instance: missing export` |
| 312 | `could not create wasmer instance: incompatible export type` |
| 313 | `could not create wasmer instance: export value not i64` |
| 314 | `could not create wasmer instance: global set failed` |
| 401 | `could not load cached wasmer instance: cache header missing` |
| 402 | `could not load cached wasmer instance: cache header truncated` |
| 403 | `could not load cached wasmer instance: cache header corrupted` |
| 404 | `could not load cached wasmer instance: cache config mismatch` |
| 405 | `could not load cached wasmer instance: deserialization failed` |
| 406 | `could not load cached wasmer instance: cache artifact empty` |
| 407 | `could not load cached wasmer instance: no executor` |
| 302 | `could not load cached wasmer instance: instantiation failed` |
| 501 | `wasmer instance runtime error: function not found` |
| 502 | `wasmer instance runtime error: call failed` |
| 503 | `wasmer instance runtime error: unknown breakpoint` |
| 504 | `wasmer instance runtime error: memory grow failed` |
| 505 | `wasmer instance runtime error: instance dropped` |
| 506 | `wasmer instance runtime error: early exit not supported` |
| 511 | `wasmer instance runtime error: missing export` |
| 512 | `wasmer instance runtime error: incompatible export type` |
| 513 | `wasmer instance runtime error: export value not i64` |
| 514 | `wasmer instance runtime error: global set failed` |
| 521 | `wasmer instance runtime error: stack counter missing` |
| 522 | `wasmer instance runtime error: stack counter type mismatch` |
| 523 | `wasmer instance runtime error: stack counter not i64` |
| 524 | `wasmer instance runtime error: stack counter set failed` |
| 531 | `wasmer instance runtime error: memory bad bounds` |
| 532 | `wasmer instance runtime error: memory bad bounds (lower)` |
| 533 | `wasmer instance runtime error: memory bad bounds (upper)` |
| 534 | `wasmer instance runtime error: memory negative length` |
| 601 | `could not reset wasmer instance: config lock poisoned` |
| 602 | `could not reset wasmer instance: config changed` |
| 603 | `could not reset wasmer instance: reset failed` |
| 701 | `could not cache wasmer instance: serialization failed` |

| Type | File | Returned by |
|---|---|---|
| `ExecutorInitError` | `executor_init_error.rs` | `ExecutorService::new_executor`, `ExecutorLegacy::set_vm_hooks_ptr`, `ExecutorLegacy::set_instance_config`, `ExecutorFactory::new_executor` |
| `InstanceCreationError` | `instance_creation_error.rs` | `ExecutorLegacy::new_instance`, `Executor::new_instance` |
| `InstanceFromCacheError` | `instance_from_cache_error.rs` | `ExecutorLegacy::new_instance_from_cache`, `Executor::new_instance_from_cache` |
| `InstanceSetupError` | `instance_setup_error.rs` | nested in both of the above: the steps they share (reading the config, instantiation, checks on the instance) |
| `InstanceRuntimeError` | `instance_runtime_error.rs` | every fallible method of `InstanceLegacy` except `reset` and `cache`; in the new traits, `Instance::get_points_used` and `set_points_used`, `InstanceCallResult::RuntimeError`, and every method of `InstanceState` |
| `InstanceResetError` | `instance_reset_error.rs` | `InstanceLegacy::reset`, `Instance::reset` |
| `InstanceCacheError` | `instance_cache_error.rs` | `InstanceLegacy::cache`, `Instance::cache` |
| `GlobalAccessError` | `global_access_error.rs` | nested in the other errors: access to the middlewares' globals and to the memory |
| `ForeignMessage` | `foreign_message.rs` | nested: text that this crate does not control, in the details of a long message only |

## Codes

Every error has a numeric code, which the C API returns instead of a plain failure, so that the
host can tell the errors apart without reading their text. The codes are part of the interface:
a code is never reused for another error. One range of 100 per type (see `error_code.rs`, whose
test pins every code):

| Range | Type |
|---|---|
| 1, 2, 3 | the C API itself: success, an error of the C API (a null pointer, an invalid argument), a panic |
| 1xx | `ExecutorInitError` |
| 2xx | `InstanceCreationError` |
| 3xx | `InstanceSetupError`, in a creation from wasm or from the cache |
| 4xx | `InstanceFromCacheError` |
| 5xx | `InstanceRuntimeError` |
| 6xx | `InstanceResetError` |
| 7xx | `InstanceCacheError` |

A `GlobalAccessError` takes a range of 10 in the range of the error that contains it: 311-314 in
`InstanceSetupError::Global`, 511-514 in `InstanceRuntimeError::Global`, 521-524 in
`InstanceRuntimeError::StackCounterReset`. A `MemoryError` takes 531-534, in
`InstanceRuntimeError::Memory`.

Some variants are only reached through the new traits (`Executor`, `Instance`, `InstanceState`),
never through the C API: `ContractNotAvailable` (240), `NoExecutor` (241 and 407), `CacheArtifactEmpty` (406),
`InstanceDropped` (505), `EarlyExitNotSupported` (506) and `Memory` (531-534).

Retired codes are kept in `ErrorCode`, so that the C header does not change and the numbers are
never reused: 203 (text contracts, now refused as 202) and 231 (the compiler's own error, now
always 230).

## The variants

The "Details" column is what the long message adds after the short message.

## `ExecutorInitError`

| Variant | Code | Details | When |
|---|---|---|---|
| `VMHooksAlreadySet` | 101 | | the VM hooks were already set |
| `InstanceConfigWriteLock` | 102 | | the lock of the instance config is poisoned |

## `InstanceCreationError`

### Module checks before compilation (the prepass)

The prepass reads the raw bytes before anything else does, and refuses at the first failed check,
in the order of the sections (see `wasmer_module_prepass.rs`).

| Variant | Code | Details | When |
|---|---|---|---|
| `EmptyCode` | 201 | | the code is empty: checked first |
| `NotBinaryWasm` | 202 | | the code does not start with the binary magic and version 1 (text included) |
| `Malformed` | 204 | wasmparser's `BinaryReaderError`: a description and a byte offset | a section or entry that cannot be parsed |
| `UnknownSection` | 205 | `id {id}` | a section id the prepass does not know |
| `ModuleLinkingSection` | 206 | | a module linking section |
| `StartFunctionNotAllowed` | 207 | | a start function |
| `ValueTypeNotAllowed` | 208 | | a value type other than `i32` and `i64`, or a block with a function type; the kind (`ValueTypeKind`: float, v128, reference, multi-value block, other) is in the short message, e.g. `value type not allowed (float)` |
| `NonFunctionImportNotAllowed` | 209 | | an import other than a function |
| `TableElementTypeNotFuncref` | 210 | | a table of another element type than `funcref` |
| `TableMaximumMissing` | 211 | | a table without a maximum |
| `TableMinimumOverMaximum` | 212 | | a table whose minimum is over its maximum |
| `TableMaximumOverLimit` | 213 | | a table whose maximum is over `MAX_TABLE_ELEMENTS` |
| `MemoryMinimumOverMaximum` | 218 | | a memory whose minimum is over its maximum. Two memories get `MultipleMemories` (304), from the prepass |
| `OperatorNotAllowed` | 214 | the `Debug` text of wasmparser's `Operator`: its name and immediates | an operator that is not in the opcode version |
| `MemoryGrowLimitExceeded` | 215 | | more than `MAX_MEMORY_GROW_INSTRUCTIONS` `memory.grow` |
| `FunctionOverLimit` | 216 | `function {function}: {limit} {value} is over the limit of {max}` | a function over a limit of the stack model |
| `NoFrameWeights` | 217 | a `StackModelError::Malformed`: our own text (with indexes from the contract), the `Debug` text of an `Operator`, or a wasmparser error | the stack model cannot weigh the functions |

### Compilation

| Variant | Code | Details | When |
|---|---|---|---|
| `CompilationFailed` | 230 | | any compilation failure or panic: the validator, a middleware, Singlepass. The compiler's own error is only logged: Singlepass compiles functions in parallel, so which error it reports depends on thread timing |

The validator of the wasmparser fork enforces most of the limits of `contract_limits.rs` (counts
of functions, types, globals, data segments, ...): a module over one of them is `CompilationFailed`.

### The host

| Variant | Code | Details | When |
|---|---|---|---|
| `ContractNotAvailable` | 240 | the host's text, e.g. `Contract MISSING:{path}` from `check_missing_wasm` | the host has only a placeholder for the contract. Not reached on nodes |
| `NoExecutor` | 241 | | the host put a `NoExecutor` in a context that must not run contracts: a bug of the host. Not reached on nodes |

### Shared steps

| Variant | Code | Details | When |
|---|---|---|---|
| `Setup` | 3xx | those of the `InstanceSetupError` | see below |

## `InstanceFromCacheError`

The cache is local to each node, so whether any of these errors happens can differ between nodes.

| Variant | Code | Details | When |
|---|---|---|---|
| `CacheHeaderMissing` | 401 | | the cached module has no instance config header |
| `CacheHeaderTruncated` | 402 | | the header is truncated |
| `CacheHeaderCorrupted` | 403 | | the header is corrupted |
| `CacheConfigMismatch` | 404 | | the module was compiled under another instance config |
| `CacheDeserialize` | 405 | Wasmer's `DeserializeError` | deserialization failed |
| `CacheArtifactEmpty` | 406 | | the host passed no bytes, a bug of the host. New traits only |
| `NoExecutor` | 407 | | as 241 |
| `Setup` | 3xx | those of the `InstanceSetupError` | see below |

## `InstanceSetupError`

The steps that `new_instance` and `new_instance_from_cache` share. The config is read first, before
anything else. The other steps run after the module is compiled or deserialized, in the order of
the table.

| Variant | Code | Details | When |
|---|---|---|---|
| `InstanceConfigReadLock` | 301 | | the lock of the instance config is poisoned |
| `Instantiation` | 302 | Wasmer's `InstantiationError` | instantiation failed, other than for the imports below |
| `UnknownImport` | 307 | Wasmer's link error: `Error while importing "{module}"."{name}": unknown import. Expected {type}` | an import that the import object does not have |
| `IncompatibleImport` | 308 | Wasmer's link error: `Error while importing "{module}"."{name}": incompatible import type. Expected {type} but received {type}` | an import of the import object, with another type |
| `Global` | 311-314 | those of the `GlobalAccessError` | setting the initial points limit |
| `NoMemory` | 303 | | the contract has no memory |
| `MultipleMemories` | 304 | | the contract has more than one memory |
| `MemoryTooLarge` | 305 | | the memory is larger than allowed |
| `InvalidExportName` | 306 | the name, with NUL written as `\0` | an exported function name that is not allowed |

## `InstanceRuntimeError`

| Variant | Code | Details | When |
|---|---|---|---|
| `FunctionNotFound` | 501 | | no exported function of that name |
| `CallFailed` | 502 | Wasmer's `RuntimeError`: `RuntimeError: {message}`, then one line per wasm frame, `    at {function} ({module}[{index}]:0x{offset})` | the call trapped, or a hook failed, other than through a breakpoint |
| `Global` | 511-514 | those of the `GlobalAccessError` | points, breakpoint value, memory |
| `StackCounterReset` | 521-524 | those of the `GlobalAccessError` | resetting the stack counter, at the start of a call |
| `UnknownBreakpointValue` | 503 | | the breakpoint global holds an unknown value |
| `MemoryGrow` | 504 | Wasmer's `MemoryError`, e.g. `The memory could not grow: current size {} pages, requested increase: {} pages` | the memory could not grow |
| `Memory` | 531-534 | | a hook's range outside the instance memory, by `MemoryError`. New traits only |
| `InstanceDropped` | 505 | | a hook reached for an instance that no longer exists. New traits only |
| `EarlyExitNotSupported` | 506 | | the default of `InstanceState::handle_early_exit_legacy`. New traits only |

## `InstanceResetError`

After any of these errors, the instance must be dropped, and the host creates a new one.

| Variant | Code | Details | When |
|---|---|---|---|
| `InstanceConfigReadLock` | 601 | | the lock of the instance config is poisoned |
| `InstanceConfigChanged` | 602 | | the executor's config changed since the instance was created |
| `Failed` | 603 | the error of the Wasmer fork's `Instance::reset`: an OS error from a memory region, the reason a memory is invalid, a trap code's text, `unexpected memory error` or `unexpected trap` | the reset failed |

## `InstanceCacheError`

| Variant | Code | Details | When |
|---|---|---|---|
| `Serialize` | 701 | Wasmer's `SerializeError` | cannot happen in practice |

## `GlobalAccessError`

The executor's own middlewares create these globals, so in practice these errors cannot happen.

| Variant | Code | Details |
|---|---|---|
| `Missing` | +1 | the name of the export |
| `IncompatibleType` | +2 | |
| `NotI64` | +3 | |
| `Set` | +4 | the message of the `RuntimeError` from Wasmer's `Global::set` |

## Not yet in these types

The C API (`c-api`) still writes some errors of its own, with the code `VM_EXEC_ERROR` (2) and the
short message `executor C API error: invalid argument`, and its own text as the last error:

- the null-pointer errors (`executor ptr is null`, and others like it);
- the errors from converting the instance config;
- `invalid WAT input`;
- `check_signatures`.

A panic is contained at the C API boundary: `VM_EXEC_PANIC` (3), the short message
`executor C API error: panic`, and `panic: {payload}` as the last error.
