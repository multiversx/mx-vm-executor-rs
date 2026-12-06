//! The prepass: one pass over the raw bytes of a module, before it is compiled, that refuses what
//! must never reach the compiler and learns what the compiler's middlewares need.
//!
//! It reads the module with the wasmparser that the compiler uses, once, and does all of this:
//!
//! * the **binary format**: the bytes must start with the wasm magic and version 1. Anything
//!   else is refused before it is parsed. WebAssembly text never gets here: [`binary_module`]
//!   runs first, and either refuses it (`InstanceConfig::disallow_text_format`) or assembles it,
//!   as Wasmer's `Module::new` used to. The compiler is called with `Module::from_binary` on the
//!   same bytes, which never converts anything, so the bytes compiled are always the bytes
//!   checked here.
//! * **fail closed**: every section and entry that the checks below read must parse. Bytes that
//!   cannot be parsed are refused here ("malformed contract code: ..."), never left to a later
//!   stage, so that no check is skipped because the parser stopped early. Without
//!   `InstanceConfig::centralized_errors` (the legacy behaviour), the validator of the compiler has
//!   already read the whole module, with the same parser, and refused what it cannot parse, with
//!   its own error: the prepass then only sees modules that parse.
//! * the **opcode whitelist**: every operator of every function body must have a cost in the
//!   opcode version of the instance config. The metering middleware applies the same rule while
//!   compiling, but by then the validator has already run, so the error depended on the
//!   validator's features (e.g. "tail calls support is not enabled"), and Singlepass had already
//!   started to generate code, where some inputs panic. Checking first gives one error for every
//!   forbidden opcode, whatever the compiler thinks of it, and keeps such opcodes away from
//!   Singlepass. The error is the same one that the middleware raises.
//! * the **start function** (section id 8), when `InstanceConfig::disallow_start_function` is
//!   set. The engine runs it as part of instantiation, so it must never get that far. Found
//!   here, it also saves compiling a module that is refused anyway.
//! * the **value types**, when `InstanceConfig::value_type_whitelist` is set: only `i32` and
//!   `i64`, wherever a value type can appear (function and import signatures, globals, locals,
//!   block results and typed `select`), and a block has no result or one of these, never a
//!   function type (multi-value). Everything else is refused, including types that a later
//!   wasmparser adds. One error, `ValueTypeNotAllowed`, whose kind tells which (a float, `v128`,
//!   a reference type, a multi-value block, or another type). These types have no use in a contract, and only
//!   expose the compiler to code it does not handle: Singlepass panics on reference-typed
//!   signatures (wasmer #5309) and on some `v128` declarations (an unused `v128` signature
//!   compiles on x86_64 but panics on arm64). SIMD is also turned off in the features of the
//!   engine, with the same flag.
//! * **imports other than functions** (table, memory, global), when
//!   `InstanceConfig::disallow_non_function_imports` is set. The import object only provides
//!   functions, so instantiation refuses them anyway ("unknown import"), which is what happens
//!   without the flag; this makes the rule explicit and refuses them before compiling.
//! * **table declarations**: always. The element type must be `funcref`, and a maximum must be
//!   declared, no smaller than the minimum and at most [`MAX_TABLE_ELEMENTS`]. The validator of the
//!   wasmparser fork already caps the number of tables (1) and the minimum (10_000); the maximum
//!   only matters if tables could grow, which the opcode whitelist forbids. These are the rules
//!   of the Go VM validator (`verifyTableSection`, `verifyImportSection`), which applies them on
//!   deploy and upgrade only.
//! * **memory declarations**: always. At most one memory, whose minimum is not over its maximum.
//!   The validator refuses both too (multi-memory is off), so without
//!   `InstanceConfig::centralized_errors`, where it runs first, these checks are never reached;
//!   with it, the prepass gives them errors of their own instead of the fixed error of a failed
//!   compilation. Two memories get the error of the same check on the instance
//!   (`InstanceSetupError::MultipleMemories`), found earlier.
//!
//! * the **function limits** of the stack model (`FunctionLimits`), when the stack model is on:
//!   every function must be at most `max_frame_weight` heavy (so that no frame that can run,
//!   the entry function included, is larger than the budget), have at most `max_control_depth`
//!   blocks open at once, and hold at most `max_open_block_state` in its open blocks (Singlepass
//!   copies its machine state at every block and keeps the copy until the block ends, so this
//!   bounds the memory of the compilation). They are checked while the frame weights are computed,
//!   and the module is refused at the first function over a limit.
//!
//! * the **`memory.grow` count**: at most [`MAX_MEMORY_GROW_INSTRUCTIONS`] in the module, reachable
//!   or not. The opcode control middleware counts them too, but its counter is shared by the
//!   functions that Singlepass compiles in parallel, so which function crossed the limit, and so
//!   which error came back when another function failed too, depended on the threads. The error
//!   is the one the middleware raises ("memory.grow limit exceeded").
//!
//! What it learns is returned as a [`PrepassResult`]: for now the [`StackLimitPlan`], which says
//! whether the stack limit is off (`StackModelVersion::Unconstrained`), or on with the stack model
//! and the frame weight of every function of the module (see `wasmer_stack_frames`), computed in
//! the same pass. When the stack model is on and the weights cannot be computed (an operator
//! without a stack effect, an inconsistent module), the module is refused here, whatever the
//! number of functions it defines: a module is never compiled with the limit on and no weights.
//!
//! Only a cache miss pays for the prepass. Cached modules are not checked again: they have been
//! through the checks that were active when they were compiled, and the host must drop the cache
//! when the settings change.
//!
//! Sections the checks do not read (exports, data, ...) are only framed by the parser;
//! their content is validated by the compiler, which compiles exactly these bytes.

