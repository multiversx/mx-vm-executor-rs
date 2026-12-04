//! Builds modules with a recursive function whose native frame we want to know.
//!
//! A [`Plan`] says what a function looks like: its params, its locals, and which operand values
//! are live at the recursive call (built from different sources, inside nested control blocks). The
//! plan is rendered to wat, and the renderer tracks the operand-stack height as it goes, so the
//! [`Features`] of the case (what the weight model sees) are known without any parser.
//!
//! A case is either one function that calls itself, or two functions that call each other (with
//! different frames), each through `call` or `call_indirect`.
//!
//! Only `i32`/`i64` are used: floats are not in the opcode whitelist. Bulk memory and table
//! operators are not whitelisted either, so the memory operators here are the loads and stores of
//! every width, `memory.size` and `memory.grow`.

use crate::rng::Rng;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    I32,
    I64,
}

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Ty::I32 => "i32",
            Ty::I64 => "i64",
        }
    }
}

/// Where a live operand value comes from.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// An immediate. Singlepass keeps it out of the native stack.
    Const,
    /// `local.get` of the n-th local or param of a matching type.
    Local(u8),
    /// A load, then `local.tee`: the value stays on the stack and is stored in a local.
    Tee(u8),
    Global,
    /// A load of the full width from linear memory.
    Load(u8),
    /// A load of a narrower width, signed or not.
    LoadNarrow(u8),
    /// `memory.size`.
    MemSize,
    /// `memory.grow` by zero pages: a call into the runtime.
    MemGrow,
    /// The result of a call to a small leaf function.
    Leaf,
    /// Two loads and an add: two values live for a moment, one afterwards.
    Binop(u8),
    /// Two values and a condition, reduced to one by `select`.
    Select(u8),
    /// A load and a division or remainder by a constant (Singlepass uses fixed registers and
    /// scratch space for them).
    DivRem(u8),
    /// A load and a shift or rotate by a constant, or a unary bit count.
    Shift(u8),
}

#[derive(Clone, Copy, Debug)]
pub enum Wrap {
    None,
    Block,
    Loop,
    If,
    /// Two blocks and a `br_table` that leaves the inner one: the code after it is reachable
    /// only through the table, and the rest of the inner block is not.
    BrTable,
}

/// The values pushed at one nesting level, and the control block opened after them.
#[derive(Clone, Debug)]
pub struct Level {
    /// Stores done first (a store of some width, selected by the number), they leave nothing live.
    pub stores: Vec<u8>,
    pub values: Vec<(Ty, Source)>,
    pub wrap: Wrap,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub params: Vec<Ty>,
    pub locals: Vec<Ty>,
    pub result: Option<Ty>,
    /// Outermost first. The recursive call sits inside the last level.
    pub levels: Vec<Level>,
    /// The sources of the arguments of the call, one per param *of the callee*.
    pub args: Vec<Source>,
    /// Values pushed after the call returns (never reached when the recursion is cut short, but
    /// they raise the maximum height of the function above the height at the call).
    pub post_extra: usize,
    /// Call with `call_indirect` through a table instead of a direct `call`.
    pub indirect: bool,
}

/// What the weight model gets to see about a function.
#[derive(Clone, Copy, Debug)]
pub struct Features {
    pub params: usize,
    /// Declared locals, without the params.
    pub locals: usize,
    /// Operand-stack height right before the recursive call, arguments included.
    pub height_at_call: u32,
    /// Maximum operand-stack height anywhere in the function.
    pub max_height: u32,
}

pub struct Case {
    pub plan: Plan,
    /// The second function of a mutual recursion. `plan` calls it, and it calls `plan`.
    pub partner: Option<Plan>,
    pub wat: String,
    pub features: Features,
    pub partner_features: Option<Features>,
}

