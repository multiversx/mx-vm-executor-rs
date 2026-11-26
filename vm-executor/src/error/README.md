# Executor errors

Every error that the executor reports to the VM through the C API. The VM can put this text in
consensus-visible output: the `ReturnMessage` of a failed deploy or call (and from there, a
callback's argument and its gas), or the `internalVMErrors` log. So the text is part of the
specification. A message must not change unless the VM has a flag that switches to the new text.

The definitions are in this directory, one file per operation. In each file, a test named
`messages_are_the_specified_ones` checks the exact text of every variant.

| Type | File | Returned by |
|---|---|---|
| `ExecutorInitError` | `executor_init_error.rs` | `ExecutorService::new_executor`, `ExecutorLegacy::set_vm_hooks_ptr`, `ExecutorLegacy::set_instance_config` |
| `InstanceCreationError` | `instance_creation_error.rs` | `ExecutorLegacy::new_instance` |
| `InstanceFromCacheError` | `instance_from_cache_error.rs` | `ExecutorLegacy::new_instance_from_cache` |
| `InstanceSetupError` | `instance_setup_error.rs` | nested in both of the above: the steps they share (reading the config, instantiation, checks on the instance) |
| `InstanceRuntimeError` | `instance_runtime_error.rs` | every fallible method of `InstanceLegacy` except `reset` and `cache` |
| `InstanceResetError` | `instance_reset_error.rs` | `InstanceLegacy::reset` |
| `InstanceCacheError` | `instance_cache_error.rs` | `InstanceLegacy::cache` |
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
`InstanceRuntimeError::StackCounterReset`.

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
| `NotBinaryWasm` | 201 | `contract code is not a binary WebAssembly module (magic and version 1 expected)` | closed | yes |
| `WatConversion` | 202 | `WebAssembly translation error: Error when converting wat: {message}` | **open**: text from the `wat` crate; contract text. Only possible when `disallow_text_format` is off | yes |
| `Malformed` | 203 | `malformed contract code: {message}` | **open**: wasmparser's `BinaryReaderError` (a description and a byte offset) | yes, for a given wasmparser version |
| `UnknownSection` | 204 | `malformed contract code: unknown section id {id}` | closed | yes |
| `ModuleLinkingSection` | 205 | `malformed contract code: module linking sections are not supported` | closed | yes |
| `StartFunctionNotAllowed` | 206 | `start function is not allowed in smart contracts` | closed | yes |
| `RefTypesNotAllowed` | 207 | `reference types in function signatures are not allowed in smart contracts` | closed | yes |
| `V128NotAllowed` | 208 | `v128 (SIMD) types are not allowed in smart contracts` | closed | yes |
| `FloatNotAllowed` | 209 | `float types are not allowed in smart contracts` | closed | yes |
| `NonFunctionImportNotAllowed` | 210 | `only function imports are allowed in smart contracts` | closed | yes |
| `TableElementTypeNotFuncref` | 211 | `table element type must be funcref` | closed | yes |
| `TableMaximumMissing` | 212 | `table must declare a maximum size` | closed | yes |
| `TableMinimumOverMaximum` | 213 | `table minimum exceeds its maximum` | closed | yes |
| `TableMaximumOverLimit` | 214 | `table maximum exceeds the allowed limit` | closed | yes |
| `OperatorNotAllowed` | 215 | `WebAssembly translation error: Error in middleware metering_middleware: Unsupported operator: {operator}` | **open**: the `Debug` text of wasmparser's `Operator`, which includes the operator's immediate values from the contract | yes, for a given wasmparser version |
| `MemoryGrowLimitExceeded` | 216 | `WebAssembly translation error: Error in middleware MemoryGrowLimit: memory.grow limit exceeded` | closed | yes |
| `FunctionOverLimit` | 217 | `contract function is over the limits of the stack model: function {function}: {limit} {value} is over the limit of {max}` | closed | yes |
| `NoFrameWeights` | 218 | `no frame weights for the contract: stack limits cannot be applied ({message})` | **open**: a mix of our own text (with indexes from the contract), the `Debug` text of an `Operator`, and wasmparser errors | yes, for a given wasmparser version |

### Compilation

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `CompilationFailed` | 230 | `contract compilation failed` | closed: any compilation failure or panic, when `uniform_compile_error` is on | yes |
| `Compilation` | 231 | Wasmer's `CompileError`, when `uniform_compile_error` is off | **open**: text from the validator, a middleware or Singlepass | **no**: Singlepass compiles functions in parallel, so which error is reported depends on thread timing |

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
| `Setup` | 3xx | `{error}` (an `InstanceSetupError`, see below) | as the inner error | **no**: same reason |

## `InstanceSetupError`

The steps that `new_instance` and `new_instance_from_cache` share. The config is read first, before
anything else. The other steps run after the module is compiled or deserialized, in the order of
the table. The text is reported as is, with no prefix.

| Variant | Code | Message | Kind | Same on every node |
|---|---|---|---|---|
| `InstanceConfigReadLock` | 301 | `failed to acquire lock for reading instance config` | closed (the lock is poisoned) | yes |
| `Instantiation` | 302 | Wasmer's `InstantiationError` | **open**; contract text: a link error names the import's module and field (`Error while importing "{module}"."{name}": ...`) | yes |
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
  as a backstop, and return the same text that the prepass uses. When `uniform_compile_error` is
  off, a middleware error comes back as `Compilation` with identical text. The prepass rejects these
  modules first, so in practice only the prepass variant is reached. When `uniform_compile_error` is
  on, the middleware error becomes `CompilationFailed` instead.
- **`Malformed` versus `UnknownSection` and `ModuleLinkingSection`.** All three start with
  `malformed contract code: `. `Malformed` continues with wasmparser's text, which is not guaranteed
  to differ from our own.
- **The open variants with no prefix.** `Compilation`, `CacheDeserialize`, `Instantiation`,
  `GlobalAccessError::Set`, `CallFailed`, `MemoryGrow`, `InstanceResetError::Failed` and
  `InstanceCacheError::Serialize` print the foreign text alone. In practice Wasmer's texts differ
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