use crate::executor_interface::ModuleStackModel;
use crate::executor_interface::{
    ForeignMessage, InstanceConfig, InstanceCreationError, InstanceSetupError,
    MAX_MEMORY_GROW_INSTRUCTIONS, MAX_TABLE_ELEMENTS, StackModelVersion, ValueTypeKind,
};
use crate::wasmer_stack_frames::FrameTableBuilderAdapter;
use crate::{executor_interface::OperatorCost, get_operator_cost};
use log::trace;
use std::borrow::Cow;
use wasmparser::{
    ImportSectionEntryType, MemoryType, Operator, Parser, Payload, TableType, Type, TypeDef,
    TypeOrFuncType,
};

/// The magic (`\0asm`) and the version (1) that every binary module starts with.
const WASM_BINARY_HEADER: [u8; 8] = *b"\0asm\x01\0\0\0";

/// Checks a value type found in a signature, a global, a local or a typed select: with
/// `value_type_whitelist`, only `i32` and `i64`. A whitelist: whatever is not listed is refused,
/// including the types that a later wasmparser adds.
fn check_value_type(
    ty: &Type,
    instance_config: &InstanceConfig,
) -> Result<(), InstanceCreationError> {
    if !instance_config.value_type_whitelist {
        return Ok(());
    }
    let kind = match ty {
        Type::I32 | Type::I64 => return Ok(()),
        Type::F32 | Type::F64 => ValueTypeKind::Float,
        Type::V128 => ValueTypeKind::V128,
        Type::FuncRef | Type::ExternRef | Type::ExnRef => ValueTypeKind::Reference,
        _ => ValueTypeKind::Other,
    };
    Err(reject_value_type(kind, &format!("{ty:?}")))
}

fn reject_value_type(kind: ValueTypeKind, ty: &str) -> InstanceCreationError {
    trace!(
        "Smart contract uses the value type {ty} ({}), rejecting",
        kind.name()
    );
    InstanceCreationError::ValueTypeNotAllowed { kind }
}

