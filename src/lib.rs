//! hold-survey — read-only measurement of Rust dep-build redundancy.
//!
//! Provides a library API for integration tests and the CLI binary.

pub mod dedup;
pub mod discover;
pub mod emit;
pub mod locks;
pub mod size;

// Re-export public types so tests can use `hold_survey::*`
pub use discover::Repo;
pub use emit::{HotPackageJson as HotPackage, Report as Survey, RepoJson as RepoReport, Summary, ToolchainBucketJson as ToolchainBucket};
pub use locks::Package;

use std::path::PathBuf;

use anyhow::Result;

/// Options for the survey run.
#[derive(Debug, Clone)]
pub struct SurveyOptions {
    /// Directories to search for repos.
    pub roots: Vec<String>,
    /// RFC 3339 timestamp for deterministic output.
    pub scanned_at: String,
    /// Maximum number of hot packages to include in the report.
    pub hot_package_limit: usize,
}

/// Run the full survey and return a structured report.
///
/// # Errors
///
/// Returns an error only if repo discovery fails entirely.
pub fn run_survey(opts: &SurveyOptions) -> Result<Survey> {
    let roots: Vec<PathBuf> = opts.roots.iter().map(|r| expand_tilde(r)).collect();

    let repos = discover::find_repos(&roots)?;
    let lock_map = locks::parse_all(&repos);
    let size_map = size::measure_all(&repos);
    let dedup_result = dedup::compute(&repos, &lock_map, &size_map);

    let mut report = emit::build_report(
        &repos,
        &lock_map,
        &size_map,
        &dedup_result,
        Some(&opts.scanned_at),
    );

    // Enforce hot_package_limit (emit::build_report hardcodes 10; honour the option)
    if opts.hot_package_limit < report.hot_packages.len() {
        report.hot_packages.truncate(opts.hot_package_limit);
    }

    Ok(report)
}

/// Expand `~/` at the start of a path.
fn expand_tilde(s: &str) -> PathBuf {
    if let Some(rest) = s.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    } else if s == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(s)
}