impl Case {
    pub fn all_features(&self) -> Vec<Features> {
        std::iter::once(self.features)
            .chain(self.partner_features)
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct GenConfig {
    pub max_params: usize,
    pub max_locals: usize,
    pub max_levels: usize,
    pub max_values_per_level: usize,
    pub max_stores_per_level: usize,
    pub max_post_extra: usize,
    /// Percent of cases that are mutual recursions.
    pub mutual_percent: usize,
}

impl Default for GenConfig {
    fn default() -> Self {
        GenConfig {
            max_params: 12,
            max_locals: 40,
            max_levels: 4,
            max_values_per_level: 8,
            max_stores_per_level: 3,
            max_post_extra: 12,
            mutual_percent: 30,
        }
    }
}

impl GenConfig {
    /// Up to the validator's limits for params, many locals and deep operand stacks.
    pub fn wide() -> Self {
        GenConfig {
            max_params: 100,
            max_locals: 400,
            max_levels: 6,
            max_values_per_level: 20,
            max_stores_per_level: 6,
            max_post_extra: 40,
            mutual_percent: 30,
        }
    }
}

fn random_ty(rng: &mut Rng) -> Ty {
    if rng.chance(50) { Ty::I32 } else { Ty::I64 }
}

fn random_source(rng: &mut Rng) -> Source {
    let n = rng.below(255) as u8;
    match rng.below(20) {
        16 | 17 => Source::DivRem(n),
        18 | 19 => Source::Shift(n),
        0 | 1 => Source::Const,
        2 => Source::Local(n),
        3 => Source::Tee(n),
        4 => Source::Global,
        5..=7 => Source::Load(n),
        8 => Source::LoadNarrow(n),
        9 => Source::MemSize,
        10 => Source::MemGrow,
        11 => Source::Leaf,
        12 | 13 => Source::Binop(n),
        _ => Source::Select(n),
    }
}

/// One function, with the arguments of a call to itself.
pub fn random_plan(rng: &mut Rng, cfg: &GenConfig) -> Plan {
    let params: Vec<Ty> = (0..rng.below(cfg.max_params + 1))
        .map(|_| random_ty(rng))
        .collect();
    let locals: Vec<Ty> = (0..rng.below(cfg.max_locals + 1))
        .map(|_| random_ty(rng))
        .collect();
    let result = rng.chance(30).then(|| random_ty(rng));
    let level_count = 1 + rng.below(cfg.max_levels);
    let levels = (0..level_count)
        .map(|_| Level {
            stores: (0..rng.below(cfg.max_stores_per_level + 1))
                .map(|_| rng.below(255) as u8)
                .collect(),
            values: (0..rng.below(cfg.max_values_per_level + 1))
                .map(|_| (random_ty(rng), random_source(rng)))
                .collect(),
            wrap: match rng.below(5) {
                0 => Wrap::None,
                1 => Wrap::Block,
                2 => Wrap::Loop,
                3 => Wrap::BrTable,
                _ => Wrap::If,
            },
        })
        .collect();
    let args = params.iter().map(|_| random_source(rng)).collect();
    Plan {
        params,
        locals,
        result,
        levels,
        args,
        post_extra: rng.below(cfg.max_post_extra + 1),
        indirect: rng.chance(30),
    }
}

/// Two different functions that call each other: each one's arguments are shaped for the other's
/// params.
pub fn random_pair(rng: &mut Rng, cfg: &GenConfig) -> (Plan, Plan) {
    let mut a = random_plan(rng, cfg);
    let mut b = random_plan(rng, cfg);
    a.args = b.params.iter().map(|_| random_source(rng)).collect();
    b.args = a.params.iter().map(|_| random_source(rng)).collect();
    (a, b)
}

/// Params, locals and live values of one source and type, no nesting, nothing after the call.
/// Used by the sweeps, to isolate the cost of one ingredient.
pub fn simple_plan(params: usize, locals: usize, live_values: usize, source: Source) -> Plan {
    Plan {
        params: vec![Ty::I32; params],
        locals: vec![Ty::I32; locals],
        result: None,
        levels: vec![Level {
            stores: Vec::new(),
            values: vec![(Ty::I32, source); live_values],
            wrap: Wrap::None,
        }],
        args: vec![Source::Const; params],
        post_extra: 0,
        indirect: false,
    }
}

/// The signature of the function that a call site calls.
struct Callee {
    params: Vec<Ty>,
    result: Option<Ty>,
    index: usize,
}

struct Emitter<'a> {
    plan: &'a Plan,
    callee: Callee,
    code: Vec<String>,
    stack: Vec<Ty>,
    max_height: u32,
    height_at_call: u32,
    /// `memory.grow` is limited to 100 executions per call by the executor, and the recursion runs
    /// each function many times: only one `memory.grow` is emitted per function.
    grows: usize,
}

impl Emitter<'_> {
    fn op(&mut self, text: impl Into<String>) {
        self.code.push(text.into());
    }