/// Checks the type of a block, a loop or an if: no result, or one value type that
/// `check_value_type` accepts. A function type (multi-value) is refused with
/// `value_type_whitelist`.
fn check_block_type(
    ty: &TypeOrFuncType,
    instance_config: &InstanceConfig,
) -> Result<(), InstanceCreationError> {
    match ty {
        TypeOrFuncType::Type(Type::EmptyBlockType) => Ok(()),
        TypeOrFuncType::Type(ty) => check_value_type(ty, instance_config),
        TypeOrFuncType::FuncType(index) if instance_config.value_type_whitelist => Err(
            reject_value_type(ValueTypeKind::MultiValueBlock, &format!("type {index}")),
        ),
        TypeOrFuncType::FuncType(_) => Ok(()),
    }
}

pub(crate) fn reject_start_function() -> InstanceCreationError {
    trace!("Smart contract declares a start function, rejecting");
    InstanceCreationError::StartFunctionNotAllowed
}

fn reject_not_binary() -> InstanceCreationError {
    trace!("Smart contract is not a binary wasm module, rejecting");
    InstanceCreationError::NotBinaryWasm
}

/// A section or entry that wasmparser cannot read.
fn reject_malformed(error: impl std::fmt::Display) -> InstanceCreationError {
    trace!("Smart contract cannot be parsed ({error}), rejecting");
    InstanceCreationError::Malformed(ForeignMessage::new(error))
}

fn reject_no_frame_weights(message: &dyn std::fmt::Display) -> InstanceCreationError {
    trace!("No frame weights for the module ({message}), rejecting");
    InstanceCreationError::NoFrameWeights(ForeignMessage::new(message))
}

fn reject_non_function_import(kind: &str) -> InstanceCreationError {
    trace!("Smart contract imports a {kind}, rejecting");
    InstanceCreationError::NonFunctionImportNotAllowed
}

/// Checks one table declaration, see the module docs.
fn check_table(table: &TableType) -> Result<(), InstanceCreationError> {
    let error = if table.element_type != Type::FuncRef {
        InstanceCreationError::TableElementTypeNotFuncref
    } else {
        match table.limits.maximum {
            None => InstanceCreationError::TableMaximumMissing,
            Some(max) if table.limits.initial > max => {
                InstanceCreationError::TableMinimumOverMaximum
            }
            Some(max) if max > MAX_TABLE_ELEMENTS => InstanceCreationError::TableMaximumOverLimit,
            Some(_) => return Ok(()),
        }
    };
    trace!("Smart contract declares an invalid table ({table:?}), rejecting");
    Err(error)
}

/// Checks one memory declaration, see the module docs.
fn check_memory(memory: &MemoryType) -> Result<(), InstanceCreationError> {
    let over = match memory {
        MemoryType::M32 { limits, .. } => limits.maximum.is_some_and(|max| limits.initial > max),
        MemoryType::M64 { limits, .. } => limits.maximum.is_some_and(|max| limits.initial > max),
    };
    if over {
        trace!("Smart contract declares an invalid memory ({memory:?}), rejecting");
        return Err(InstanceCreationError::MemoryMinimumOverMaximum);
    }
    Ok(())
}

/// The error of the metering middleware for an operator that has no cost, so that the check
/// reports the same text as before it existed.
fn reject_operator(operator: &dyn std::fmt::Debug) -> InstanceCreationError {
    trace!("Smart contract uses an operator that is not allowed, rejecting");
    InstanceCreationError::OperatorNotAllowed {
        operator: ForeignMessage(format!("{operator:?}")),
    }
}

/// What the check learned about the stack of a module.
#[derive(Debug, Default)]
pub(crate) enum StackLimitPlan {
    /// The stack model is off (`StackModelVersion::Unconstrained`): no limit is compiled in.
    #[default]
    Unconstrained,
    /// The model of the version, with the frame weight of every function of the module.
    /// With the stack model on, this is the only plan: a module whose weights cannot be computed
    /// is refused by the prepass.
    Enforced(ModuleStackModel),
}

