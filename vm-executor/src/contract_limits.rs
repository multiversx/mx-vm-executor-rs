//! Limits on what a smart contract may declare.
//!
//! They are protocol rules, the same for every executor implementation; each executor enforces
//! them in its own way. Most are enforced by the validator of the wasmparser fork that wasmer
//! uses (`multiversx/wasm-tools`, `crates/wasmparser/src/limits.rs`, private there); they are
//! written down here so that the protocol does not depend on a dependency's constants. The tests
//! of the wasmer executor (`contract_limits_test.rs`, `table_declaration_test.rs`,
//! `memory_test.rs`) check each one at the limit and one above it, so they fail if the fork's
//! values ever change.
//!
//! Not limited by count: imports and exports. The fork's `MAX_WASM_IMPORTS` / `MAX_WASM_EXPORTS`
//! only apply to module-linking types (disabled). Imports are bounded anyway, since only function
//! imports are allowed ([`MAX_FUNCTIONS`]); exports are bounded only by the size of the module.

/// The largest memory, in WebAssembly pages (64 KiB), that a contract may declare: its maximum,
/// or its minimum when it declares no maximum. Enforced by the executor at instantiation (the
/// fork's own cap, 1000 pages, is never reached).
pub const MAX_MEMORY_PAGES: u32 = 20;

/// Memories a contract may declare (fork: `MAX_WASM_MEMORIES`). The executor also requires
/// exactly one exported memory.
pub const MAX_MEMORIES: u32 = 1;

/// Tables a contract may declare, imported tables included (fork: `MAX_WASM_TABLES`).
pub const MAX_TABLES: u32 = 1;

/// The largest maximum size, in elements, that a table may declare (the Go VM's
/// `maxAllowedTableElements`, enforced by the executor's prepass). The fork caps the minimum
/// at the same value (`MAX_WASM_TABLE_ENTRIES`).
pub const MAX_TABLE_ELEMENTS: u32 = 10_000;

/// Items in one element segment (fork: `MAX_WASM_TABLE_ENTRIES`).
pub const MAX_ELEMENT_SEGMENT_ITEMS: u32 = 10_000;

/// Functions, imported and defined together (fork: `MAX_WASM_FUNCTIONS`).
pub const MAX_FUNCTIONS: u32 = 10_000;

/// Entries of the type section (fork: `MAX_WASM_TYPES`).
pub const MAX_TYPES: u32 = 10_000;

/// Globals, imported and defined together (fork: `MAX_WASM_GLOBALS`). Globals added by the
/// executor's middlewares are not counted.
pub const MAX_GLOBALS: u32 = 4_000;

/// Data segments (fork: `MAX_WASM_DATA_SEGMENTS`).
pub const MAX_DATA_SEGMENTS: u32 = 10_000;

/// Parameters of a function type (fork: `MAX_WASM_FUNCTION_PARAMS`).
pub const MAX_FUNCTION_PARAMS: u32 = 100;

/// Results of a function type. Singlepass does not compile multi-value functions ("returns
/// multiple values"), so the fork's `MAX_WASM_FUNCTION_RETURNS` (100) is never reached.
pub const MAX_FUNCTION_RESULTS: u32 = 1;

/// Locals of a function, parameters included (fork: `MAX_WASM_FUNCTION_LOCALS`; the metering
/// middleware enforces it too).
pub const MAX_FUNCTION_LOCALS: u32 = 4_000;

/// Targets of one `br_table`, default excluded (fork: `MAX_WASM_FUNCTION_SIZE`, used only for
/// this; there is no limit on the size of a function body).
pub const MAX_BR_TABLE_TARGETS: u32 = 128 * 1024;

/// `memory.grow` instructions in a module, counted at compile time by the opcode control
/// middleware ("memory.grow limit exceeded"). How many may run, and by how many pages each, is set
/// by the gas schedule (`max_memory_grow`, `max_memory_grow_delta` in the compilation options).
pub const MAX_MEMORY_GROW_INSTRUCTIONS: usize = 100;

/// Bytes of a name: import module and field, export, custom section (fork:
/// `MAX_WASM_STRING_SIZE`).
pub const MAX_NAME_BYTES: u32 = 100_000;
