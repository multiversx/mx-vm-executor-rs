# Executor errors

Every error that the executor reports to the VM through the C API. The VM can put this text in
consensus-visible output: the `ReturnMessage` of a failed deploy or call (and from there, a
callback's argument and its gas), or the `internalVMErrors` log. So the text is part of the
specification. A message must not change unless the VM has a flag that switches to the new text.

The definitions are in this directory, one file per operation. In each file, a test named
`messages_are_the_specified_ones` checks the exact legacy text of every variant.

## Messages

Every error has three texts (see `CodedError`, in `error_code.rs`):

| Message | Method | For | Rules |
|---|---|---|---|
| short | `short_message` | the VM, with `InstanceConfig::centralized_errors` | `<prefix>: <reason>`: the prefix names the operation (one per type), the reason the error (one per code; a refused value type adds its kind, from a fixed list). Fixed, lowercase ASCII, nothing from the contract or the libraries, at most `MAX_SHORT_MESSAGE_LEN` (127) bytes, so that it crosses the C API in a buffer of 128 bytes (`VM_EXEC_MESSAGE_BUFFER_LEN`). The test `codes_are_the_specified_ones` pins every one |
| long | `Display` | tooling (the framework, logs) | the short message, then the details: names, ids, the text of Wasmer or wasmparser. Free to change |
| legacy | `legacy_message` | the VM, without `centralized_errors` | the text of the released VM, frozen: a node replaying the blocks from before the flag needs it as it was. The column "Message" in the tables below |

The prefixes:

| Type | Prefix |
|---|---|
| `ExecutorInitError` | `could not init executor` |
| `InstanceCreationError`, and the `InstanceSetupError` in it | `could not create wasmer instance` |
| `InstanceFromCacheError`, and the `InstanceSetupError` in it | `could not load cached wasmer instance` |
| `InstanceRuntimeError` | `wasmer instance runtime error` |
| `InstanceResetError` | `could not reset wasmer instance` |
| `InstanceCacheError` | `could not cache wasmer instance` |

Every C API function that can fail writes its error in two places: the short message in the
`vm_exec_error_t` that the caller passes (a buffer of 128 bytes, which any short message fits),
and the legacy message as the last error of the thread (`vm_exec_last_error_message`). The host
reads one or the other, depending on `centralized_errors`; the last error is meant to go away with
the flag.

Every short message (a setup error, 3xx, has one per operation it is part of):

| Code | Short message |
|---|---|
| 101 | `could not init executor: vm hooks already set` |
| 102 | `could not init executor: config lock poisoned` |
| 201 | `could not create wasmer instance: empty code` |
| 202 | `could not create wasmer instance: not a wasm binary` |
| 203 | `could not create wasmer instance: invalid text format` |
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
| 231 | `could not create wasmer instance: compiler error` |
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
| `ForeignMessage` | `foreign_message.rs` | nested: text that this crate does not control |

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
`InstanceDropped` (505), `EarlyExitNotSupported` (506) and `Memory` (531-534). Their legacy
message is not frozen by a released VM; it is pinned all the same.

## Open and closed errors

A **closed** error has text that this crate defines completely: a fixed string, or a fixed string
plus numbers. An **open** error carries a `ForeignMessage`. Its text comes from a dependency
(Wasmer, wasmparser, the `wat` crate), from the operating system, or from the contract itself.
`is_closed()` on each type says which kind an error is.

The "Same on every node" column says whether two nodes that run the same transaction get the same
text. "Contract text" means that the contract's author chooses part of the message.

## `ExecutorInitError`

| Variant | Code | Message | Kind |
|---|---|---|---|
| `VMHooksAlreadySet` | 101 | `WasmerExecutor already set vmhooks, further configuration not allowed` | closed |
| `InstanceConfigWriteLock` | 102 | `Failed to acquire lock for setting instance config` | closed (the lock is poisoned) |

## `InstanceCreationError`

### Module checks before compilation (the prepass)

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `EmptyCode` | 201 | `contract code is empty` | closed. Only with `centralized_errors`, before any other check | yes |
| `NotBinaryWasm` | 202 | `contract code is not a binary WebAssembly module (magic and version 1 expected)` | closed | yes |
| `WatConversion` | 203 | `WebAssembly translation error: Error when converting wat: {message}` | **open**: text from the `wat` crate; contract text. Only possible when `disallow_text_format` is off | yes |
| `Malformed` | 204 | `malformed contract code: {message}` | **open**: wasmparser's `BinaryReaderError` (a description and a byte offset) | yes, for a given wasmparser version |
| `UnknownSection` | 205 | `malformed contract code: unknown section id {id}` | closed | yes |
| `ModuleLinkingSection` | 206 | `malformed contract code: module linking sections are not supported` | closed | yes |
| `StartFunctionNotAllowed` | 207 | `start function is not allowed in smart contracts` | closed | yes |
| `ValueTypeNotAllowed` | 208 | with `value_type_whitelist`, by kind: `reference types in function signatures are not allowed in smart contracts`, `v128 (SIMD) types are not allowed in smart contracts`, `float types are not allowed in smart contracts`, otherwise `value type is not allowed in smart contracts` | closed. `value_type_whitelist` allows `i32` and `i64` only; the kind (`ValueTypeKind`: float, v128, reference, multi-value block, other) is in the short message, e.g. `value type not allowed (float)` | yes |
| `NonFunctionImportNotAllowed` | 209 | `only function imports are allowed in smart contracts` | closed | yes |
| `TableElementTypeNotFuncref` | 210 | `table element type must be funcref` | closed | yes |
| `TableMaximumMissing` | 211 | `table must declare a maximum size` | closed | yes |
| `TableMinimumOverMaximum` | 212 | `table minimum exceeds its maximum` | closed | yes |
| `TableMaximumOverLimit` | 213 | `table maximum exceeds the allowed limit` | closed | yes |
| `MemoryMinimumOverMaximum` | 218 | `memory minimum exceeds its maximum` | closed. The validator refuses it too: only reached with `centralized_errors`, where the prepass runs first. Two memories get `MultipleMemories` (304), from the prepass | yes |
| `OperatorNotAllowed` | 214 | `WebAssembly translation error: Error in middleware metering_middleware: Unsupported operator: {operator}` | **open**: the `Debug` text of wasmparser's `Operator`, which includes the operator's immediate values from the contract | yes, for a given wasmparser version |
| `MemoryGrowLimitExceeded` | 215 | `WebAssembly translation error: Error in middleware MemoryGrowLimit: memory.grow limit exceeded` | closed | yes |
| `FunctionOverLimit` | 216 | `contract function is over the limits of the stack model: function {function}: {limit} {value} is over the limit of {max}` | closed | yes |
| `NoFrameWeights` | 217 | `no frame weights for the contract: stack limits cannot be applied ({message})` | **open**: a mix of our own text (with indexes from the contract), the `Debug` text of an `Operator`, and wasmparser errors | yes, for a given wasmparser version |

### Compilation

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `CompilationFailed` | 230 | `contract compilation failed` | closed: any compilation failure or panic, when `centralized_errors` is on | yes |
| `Compilation` | 231 | Wasmer's `CompileError`, when `centralized_errors` is off | **open**: text from the validator, a middleware or Singlepass | **no**: Singlepass compiles functions in parallel, so which error is reported depends on thread timing |

### The host

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `ContractNotAvailable` | 240 | `{message}`: the host has only a placeholder for the contract, e.g. `Contract MISSING:{path}` from `check_missing_wasm` | **open**: the host's text | not reached on nodes: only test hosts have placeholders |
| `NoExecutor` | 241 | `no executor: this context is not meant to run contracts` | closed: from `FailingExecutor`, which a host puts in a context that must not run contracts. A bug of the host | not reached on nodes |

### Shared steps

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `Setup` | 3xx | `{error}` (an `InstanceSetupError`, see below) | as the inner error | as the inner error |

## `InstanceFromCacheError`

The cache is local to each node, so whether any of these errors happens can differ between nodes,
even for the closed ones.

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `CacheHeaderMissing` | 401 | `cached module has no instance config header` | closed | **no**: the cache is local to each node |
| `CacheHeaderTruncated` | 402 | `cached module header is truncated` | closed | **no**: same reason |
| `CacheHeaderCorrupted` | 403 | `cached module header is corrupted` | closed | **no**: same reason |
| `CacheConfigMismatch` | 404 | `cached module was compiled under a different instance config` | closed | **no**: same reason |
| `CacheDeserialize` | 405 | Wasmer's `DeserializeError` | **open** | **no**: same reason |
| `CacheArtifactEmpty` | 406 | `cache artifact is empty` | closed: the host passed no bytes, a bug of the host. New traits only | **no**: same reason |
| `NoExecutor` | 407 | `no executor: this context is not meant to run contracts` | closed: from `FailingExecutor`, as 241 | not reached on nodes |
| `Setup` | 3xx | `{error}` (an `InstanceSetupError`, see below) | as the inner error | **no**: same reason |

## `InstanceSetupError`

The steps that `new_instance` and `new_instance_from_cache` share. The config is read first, before
anything else. The other steps run after the module is compiled or deserialized, in the order of
the table. The legacy text is reported as is, with no prefix.

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `InstanceConfigReadLock` | 301 | `failed to acquire lock for reading instance config` | closed (the lock is poisoned) | yes |
| `Instantiation` | 302 | Wasmer's `InstantiationError`, except the link errors of imports below | **open** | yes |
| `UnknownImport` | 307 | Wasmer's link error: `Error while importing "{module}"."{name}": unknown import. Expected {type}` | **open**; contract text: the import's module and field | yes |
| `IncompatibleImport` | 308 | Wasmer's link error: `Error while importing "{module}"."{name}": incompatible import type. Expected {type} but received {type}` | **open**; contract text: the import's module and field | yes |
| `Global` | 311-314 | `{error}` (a `GlobalAccessError`), when setting the initial points limit | as the inner error | yes |
| `NoMemory` | 303 | `no memory declared in smart contract` | closed | yes |
| `MultipleMemories` | 304 | `more than one memory declared in smart contract` | closed | yes |
| `MemoryTooLarge` | 305 | `memory size exceeds maximum allowed` | closed | yes |
| `InvalidExportName` | 306 | `invalid function (invalid name): {name}`, with NUL written as `\0` | **open**; contract text: the exported name itself | yes |

## `InstanceRuntimeError`

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `FunctionNotFound` | 501 | `function not found` | closed | yes |
| `CallFailed` | 502 | Wasmer's `RuntimeError`: `RuntimeError: {message}`, then one line per wasm frame, `    at {function} ({module}[{index}]:0x{offset})` | **open**; contract text: function and module names come from the contract's name section | **not guaranteed**: running out of native stack (`call stack exhausted`) or of memory (`Wasmer VM out of memory`) depends on the node, and the frame list is rebuilt from the native backtrace |
| `Global` | 511-514 | `{error}` (a `GlobalAccessError`): points, breakpoint value, memory | as the inner error | yes |
| `StackCounterReset` | 521-524 | `stack counter cannot be reset: {error}` (a `GlobalAccessError`), at the start of a call | as the inner error | yes |
| `UnknownBreakpointValue` | 503 | `unknown breakpoint` | closed | yes |
| `MemoryGrow` | 504 | Wasmer's `MemoryError`, for example `The memory could not grow: current size {} pages, requested increase: {} pages` | **open** | **no** for the `Region` case, which includes the OS error from the allocation |
| `Memory` | 531-534 | the Go VM's text, by `MemoryError`: `bad bounds` (531), `bad bounds (lower)` (532), `bad bounds (upper)` (533), `negative length` (534) | closed. New traits only: a hook's range outside the instance memory | yes |
| `InstanceDropped` | 505 | `instance was dropped` | closed. New traits only: a hook reached for an instance that no longer exists | yes |
| `EarlyExitNotSupported` | 506 | `early exit via breakpoint is only supported by the legacy Wasmer 2.2 backend` | closed. New traits only: the default of `InstanceState::handle_early_exit_legacy` | yes |

## `InstanceResetError`

After any of these errors, the instance must be dropped, and the host creates a new one.

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `InstanceConfigReadLock` | 601 | `failed to acquire lock for reading instance config` | closed (the lock is poisoned) | yes |
| `InstanceConfigChanged` | 602 | `instance config changed since the instance was created` | closed | yes |
| `Failed` | 603 | the error of the Wasmer fork's `Instance::reset`: an OS error from a memory region, the reason a memory is invalid, a trap code's text, `unexpected memory error` or `unexpected trap` | **open** | **no** when it carries an OS error |

## `InstanceCacheError`

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `Serialize` | 701 | Wasmer's `SerializeError` | **open**; cannot happen in practice | yes |

## `GlobalAccessError`

The executor's own middlewares create these globals, so in practice these errors cannot happen.

| Variant | Code | Message | Kind |
|---|---|---|---|
| `Missing` | +1 | `Missing export {name}` | closed |
| `IncompatibleType` | +2 | `Incompatible Export Type` | closed |
| `NotI64` | +3 | `Value is not of Wasm type i64` | closed |
| `Set` | +4 | the message of the `RuntimeError` from Wasmer's `Global::set` | **open**; the same on every node |

## Messages that more than one variant can produce

Each operation returns its own type, so the VM always knows which operation failed. Within a
single operation, these variants can produce the same text:

- **`OperatorNotAllowed` and `MemoryGrowLimitExceeded` versus `Compilation`**, in
  `InstanceCreationError`. The metering and memory-grow middlewares still run during compilation,
  as a backstop, and return the same text that the prepass uses. When `centralized_errors` is
  off, a middleware error comes back as `Compilation` with identical text. The prepass rejects these
  modules first, so in practice only the prepass variant is reached. When `centralized_errors` is
  on, the middleware error becomes `CompilationFailed` instead.
- **`Malformed` versus `UnknownSection` and `ModuleLinkingSection`.** All three start with
  `malformed contract code: `. `Malformed` continues with wasmparser's text, which is not guaranteed
  to differ from our own.
- **The open variants with no prefix.** `Compilation`, `ContractNotAvailable`,
  `CacheDeserialize`, `Instantiation`, `GlobalAccessError::Set`, `CallFailed`, `MemoryGrow`,
  `InstanceResetError::Failed` and `InstanceCacheError::Serialize` print the foreign text alone. In practice Wasmer's texts differ
  from each other and from ours, but nothing guarantees it.

The same text also appears in two types: `InstanceConfigReadLock` is in both `InstanceSetupError`
and `InstanceResetError`, and `Global` is in both `InstanceSetupError` and `InstanceRuntimeError`.
These are the same failure in two different operations.

## Not yet in these types

The C API (`c-api`) still writes some messages as string literals instead of using these types:

- the null-pointer errors (`executor ptr is null`, and others like it);
- the errors from converting the instance config;
- `invalid WAT input`;
- `check_signatures`;
- the panic message, `panic: {payload}`, which is open: the payload can come from Wasmer.