/// What the check learns about a module that passed it.
#[derive(Debug, Default)]
pub(crate) struct PrepassResult {
    pub stack_limit: StackLimitPlan,
}

/// The error of the opcode control middleware for one `memory.grow` too many, so that the check
/// reports the same text as before it existed.
fn reject_memory_grow() -> InstanceCreationError {
    trace!("Smart contract has too many memory.grow instructions, rejecting");
    InstanceCreationError::MemoryGrowLimitExceeded
}

/// The binary module that the prepass checks and the compiler compiles.
///
/// With `disallow_text_format`, bytes that do not start with the wasm magic and version 1 are
/// refused. Without it (the legacy behaviour), what does not start with the wasm magic is
/// assembled as WebAssembly text, exactly as Wasmer's `Module::new` did with its `wat` feature
/// (same function, same error), and the result is what gets checked and compiled; binary input
/// is returned as it is.
pub(crate) fn binary_module<'a>(
    wasm_bytes: &'a [u8],
    instance_config: &InstanceConfig,
) -> Result<Cow<'a, [u8]>, InstanceCreationError> {
    if instance_config.disallow_text_format {
        if !wasm_bytes.starts_with(&WASM_BINARY_HEADER) {
            return Err(reject_not_binary());
        }
        return Ok(Cow::Borrowed(wasm_bytes));
    }
    wat::parse_bytes(wasm_bytes).map_err(|e| {
        trace!("Smart contract is neither binary nor valid text ({e}), rejecting");
        InstanceCreationError::WatConversion(ForeignMessage::new(e))
    })
}

/// Reads the next item of a section, or refuses the module.
fn read_or_reject<T, E: std::fmt::Display>(item: Result<T, E>) -> Result<T, InstanceCreationError> {
    item.map_err(reject_malformed)
}

