//! Property-based invariants for hold-survey.
//!
//! READ-ONLY: edit-agent must not modify this file.

use hold_survey::{Package, Repo, SurveyOptions};
use hold_survey::locks::{LockData, LockMap};
use hold_survey::size::{SizeData, SizeMap};
use hold_survey::dedup::compute;
use std::path::PathBuf;

fn make_repo(name: &str, toolchain: &str) -> Repo {
    Repo {
        path: PathBuf::from(format!("/fake/{name}")),
        name: name.to_owned(),
        toolchain: toolchain.to_owned(),
    }
}

fn make_lock(pkgs: Vec<(&str, &str)>) -> LockData {
    LockData {
        packages: pkgs
            .into_iter()
            .map(|(n, v)| Package {
                name: n.to_owned(),
                version: v.to_owned(),
                source: None,
            })
            .collect(),
        warning: None,
    }
}

fn make_size(dep_bytes: u64) -> SizeData {
    SizeData {
        total_target_bytes: dep_bytes,
        dep_build_bytes: dep_bytes,
        incremental_bytes: 0,
        newest_mtime_secs: None,
        age_days: None,
    }
}

/// Invariant: reclaimable = sum - union, always.
#[test]
fn reclaimable_equals_sum_minus_union() {
    let repos = vec![
        make_repo("a", "1.85.0"),
        make_repo("b", "1.85.0"),
        make_repo("c", "1.85.0"),
    ];

    let mut lock_map: LockMap = LockMap::new();
    lock_map.insert(
        PathBuf::from("/fake/a"),
        make_lock(vec![("serde", "1.0"), ("anyhow", "1.0")]),
    );
    lock_map.insert(
        PathBuf::from("/fake/b"),
        make_lock(vec![("serde", "1.0"), ("tokio", "1.0")]),
    );
    lock_map.insert(
        PathBuf::from("/fake/c"),
        make_lock(vec![("anyhow", "1.0"), ("tokio", "1.0")]),
    );

    let mut size_map: SizeMap = SizeMap::new();
    size_map.insert(PathBuf::from("/fake/a"), make_size(1000));
    size_map.insert(PathBuf::from("/fake/b"), make_size(2000));
    size_map.insert(PathBuf::from("/fake/c"), make_size(1500));

    let result = compute(&repos, &lock_map, &size_map);

    let reclaimable = result
        .sum_dep_build_bytes
        .saturating_sub(result.estimated_union_bytes);
    assert_eq!(
        result.estimated_reclaimable_bytes, reclaimable,
        "reclaimable must equal sum - union"
    );
}

/// Invariant: union ≤ sum, always.
#[test]
fn union_never_exceeds_sum() {
    let repos = vec![make_repo("x", "stable"), make_repo("y", "stable")];

    let mut lock_map: LockMap = LockMap::new();
    lock_map.insert(PathBuf::from("/fake/x"), make_lock(vec![("foo", "1.0")]));
    lock_map.insert(PathBuf::from("/fake/y"), make_lock(vec![("foo", "1.0")]));

    let mut size_map: SizeMap = SizeMap::new();
    size_map.insert(PathBuf::from("/fake/x"), make_size(500));
    size_map.insert(PathBuf::from("/fake/y"), make_size(500));

    let result = compute(&repos, &lock_map, &size_map);

    assert!(
        result.estimated_union_bytes <= result.sum_dep_build_bytes,
        "union ({}) must be ≤ sum ({})",
        result.estimated_union_bytes,
        result.sum_dep_build_bytes
    );
}

/// Invariant: distinct toolchains produce distinct buckets.
#[test]
fn distinct_toolchains_produce_distinct_buckets() {
    let repos = vec![make_repo("p", "1.85.0"), make_repo("q", "1.88.0")];

    let mut lock_map: LockMap = LockMap::new();
    lock_map.insert(PathBuf::from("/fake/p"), make_lock(vec![("serde", "1.0")]));
    lock_map.insert(PathBuf::from("/fake/q"), make_lock(vec![("serde", "1.0")]));

    let mut size_map: SizeMap = SizeMap::new();
    size_map.insert(PathBuf::from("/fake/p"), make_size(1000));
    size_map.insert(PathBuf::from("/fake/q"), make_size(1000));

    let result = compute(&repos, &lock_map, &size_map);

    let has_185 = result.toolchain_buckets.iter().any(|b| b.toolchain == "1.85.0");
    let has_188 = result.toolchain_buckets.iter().any(|b| b.toolchain == "1.88.0");

    assert!(
        has_185,
        "1.85.0 bucket missing: {:?}",
        result
            .toolchain_buckets
            .iter()
            .map(|b| &b.toolchain)
            .collect::<Vec<_>>()
    );
    assert!(
        has_188,
        "1.88.0 bucket missing: {:?}",
        result
            .toolchain_buckets
            .iter()
            .map(|b| &b.toolchain)
            .collect::<Vec<_>>()
    );
}