    fn push(&mut self, ty: Ty) {
        self.stack.push(ty);
        self.max_height = self.max_height.max(self.stack.len() as u32);
    }

    fn pop(&mut self) {
        self.stack.pop();
    }

    /// Indices (params first, then locals) of the locals of type `ty`.
    fn locals_of(&self, ty: Ty) -> Vec<usize> {
        self.plan
            .params
            .iter()
            .chain(self.plan.locals.iter())
            .enumerate()
            .filter(|(_, t)| **t == ty)
            .map(|(i, _)| i)
            .collect()
    }

    /// Emits the code that leaves one value of type `ty` on the stack.
    fn source(&mut self, ty: Ty, source: Source) {
        match source {
            Source::Const => {
                self.op(format!("{}.const 7", ty.name()));
                self.push(ty);
            }
            Source::Local(n) => {
                let matching = self.locals_of(ty);
                if matching.is_empty() {
                    self.source(ty, Source::Const);
                } else {
                    self.op(format!(
                        "local.get {}",
                        matching[n as usize % matching.len()]
                    ));
                    self.push(ty);
                }
            }
            Source::Tee(n) => {
                let matching = self.locals_of(ty);
                if matching.is_empty() {
                    self.source(ty, Source::Const);
                } else {
                    self.source(ty, Source::Load(n));
                    self.op(format!(
                        "local.tee {}",
                        matching[n as usize % matching.len()]
                    ));
                }
            }
            Source::Global => {
                self.op(match ty {
                    Ty::I32 => "global.get $g32",
                    Ty::I64 => "global.get $g64",
                });
                self.push(ty);
            }
            Source::Load(n) => {
                self.address(n);
                self.op(format!("{}.load", ty.name()));
                self.pop();
                self.push(ty);
            }
            Source::LoadNarrow(n) => {
                let kinds: &[&str] = match ty {
                    Ty::I32 => &["load8_s", "load8_u", "load16_s", "load16_u"],
                    Ty::I64 => &[
                        "load8_s", "load8_u", "load16_s", "load16_u", "load32_s", "load32_u",
                    ],
                };
                self.address(n);
                self.op(format!("{}.{}", ty.name(), kinds[n as usize % kinds.len()]));
                self.pop();
                self.push(ty);
            }
            Source::MemSize => {
                self.op("memory.size");
                self.push(Ty::I32);
                self.widen(ty);
            }
            Source::MemGrow if self.grows >= 1 => self.source(ty, Source::MemSize),
            Source::MemGrow => {
                self.grows += 1;
                self.op("i32.const 0");
                self.push(Ty::I32);
                self.op("memory.grow");
                self.widen(ty);
            }
            Source::Leaf => {
                self.op("i32.const 1");
                self.push(Ty::I32);
                self.op(match ty {
                    Ty::I32 => "call $leaf32",
                    Ty::I64 => "call $leaf64",
                });
                self.pop();
                self.push(ty);
            }
            Source::Binop(n) => {
                self.source(ty, Source::Load(n));
                self.source(ty, Source::Load(n.wrapping_add(1)));
                self.op(format!("{}.add", ty.name()));
                self.pop();
            }
            Source::DivRem(n) => {
                let kinds = ["div_s", "div_u", "rem_s", "rem_u"];
                self.source(ty, Source::Load(n));
                self.op(format!("{}.const 3", ty.name()));
                self.push(ty);
                self.op(format!("{}.{}", ty.name(), kinds[n as usize % kinds.len()]));
                self.pop();
            }
            Source::Shift(n) => {
                let binary = ["shl", "shr_s", "shr_u", "rotl", "rotr"];
                let unary = ["clz", "ctz", "popcnt"];
                self.source(ty, Source::Load(n));
                if n % 4 == 3 {
                    self.op(format!(
                        "{}.{}",
                        ty.name(),
                        unary[(n / 4) as usize % unary.len()]
                    ));
                } else {
                    let op = binary[(n / 4) as usize % binary.len()];
                    if ty == Ty::I64 && op == "rotr" {
                        // `i64.rotr` by a constant panics Singlepass on arm64 (known, see the
                        // ignored test `i64_rotr_with_constant_shift_compiles` of the executor)
                        self.source(ty, Source::Load(n.wrapping_add(3)));
                    } else {
                        self.op(format!("{}.const 5", ty.name()));
                        self.push(ty);
                    }
                    self.op(format!("{}.{}", ty.name(), op));
                    self.pop();
                }
            }
            Source::Select(n) => {
                self.source(ty, Source::Load(n));
                self.source(ty, Source::Load(n.wrapping_add(1)));
                self.source(Ty::I32, Source::Load(n.wrapping_add(2)));
                self.op("select");
                self.pop();
                self.pop();
            }
        }
    }