/// Checks the module, without compiling it.
pub(crate) fn prepass_module(
    wasm_bytes: &[u8],
    instance_config: &InstanceConfig,
) -> Result<PrepassResult, InstanceCreationError> {
    // Binary modules only (text has been refused or assembled by `binary_module`): anything else
    // is refused here, before the parser.
    if !wasm_bytes.starts_with(&WASM_BINARY_HEADER) {
        return Err(reject_not_binary());
    }

    // `None` when the stack model is disabled, or after a failure
    let mut frame_weights = FrameTableBuilderAdapter::new(instance_config.stack_model_version);
    let mut frame_weights_error = None;
    let mut memory_grow_count = 0usize;

    for payload in Parser::new(0).parse_all(wasm_bytes) {
        match read_or_reject(payload)? {
            Payload::StartSection { .. } if instance_config.disallow_start_function => {
                return Err(reject_start_function());
            }
            Payload::TypeSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    if let TypeDef::Func(func_type) = read_or_reject(reader.read())? {
                        for ty in func_type.params.iter().chain(func_type.returns.iter()) {
                            check_value_type(ty, instance_config)?;
                        }
                        if let Some(weights) = frame_weights.as_mut() {
                            weights.add_type(func_type.params.len(), func_type.returns.len());
                        }
                    }
                }
            }
            Payload::ImportSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let import = read_or_reject(reader.read())?;
                    match import.ty {
                        ImportSectionEntryType::Function(type_index) => {
                            if let Some(weights) = frame_weights.as_mut() {
                                weights.add_imported_function(type_index);
                            }
                        }
                        // left to instantiation, which refuses it (no function index is added)
                        _ if !instance_config.disallow_non_function_imports => {}
                        ImportSectionEntryType::Table(_) => {
                            return Err(reject_non_function_import("table"));
                        }
                        ImportSectionEntryType::Memory(_) => {
                            return Err(reject_non_function_import("memory"));
                        }
                        ImportSectionEntryType::Global(_) => {
                            return Err(reject_non_function_import("global"));
                        }
                        _ => return Err(reject_non_function_import("non-function item")),
                    }
                }
            }
            Payload::GlobalSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let global = read_or_reject(reader.read())?;
                    check_value_type(&global.ty.content_type, instance_config)?;
                }
            }
            Payload::MemorySection(mut reader) => {
                if reader.get_count() > 1 {
                    trace!("Smart contract declares more than one memory, rejecting");
                    return Err(InstanceCreationError::Setup(
                        InstanceSetupError::MultipleMemories,
                    ));
                }
                for _ in 0..reader.get_count() {
                    check_memory(&read_or_reject(reader.read())?)?;
                }
            }
            Payload::TableSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    check_table(&read_or_reject(reader.read())?)?;
                }
            }
            Payload::FunctionSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let type_index = read_or_reject(reader.read())?;
                    if let Some(weights) = frame_weights.as_mut() {
                        weights.add_defined_function(type_index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut locals = read_or_reject(body.get_locals_reader())?;
                for _ in 0..locals.get_count() {
                    let (_, ty) = read_or_reject(locals.read())?;
                    check_value_type(&ty, instance_config)?;
                }
                let mut operators = read_or_reject(body.get_operators_reader())?;
                while !operators.eof() {
                    let operator = read_or_reject(operators.read())?;
                    match &operator {
                        Operator::Block { ty } | Operator::Loop { ty } | Operator::If { ty } => {
                            check_block_type(ty, instance_config)?;
                        }
                        Operator::TypedSelect { ty } => check_value_type(ty, instance_config)?,
                        _ => {}
                    }
                    if matches!(
                        get_operator_cost(&operator, instance_config),
                        OperatorCost::Illegal
                    ) {
                        return Err(reject_operator(&operator));
                    }
                    if matches!(operator, Operator::MemoryGrow { .. }) {
                        memory_grow_count += 1;
                        if memory_grow_count > MAX_MEMORY_GROW_INSTRUCTIONS {
                            return Err(reject_memory_grow());
                        }
                    }
                }
                if let Some(weights) = frame_weights.as_mut()
                    && let Err(error) = weights.add_body(&body)
                {
                    // a valid module that the limits refuse: no point reading further
                    if let Some(over_limit) = InstanceCreationError::function_over_limit(&error) {
                        trace!(
                            "Smart contract has a function over the limits ({error}), rejecting"
                        );
                        return Err(over_limit);
                    }
                    frame_weights_error = Some(error.to_string());
                    frame_weights = None;
                }
            }
            // Never valid in a contract: a section id the parser does not know, and the
            // module-linking payloads, whose nested modules the checks above would not see.
            Payload::UnknownSection { id, .. } => {
                trace!("Smart contract has an unknown section id {id}, rejecting");
                return Err(InstanceCreationError::UnknownSection { id });
            }
            Payload::AliasSection(_)
            | Payload::InstanceSection(_)
            | Payload::ModuleSectionStart { .. }
            | Payload::ModuleSectionEntry { .. } => {
                trace!("Smart contract has module linking sections, rejecting");
                return Err(InstanceCreationError::ModuleLinkingSection);
            }
            _ => {}
        }
    }

    if instance_config.stack_model_version == StackModelVersion::Unconstrained {
        return Ok(PrepassResult {
            stack_limit: StackLimitPlan::Unconstrained,
        });
    }
    // The stack model is on: the module is compiled with the weights of all of its functions,
    // or not at all, however many functions it defines.
    let module_stack_model = match frame_weights {
        Some(weights) => weights.finish().map_err(|e| reject_no_frame_weights(&e))?,
        None => {
            let message = frame_weights_error.unwrap_or_else(|| "stack model unavailable".into());
            return Err(reject_no_frame_weights(&message));
        }
    };
    Ok(PrepassResult {
        stack_limit: StackLimitPlan::Enforced(module_stack_model),
    })
}
