//! Gas charged for the declared locals of a function.
//!
//! The binary format declares locals in groups (one per run of the same type) and Wasmer feeds
//! them to the metering middleware one group at a time. Under the legacy behaviour every group
//! gets the full `unmetered_locals` allowance, so splitting the locals into groups lowers the
//! charge. With `InstanceConfig::meter_locals_per_function` the allowance applies once per
//! function, so the grouping does not matter.
//!
//! All opcode costs are zero (the default), so the points used by a call are the locals charge
//! alone.

mod common;

use common::test_instance_with_options;
use multiversx_chain_vm_executor::{CompilationOptionsLegacy, InstanceConfig};

const UNMETERED_LOCALS: u32 = 100;
const LOCAL_ALLOCATE_COST: u32 = 5;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

/// A contract whose endpoint `f` declares the given local groups, in order. Each group is
/// `(type, count)`. Adjacent groups must have different types, otherwise the text format
/// merges them into one.
fn contract(groups: &[(&str, usize)]) -> String {
    let locals: String = groups
        .iter()
        .map(|(ty, count)| format!("(local {})", format!("{ty} ").repeat(*count)))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"(module
  (func $f {locals})
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "f" (func $f)))"#
    )
}

fn locals_gas(groups: &[(&str, usize)], meter_locals_per_function: bool) -> u64 {
    let instance = test_instance_with_options(
        &contract(groups),
        &OPTIONS,
        InstanceConfig {
            meter_locals_per_function,
            unmetered_locals: UNMETERED_LOCALS,
            local_allocate_cost: LOCAL_ALLOCATE_COST,
            ..InstanceConfig::default()
        },
    );
    instance.set_points_used(0).unwrap();
    instance.call("f").unwrap();
    instance.get_points_used().unwrap()
}

/// Expected charge when the allowance applies once per function.
fn per_function(total_locals: u64) -> u64 {
    total_locals.saturating_sub(UNMETERED_LOCALS as u64) * LOCAL_ALLOCATE_COST as u64
}

const THREE_GROUPS_OF_60: &[(&str, usize)] = &[("i32", 60), ("i64", 60), ("i32", 60)];

#[test]
fn legacy_gives_every_group_the_allowance() {
    // 3 groups of 60, each under the allowance of 100: nothing is charged
    assert_eq!(locals_gas(THREE_GROUPS_OF_60, false), 0);
    // 150 + 150: each group is charged for 50
    assert_eq!(
        locals_gas(&[("i32", 150), ("i64", 150)], false),
        2 * 50 * LOCAL_ALLOCATE_COST as u64
    );
}

#[test]
fn per_function_merges_the_groups() {
    assert_eq!(locals_gas(THREE_GROUPS_OF_60, true), per_function(180));
    assert_eq!(locals_gas(THREE_GROUPS_OF_60, true), 400);
    assert_eq!(
        locals_gas(&[("i32", 150), ("i64", 150)], true),
        per_function(300)
    );
}

#[test]
fn per_function_does_not_depend_on_grouping() {
    let one_group = locals_gas(&[("i64", 300)], true);
    let two_groups = locals_gas(&[("i32", 150), ("i64", 150)], true);
    let many_groups = locals_gas(
        &[
            ("i32", 50),
            ("i64", 50),
            ("i32", 50),
            ("i64", 50),
            ("i32", 50),
            ("i64", 50),
        ],
        true,
    );
    assert_eq!(one_group, per_function(300));
    assert_eq!(two_groups, one_group);
    assert_eq!(many_groups, one_group);
}

#[test]
fn single_group_is_the_same_under_both() {
    for count in [0, 1, 99, 100, 101, 250, 3999] {
        let groups = [("i32", count)];
        assert_eq!(
            locals_gas(&groups, false),
            locals_gas(&groups, true),
            "{count} locals in one group"
        );
        assert_eq!(locals_gas(&groups, true), per_function(count as u64));
    }
}

#[test]
fn groups_within_the_allowance_are_free_under_both() {
    let groups = [("i32", 40), ("i64", 30), ("i32", 30)];
    assert_eq!(locals_gas(&groups, false), 0);
    assert_eq!(locals_gas(&groups, true), 0);
}

#[test]
fn charged_on_every_call() {
    let instance = test_instance_with_options(
        &contract(THREE_GROUPS_OF_60),
        &OPTIONS,
        InstanceConfig {
            meter_locals_per_function: true,
            unmetered_locals: UNMETERED_LOCALS,
            local_allocate_cost: LOCAL_ALLOCATE_COST,
            ..InstanceConfig::default()
        },
    );
    instance.set_points_used(0).unwrap();
    instance.call("f").unwrap();
    instance.call("f").unwrap();
    assert_eq!(instance.get_points_used().unwrap(), 2 * 400);
}