    /// An `i32` on the stack becomes a value of type `ty`.
    fn widen(&mut self, ty: Ty) {
        if ty == Ty::I64 {
            self.op("i64.extend_i32_u");
            self.pop();
            self.push(Ty::I64);
        }
    }

    fn address(&mut self, n: u8) {
        self.op(format!("i32.const {}", 64 + 16 * (n as usize % 32)));
        self.push(Ty::I32);
    }

    /// A store of one of the widths: address and value are consumed.
    fn store(&mut self, n: u8) {
        let ty = if n.is_multiple_of(2) {
            Ty::I32
        } else {
            Ty::I64
        };
        let kinds: &[&str] = match ty {
            Ty::I32 => &["store", "store8", "store16"],
            Ty::I64 => &["store", "store8", "store16", "store32"],
        };
        self.address(n);
        self.source(ty, Source::Load(n.wrapping_add(7)));
        self.op(format!(
            "{}.{}",
            ty.name(),
            kinds[(n / 2) as usize % kinds.len()]
        ));
        self.pop();
        self.pop();
    }

    fn drop_to(&mut self, height: usize) {
        while self.stack.len() > height {
            self.op("drop");
            self.pop();
        }
    }

    fn level(&mut self, index: usize) {
        let level = self.plan.levels[index].clone();
        let base = self.stack.len();
        for n in &level.stores {
            self.store(*n);
        }
        for (ty, source) in &level.values {
            self.source(*ty, *source);
        }
        match level.wrap {
            Wrap::None => {}
            Wrap::Block => self.op("block"),
            Wrap::BrTable => {
                self.op("block");
                self.op("block");
                self.op("i32.const 0");
                self.push(Ty::I32);
                self.op("br_table 0 1");
                self.pop();
                self.op("end");
            }
            Wrap::Loop => self.op("loop"),
            Wrap::If => {
                self.op("i32.const 1");
                self.push(Ty::I32);
                self.op("if");
                self.pop();
            }
        }
        if index + 1 < self.plan.levels.len() {
            self.level(index + 1);
        } else {
            self.call_site();
        }
        if !matches!(level.wrap, Wrap::None) {
            self.op("end");
        }
        self.drop_to(base);
    }

    fn call_site(&mut self) {
        let before = self.stack.len();
        for (ty, source) in self
            .callee
            .params
            .clone()
            .into_iter()
            .zip(self.plan.args.clone())
        {
            self.source(ty, source);
        }
        if self.plan.indirect {
            // the table index is an operand too
            self.op(format!("i32.const {}", self.callee.index));
            self.push(Ty::I32);
            self.height_at_call = self.stack.len() as u32;
            self.op(format!("call_indirect (type $t{})", self.callee.index));
        } else {
            self.height_at_call = self.stack.len() as u32;
            self.op(format!("call $f{}", self.callee.index));
        }
        self.stack.truncate(before);
        if let Some(ty) = self.callee.result {
            self.push(ty);
            self.drop_to(before);
        }
        for i in 0..self.plan.post_extra {
            self.source(Ty::I32, Source::Load(i as u8));
        }
        self.drop_to(before);
    }
}

