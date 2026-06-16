//! Property-based invariants for hold-survey.
//!
//! READ-ONLY: edit-agent must not modify this file.

use hold_survey::{LockedPackage, Repo, SurveyOptions, dedup};

fn make_repo(name: &str, toolchain: &str, dep_bytes: u64, pkgs: Vec<(&str, &str)>) -> Repo {
    Repo {
        path: format!("/fake/{name}"),
        name: Some(name.to_owned()),
        toolchain: toolchain.to_owned(),
        target_bytes: dep_bytes,
        dep_build_bytes: dep_bytes,
        incremental_bytes: 0,
        newest_mtime_secs: None,
        age_days: None,
        locked_packages: pkgs
            .into_iter()
            .map(|(n, v)| LockedPackage {
                name: n.to_owned(),
                version: v.to_owned(),
                source: None,
            })
            .collect(),
        warning: None,
    }
}

/// Invariant: reclaimable = sum - union, always.
#[test]
fn reclaimable_equals_sum_minus_union() {
    let repos = vec![
        make_repo("a", "1.85.0", 1000, vec![("serde", "1.0"), ("anyhow", "1.0")]),
        make_repo("b", "1.85.0", 2000, vec![("serde", "1.0"), ("tokio", "1.0")]),
        make_repo("c", "1.85.0", 1500, vec![("anyhow", "1.0"), ("tokio", "1.0")]),
    ];

    let mut warnings = Vec::new();
    let opts = SurveyOptions {
        roots: vec!["/fake".to_owned()],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };
    let survey = dedup::compute_survey(&repos, &opts, &mut warnings);

    let s = &survey.summary;
    assert_eq!(
        s.estimated_reclaimable_bytes,
        s.sum_dep_build_bytes.saturating_sub(s.estimated_union_bytes),
        "reclaimable must equal sum - union"
    );
}

/// Invariant: union ≤ sum, always.
#[test]
fn union_never_exceeds_sum() {
    let repos = vec![
        make_repo("x", "stable", 500, vec![("foo", "1.0")]),
        make_repo("y", "stable", 500, vec![("foo", "1.0")]),
    ];

    let mut warnings = Vec::new();
    let opts = SurveyOptions {
        roots: vec!["/fake".to_owned()],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };
    let survey = dedup::compute_survey(&repos, &opts, &mut warnings);

    let s = &survey.summary;
    assert!(
        s.estimated_union_bytes <= s.sum_dep_build_bytes,
        "union ({}) must be ≤ sum ({})",
        s.estimated_union_bytes,
        s.sum_dep_build_bytes
    );
}

/// Invariant: distinct toolchains produce distinct buckets.
#[test]
fn distinct_toolchains_produce_distinct_buckets() {
    let repos = vec![
        make_repo("p", "1.85.0", 1000, vec![("serde", "1.0")]),
        make_repo("q", "1.88.0", 1000, vec![("serde", "1.0")]),
    ];

    let mut warnings = Vec::new();
    let opts = SurveyOptions {
        roots: vec!["/fake".to_owned()],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };
    let survey = dedup::compute_survey(&repos, &opts, &mut warnings);

    let buckets = &survey.summary.toolchain_buckets;
    assert!(
        buckets.contains_key("1.85.0"),
        "1.85.0 bucket missing: {:?}",
        buckets.keys().collect::<Vec<_>>()
    );
    assert!(
        buckets.contains_key("1.88.0"),
        "1.88.0 bucket missing: {:?}",
        buckets.keys().collect::<Vec<_>>()
    );
    // Cross-toolchain repos should not be deduplicated, so each bucket has 0 reclaimable
    assert_eq!(
        buckets.get("1.85.0").map(|b| b.repo_count),
        Some(1),
        "1.85.0 bucket should have 1 repo"
    );
    assert_eq!(
        buckets.get("1.88.0").map(|b| b.repo_count),
        Some(1),
        "1.88.0 bucket should have 1 repo"
    );
}
