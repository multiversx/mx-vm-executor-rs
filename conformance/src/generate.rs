//! Renders each backend's `tests/conformance.rs` from the suite source and the backend
//! config, and checks the files on disk against it.

use std::{fmt::Write as _, fs, path::Path};

use crate::backends::{BACKENDS, BackendConfig};

const CRATE_DIR: &str = env!("CARGO_MANIFEST_DIR");
const SUITE_DIR: &str = "src/suite";
const GENERATED_PATH: &str = "tests/conformance.rs";

const CRATE_PATH: &str = "multiversx_chain_vm_executor_conformance";
const CRATE_NAME: &str = "multiversx-chain-vm-executor-conformance";
const MARKER: &str = "conformance_test";

/// Every backend's generated file must match the suite. A mismatched file is rewritten and
/// the test fails, so the next run passes and the change shows up in `git status`.
///
/// Lives here rather than in the backends because this crate compiles whatever state their
/// generated files are in, including the one where a suite test was removed or renamed and
/// those files no longer compile.
#[test]
fn backends_up_to_date() {
    let suite = read_suite();

    let stale: Vec<String> = BACKENDS
        .iter()
        .filter(|backend| !sync(&suite, backend))
        .map(|backend| format!("{}/{GENERATED_PATH}", backend.dir.trim_start_matches("../")))
        .collect();

    assert!(
        stale.is_empty(),
        "out of date with the conformance suite, and regenerated: {stale:?}. \
         Run the tests again, and commit the files."
    );
}

/// One file in `src/suite`, and the marked functions in it, in source order.
struct SuiteModule {
    name: String,
    tests: Vec<String>,
}

/// Brings one backend's generated file in line with the suite. Returns whether it already was.
fn sync(suite: &[SuiteModule], backend: &BackendConfig) -> bool {
    let dir = Path::new(CRATE_DIR).join(backend.dir);
    assert!(
        dir.is_dir(),
        "backend directory not found: {}",
        dir.display()
    );
    check_ignored(suite, backend);

    let expected = render(suite, backend);
    let path = dir.join(GENERATED_PATH);
    let actual = fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");

    if actual == expected {
        return true;
    }

    fs::write(&path, &expected)
        .unwrap_or_else(|err| panic!("could not write {}: {err}", path.display()));
    false
}

fn read_suite() -> Vec<SuiteModule> {
    let suite_dir = Path::new(CRATE_DIR).join(SUITE_DIR);
    let mut files: Vec<_> = fs::read_dir(&suite_dir)
        .unwrap_or_else(|err| panic!("could not read {}: {err}", suite_dir.display()))
        .map(|entry| entry.expect("unreadable suite directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter(|path| path.file_stem().is_some_and(|stem| stem != "mod"))
        .collect();
    files.sort();

    files
        .iter()
        .map(|path| {
            let source = fs::read_to_string(path)
                .unwrap_or_else(|err| panic!("could not read {}: {err}", path.display()));
            let file = syn::parse_file(&source)
                .unwrap_or_else(|err| panic!("could not parse {}: {err}", path.display()));

            let tests = file
                .items
                .iter()
                .filter_map(|item| match item {
                    syn::Item::Fn(func) if is_marked(&func.attrs) => {
                        Some(func.sig.ident.to_string())
                    }
                    _ => None,
                })
                .collect();

            SuiteModule {
                name: path.file_stem().unwrap().to_string_lossy().into_owned(),
                tests,
            }
        })
        .filter(|module| !module.tests.is_empty())
        .collect()
}

fn is_marked(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == MARKER)
    })
}

/// A renamed or removed test must not leave a stale ignore entry behind.
fn check_ignored(suite: &[SuiteModule], backend: &BackendConfig) {
    let unknown: Vec<&str> = backend
        .ignored
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| {
            !suite.iter().any(|module| {
                module
                    .tests
                    .iter()
                    .any(|test| *name == format!("{}::{test}", module.name))
            })
        })
        .collect();

    assert!(
        unknown.is_empty(),
        "{}: the ignore list names tests that are not in the conformance suite: {unknown:?} \
         (entries are `module::test`, e.g. `reset::reset_clears_the_gas_counter`)",
        backend.dir
    );
}

/// Laid out the way rustfmt would, except for the test modules: a long test name can push a
/// call past rustfmt's width, so those opt out with `#[rustfmt::skip]` and the generator never
/// has to agree with the formatter on how to wrap it. (The file-wide `#![rustfmt::skip]` is
/// not an option: it is still unstable outside a crate root, and a test target counts.)
fn render(suite: &[SuiteModule], backend: &BackendConfig) -> String {
    let factory_type = backend
        .factory
        .rsplit("::")
        .next()
        .expect("factory path cannot be empty");
    let mut out = String::new();

    writeln!(
        out,
        "\
// @generated by {CRATE_NAME}. Do not edit.
//
// One test per #[conformance_test] function in the suite, run against this backend. The
// backend's factory and ignore list are in the conformance crate's src/backends.rs.
// To regenerate after changing either, or the suite: cargo test -p {CRATE_NAME}

use {factory};

fn factory() -> {factory_type} {{
    {factory_type}
}}",
        factory = backend.factory,
    )
    .unwrap();

    for module in suite {
        let name = &module.name;
        writeln!(out).unwrap();
        writeln!(out, "#[rustfmt::skip]").unwrap();
        writeln!(out, "mod {name} {{").unwrap();
        writeln!(out, "    use super::factory;").unwrap();
        writeln!(out, "    use {CRATE_PATH}::suite::{name} as suite;").unwrap();

        for test in &module.tests {
            let qualified = format!("{name}::{test}");
            writeln!(out).unwrap();
            writeln!(out, "    #[test]").unwrap();
            if let Some((_, reason)) = backend.ignored.iter().find(|(name, _)| *name == qualified) {
                writeln!(out, "    #[ignore = {reason:?}]").unwrap();
            }
            writeln!(out, "    fn {test}() {{").unwrap();
            writeln!(out, "        suite::{test}(&factory());").unwrap();
            writeln!(out, "    }}").unwrap();
        }

        writeln!(out, "}}").unwrap();
    }

    out
}
