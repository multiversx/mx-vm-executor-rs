//! Run (release, so that compiling many modules is quick):
//! `cargo test --release -- --nocapture`
//!
//! Environment: `FUZZ_CASES` (default 300), `FUZZ_SEED` (default 1), `FUZZ_WIDE=1` for the wide
//! generator configuration, `FUZZ_CSV=<path>` to dump the samples,
//! `FUZZ_STACK_MODEL=1` to compile with the stack limits of the executor on.

use stack_weight_fuzz::engine::{Engine, bytes_per_level};
use stack_weight_fuzz::generator::{
    GenConfig, Plan, Source, Wrap, random_pair, random_plan, render, render_pair, simple_plan,
    to_wasm,
};
use stack_weight_fuzz::model::Model;
use stack_weight_fuzz::rng::Rng;

fn engine() -> impl Engine {
    stack_weight_fuzz::engine_wasmer2::Wasmer2 {
        stack_model: env_usize("FUZZ_STACK_MODEL", 0) == 1,
    }
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Real bytes per level of a plan (of a mutual recursion: the average of the two functions), or
/// why it could not be measured.
fn real_bytes(engine: &dyn Engine, plan: &Plan, partner: Option<&Plan>) -> Result<f64, String> {
    let (shallow, deep) = render_pair(plan, partner);
    bytes_per_level(engine, &to_wasm(&shallow)?, &to_wasm(&deep)?)
}

/// Least-squares slope of `ys` over `xs`.
fn slope(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let num: f64 = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let den: f64 = xs.iter().map(|x| (x - mx) * (x - mx)).sum();
    num / den
}

fn sweep(label: &str, values: &[usize], make: impl Fn(usize) -> Plan) {
    let engine = engine();
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    println!("{label}: [{}]", engine.name());
    for &v in values {
        let plan = make(v);
        let modeled = Model::PLAN.case_weight(&render(plan.clone(), None, 0));
        match real_bytes(&engine, &plan, None) {
            Ok(bytes) => {
                println!("  {v:>5} -> {bytes:>9.1} B/level   model {modeled}");
                xs.push(v as f64);
                ys.push(bytes);
            }
            Err(e) => println!("  {v:>5} -> {e}"),
        }
    }
    if xs.len() > 1 {
        let s = slope(&xs, &ys);
        println!(
            "  slope {s:.2} B per unit, intercept {:.1}",
            ys[0] - s * xs[0]
        );
    }
}

/// Not an assertion: prints the cost of each ingredient on its own.
#[test]
fn print_sweeps() {
    sweep("params", &[0, 1, 2, 4, 8, 16, 32, 64, 100], |n| {
        simple_plan(n, 0, 0, Source::Const)
    });
    sweep("locals", &[0, 1, 2, 4, 8, 16, 32, 100, 400, 1000], |n| {
        simple_plan(0, n, 0, Source::Const)
    });
    for (name, source) in [
        ("load", Source::Load(0)),
        ("narrow load", Source::LoadNarrow(1)),
        ("local.get", Source::Local(0)),
        ("local.tee", Source::Tee(0)),
        ("global.get", Source::Global),
        ("memory.size", Source::MemSize),
        ("select", Source::Select(0)),
        ("leaf call", Source::Leaf),
        ("div/rem", Source::DivRem(0)),
        ("div/rem 64", Source::DivRem(2)),
        ("rotr", Source::Shift(16)),
        ("popcnt", Source::Shift(3)),
        ("const", Source::Const),
    ] {
        // the locals give `local.get` and `local.tee` something to use
        sweep(
            &format!("live values ({name})"),
            &[0, 1, 2, 4, 8, 16, 32, 64],
            |n| simple_plan(0, 4, n, source),
        );
    }
    // many params through a table: the arguments, the table index and the signature check
    sweep("params (call_indirect)", &[0, 1, 4, 16, 64, 100], |n| {
        let mut plan = simple_plan(n, 0, 0, Source::Const);
        plan.indirect = true;
        plan
    });
    sweep(
        "params with real arguments (call_indirect)",
        &[1, 4, 16, 64, 100],
        |n| {
            let mut plan = simple_plan(n, 4, 0, Source::Const);
            plan.args = vec![Source::Load(1); n];
            plan.indirect = true;
            plan
        },
    );
    // a `br_table` in front of the call
    sweep(
        "live values (inside a br_table block)",
        &[0, 2, 8, 32],
        |n| {
            let mut plan = simple_plan(0, 4, n, Source::Load(0));
            plan.levels[0].wrap = Wrap::BrTable;
            plan
        },
    );
    // one `memory.grow` per function at most (the executor allows 100 executions per call)
    sweep("live values (memory.grow, the first one)", &[1], |n| {
        simple_plan(0, 4, n, Source::MemGrow)
    });
    // stores leave nothing live: no cost expected
    sweep("stores (any width)", &[0, 1, 2, 8, 32, 64], |n| {
        let mut plan = simple_plan(0, 4, 0, Source::Const);
        plan.levels[0].stores = (0..n).map(|i| i as u8).collect();
        plan
    });
}

/// Not an assertion: the model at sizes far beyond real contracts (the validator allows 4000
/// locals, the operand stack is not limited).
#[test]
fn print_extreme_sizes() {
    sweep("locals (extreme)", &[1000, 2000, 3900], |n| {
        simple_plan(100, n, 0, Source::Const)
    });
    for (name, source) in [("local.get", Source::Local(0)), ("binop", Source::Binop(0))] {
        sweep(
            &format!("live values, extreme ({name})"),
            &[100, 256, 512, 1024, 2048, 4096, 8192],
            |n| simple_plan(0, 4, n, source),
        );
    }
}

/// Not an assertion: params with real (non-immediate) arguments, the most expensive mix.
#[test]
fn print_params_with_real_arguments() {
    let engine = engine();
    for source in [
        Source::Const,
        Source::Local(0),
        Source::Load(0),
        Source::Leaf,
        Source::Binop(0),
    ] {
        for params in [0usize, 4, 8, 16, 40, 69, 100] {
            for values in [0usize, 40] {
                let mut plan = simple_plan(params, 100, values, Source::Load(0));
                plan.args = vec![source; params];
                let modeled = Model::PLAN.case_weight(&render(plan.clone(), None, 0));
                if let Ok(real) = real_bytes(&engine, &plan, None) {
                    println!(
                        "args {source:?} params {params:>3} values {values:>3}: real {real:>7.1} model {modeled:>6.0} diff {:>6.1}",
                        real - modeled
                    );
                }
            }
        }
    }
}

#[test]
fn random_cases_stay_below_the_model() {
    let engine = engine();
    let cases = env_usize("FUZZ_CASES", 300);
    let seed = env_usize("FUZZ_SEED", 1) as u64;
    let model = Model::PLAN;
    let mut rng = Rng::new(seed);
    let cfg = if env_usize("FUZZ_WIDE", 0) == 1 {
        GenConfig::wide()
    } else {
        GenConfig::default()
    };

    let mut unmeasured = 0;
    let mut samples = Vec::new();
    for i in 0..cases {
        let (plan, partner) = if rng.chance(cfg.mutual_percent) {
            let (a, b) = random_pair(&mut rng, &cfg);
            (a, Some(b))
        } else {
            (random_plan(&mut rng, &cfg), None)
        };
        let case = render(plan.clone(), partner.clone(), 0);
        match real_bytes(&engine, &plan, partner.as_ref()) {
            Ok(bytes) => samples.push((i, bytes, model.case_weight(&case), case)),
            Err(e) => {
                unmeasured += 1;
                println!("case {i}: not measured: {e}");
            }
        }
    }

    if let Ok(path) = std::env::var("FUZZ_CSV") {
        let mut csv = String::from("mutual,params,locals,max_height,real,model\n");
        for (_, real, modeled, case) in &samples {
            let all = case.all_features();
            let n = all.len() as f64;
            csv += &format!(
                "{},{},{},{},{real},{modeled}\n",
                case.partner.is_some() as u8,
                all.iter().map(|f| f.params).sum::<usize>() as f64 / n,
                all.iter().map(|f| f.locals).sum::<usize>() as f64 / n,
                all.iter().map(|f| f.max_height).sum::<u32>() as f64 / n,
            );
        }
        std::fs::write(path, csv).unwrap();
    }

    // the ratio real / model, worst first
    samples.sort_by(|a, b| (b.1 / b.2).total_cmp(&(a.1 / a.2)));
    println!(
        "{} cases measured, {unmeasured} not, seed {seed}, model {model:?}, {}",
        samples.len(),
        engine.name()
    );
    println!("worst ratios (real / model):");
    for (i, real, modeled, case) in samples.iter().take(8) {
        println!(
            "  case {i}: real {real:.0}  model {modeled:.0}  ratio {:.2}  mutual {}  {:?}",
            real / modeled,
            case.partner.is_some(),
            case.all_features()
        );
    }
    let mean = samples.iter().map(|s| s.1 / s.2).sum::<f64>() / samples.len() as f64;
    println!("mean ratio {mean:.2}");

    let violations: Vec<_> = samples.iter().filter(|s| s.1 > s.2).collect();
    if let Some((i, real, modeled, case)) = violations.first() {
        panic!(
            "{} of {} cases use more stack than the model: worst case {i}, real {real:.0} against {modeled:.0}\n{:?}\n{:?}\n{}",
            violations.len(),
            samples.len(),
            case.plan,
            case.partner,
            case.wat
        );
    }
}
