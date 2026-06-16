//! hold-survey — read-only measurement of Rust dependency-build redundancy.
//!
//! Walks repos under configured roots, parses Cargo.lock files, sizes
//! target/ directories, and estimates how many bytes could be saved by
//! sharing a single build cache across the fleet.

pub mod dedup;
pub mod discover;
pub mod emit;
pub mod locks;
pub mod size;

use std::collections::HashMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// A discovered Cargo workspace / crate root.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repo {
    /// Absolute path to the directory containing Cargo.toml.
    pub path: String,
    /// Crate name from Cargo.toml `[package].name`, if parseable.
    pub name: Option<String>,
    /// Pinned toolchain channel, e.g. "1.85.0" or "stable". "default" if unknown.
    pub toolchain: String,
    /// Total size of the `target/` subtree in bytes.
    pub target_bytes: u64,
    /// Sum of bytes in all `target/*/deps` directories.
    pub dep_build_bytes: u64,
    /// Sum of bytes in all `target/*/incremental` directories.
    pub incremental_bytes: u64,
    /// Unix timestamp (seconds) of the newest file mtime inside target/.
    pub newest_mtime_secs: Option<i64>,
    /// Age in days of the newest file in target/.
    pub age_days: Option<f64>,
    /// The package set from Cargo.lock: (name, version, source) triples.
    pub locked_packages: Vec<LockedPackage>,
    /// Any warning encountered while scanning this repo.
    pub warning: Option<String>,
}

/// A package entry from a Cargo.lock file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LockedPackage {
    /// Package name.
    pub name: String,
    /// Package version.
    pub version: String,
    /// Package source (registry URL, git URL, or "path+..." for path deps).
    pub source: Option<String>,
}

/// Top-level survey output.
#[derive(Debug, Serialize, Deserialize)]
pub struct Survey {
    /// High-level numbers.
    pub summary: Summary,
    /// Per-repo breakdown.
    pub repos: Vec<RepoReport>,
    /// Packages that appear in the most repos, ranked by redundancy estimate.
    pub hot_packages: Vec<HotPackage>,
    /// Non-fatal warnings accumulated during the scan.
    pub warnings: Vec<String>,
}

/// Headline numbers for the survey.
#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    /// Sum of target/ bytes across all repos.
    pub total_target_bytes: u64,
    /// Sum of dep-build bytes across all repos.
    pub sum_dep_build_bytes: u64,
    /// Estimated deduplicated union of dep-build bytes (estimate, not exact).
    pub estimated_union_bytes: u64,
    /// Estimated bytes reclaimable by sharing: `sum - union`.
    pub estimated_reclaimable_bytes: u64,
    /// Number of repos scanned.
    pub repo_count: usize,
    /// Per-toolchain breakdown: toolchain channel → (sum_dep_bytes, union_dep_bytes).
    pub toolchain_buckets: HashMap<String, ToolchainBucket>,
    /// Disk usage percentage (best-effort; null if unavailable).
    pub disk_used_pct: Option<f64>,
    /// Free bytes on the filesystem containing the first root (best-effort).
    pub disk_free_bytes: Option<u64>,
    /// Timestamp used for this scan (from --scanned-at or HOLD_SCANNED_AT).
    pub scanned_at: String,
}

/// Per-toolchain bucket statistics.
#[derive(Debug, Serialize, Deserialize)]
pub struct ToolchainBucket {
    /// Number of repos in this toolchain bucket.
    pub repo_count: usize,
    /// Sum of dep-build bytes across repos in this bucket.
    pub sum_dep_bytes: u64,
    /// Estimated union dep-build bytes within this bucket.
    pub estimated_union_bytes: u64,
    /// Estimated reclaimable bytes within this bucket.
    pub estimated_reclaimable_bytes: u64,
}

/// Per-repo report (subset of `Repo` for serialization).
#[derive(Debug, Serialize, Deserialize)]
pub struct RepoReport {
    /// Absolute path to the repo.
    pub path: String,
    /// Crate name, if known.
    pub name: Option<String>,
    /// Pinned toolchain.
    pub toolchain: String,
    /// Total target/ bytes.
    pub target_bytes: u64,
    /// Dep-build bytes.
    pub dep_build_bytes: u64,
    /// Incremental bytes.
    pub incremental_bytes: u64,
    /// Age in days of newest target/ file.
    pub age_days: Option<f64>,
    /// Number of locked packages.
    pub locked_package_count: usize,
    /// Warning, if any.
    pub warning: Option<String>,
}

/// A package that appears in multiple repos — high dedup potential.
#[derive(Debug, Serialize, Deserialize)]
pub struct HotPackage {
    /// Package name.
    pub name: String,
    /// Package version.
    pub version: String,
    /// Number of repos that lock this exact (name, version).
    pub repo_multiplicity: usize,
    /// Estimated bytes wasted by this package being compiled multiple times.
    pub estimated_redundant_bytes: u64,
}

/// Options for running the survey.
#[derive(Debug, Clone)]
pub struct SurveyOptions {
    /// Directories to search for repos.
    pub roots: Vec<String>,
    /// RFC 3339 timestamp to use for scanned_at (for determinism).
    pub scanned_at: String,
    /// Maximum number of hot packages to return.
    pub hot_package_limit: usize,
}

/// Run the full survey and return structured output.
///
/// # Errors
///
/// Returns an error if no repos are found or disk stats fail unrecoverably.
pub fn run_survey(opts: &SurveyOptions) -> Result<Survey> {
    let mut warnings: Vec<String> = Vec::new();

    // Phase 1: Discover repos
    let mut repos = discover::discover_repos(&opts.roots, &mut warnings)?;

    // Phase 2: Size target/ dirs
    for repo in &mut repos {
        size::measure_target(repo);
    }

    // Phase 3: Compute deduplication estimate
    let survey = dedup::compute_survey(&repos, opts, &mut warnings);

    Ok(survey)
}