fn type_decl(plan: &Plan) -> String {
    let params = if plan.params.is_empty() {
        String::new()
    } else {
        format!(
            "(param {})",
            plan.params
                .iter()
                .map(|t| t.name())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let result = plan
        .result
        .map(|t| format!("(result {})", t.name()))
        .unwrap_or_default();
    format!("{params} {result}")
}

/// The wat of function `$f{index}`, and what the model sees of it.
fn function(
    index: usize,
    plan: &Plan,
    callee_plan: &Plan,
    callee_index: usize,
    probe_depth: u32,
) -> (String, Features) {
    let mut emitter = Emitter {
        plan,
        callee: Callee {
            params: callee_plan.params.clone(),
            result: callee_plan.result,
            index: callee_index,
        },
        code: Vec::new(),
        stack: Vec::new(),
        // the depth counter and the probe check below hold two values at most
        max_height: 2,
        height_at_call: 0,
        grows: 0,
    };
    emitter.level(0);
    if let Some(ty) = plan.result {
        emitter.source(ty, Source::Const);
    }
    let body = emitter.code.join("\n    ");
    let features = Features {
        params: plan.params.len(),
        locals: plan.locals.len(),
        height_at_call: emitter.height_at_call,
        max_height: emitter.max_height,
    };

    let locals = if plan.locals.is_empty() {
        String::new()
    } else {
        format!(
            "(local {})",
            plan.locals
                .iter()
                .map(|t| t.name())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    // at the probe depth the function returns at once, so the recursion ends and unwinds
    let early_return = match plan.result {
        Some(ty) => format!("{}.const 0\n      return", ty.name()),
        None => "return".to_string(),
    };
    let wat = format!(
        r#"  (func $f{index} {sig} {locals}
    global.get $depth
    i32.const 1
    i32.add
    global.set $depth
    global.get $depth
    i32.const {probe_depth}
    i32.eq
    if
      call $probe
      drop
      {early_return}
    end
    {body}
  )
"#,
        sig = type_decl(plan)
    );
    (wat, features)
}

/// Renders the plan (and the partner of a mutual recursion). The module calls the host
/// (`env.getGasLeft`) once, when the recursion reaches `probe_depth` levels, and then lets the
/// recursion unwind.
pub fn render(plan: Plan, partner: Option<Plan>, probe_depth: u32) -> Case {
    let (f0, features) = match &partner {
        Some(b) => function(0, &plan, b, 1, probe_depth),
        None => function(0, &plan, &plan, 0, probe_depth),
    };
    let (f1, partner_features) = match &partner {
        Some(b) => {
            let (wat, f) = function(1, b, &plan, 0, probe_depth);
            (wat, Some(f))
        }
        None => (String::new(), None),
    };

    let mut types = format!("  (type $t0 (func {}))\n", type_decl(&plan));
    let mut elems = "$f0".to_string();
    if let Some(b) = &partner {
        types += &format!("  (type $t1 (func {}))\n", type_decl(b));
        elems += " $f1";
    }
    let table_size = if partner.is_some() { 2 } else { 1 };
    let run_args = plan
        .params
        .iter()
        .map(|t| format!("{}.const 0", t.name()))
        .collect::<Vec<_>>()
        .join("\n    ");
    let run_drop = if plan.result.is_some() { "drop" } else { "" };

    let wat = format!(
        r#"(module
  (import "env" "getGasLeft" (func $probe (result i64)))
  (global $depth (mut i32) (i32.const 0))
  (global $g32 (mut i32) (i32.const 3))
  (global $g64 (mut i64) (i64.const 5))
  (memory 1)
  (export "memory" (memory 0))
{types}  (table {table_size} funcref)
  (elem (i32.const 0) {elems})
  (func $leaf32 (param i32) (result i32) local.get 0)
  (func $leaf64 (param i32) (result i64) local.get 0 i64.extend_i32_u)
{f0}{f1}  (func $run
    {run_args}
    call $f0
    {run_drop}
  )
  (func $init)
  (export "init" (func $init))
  (export "run" (func $run)))"#
    );

    Case {
        plan,
        partner,
        wat,
        features,
        partner_features,
    }
}

/// The case rendered twice, with the probe at the two depths of a measurement.
pub fn render_pair(plan: &Plan, partner: Option<&Plan>) -> (Case, Case) {
    (
        render(plan.clone(), partner.cloned(), crate::engine::SHALLOW),
        render(plan.clone(), partner.cloned(), crate::engine::DEEP),
    )
}

pub fn to_wasm(case: &Case) -> Result<Vec<u8>, String> {
    wat::parse_str(&case.wat).map_err(|e| e.to_string())
}
