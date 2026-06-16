//! Deduplication estimate: how many dep-build bytes are redundant across the fleet?
//!
//! The estimate works by apportioning each repo's dep-build bytes equally across
//! its locked packages, then summing per unique (name, version, toolchain) triple.
//! A package locked in N repos of the same toolchain counts N times toward the sum
//! but only once toward the union — giving the reclaimable estimate.
//!
//! This is an **estimate** (labeled as such in output). An exact measurement
//! requires a real shared build. The estimate is deterministic and reproducible.

use std::collections::{HashMap, HashSet};

use crate::{HotPackage, Repo, RepoReport, Summary, Survey, SurveyOptions, ToolchainBucket};
use crate::locks::{PkgKey, package_multiplicity};

/// Compute the full survey from the measured repos.
pub fn compute_survey(repos: &[Repo], opts: &SurveyOptions, warnings: &mut Vec<String>) -> Survey {
    let pkg_mult = package_multiplicity(repos);

    // Build toolchain → list of repo indices
    let mut toolchain_repos: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, repo) in repos.iter().enumerate() {
        toolchain_repos
            .entry(repo.toolchain.clone())
            .or_default()
            .push(i);
    }

    // Per-toolchain bucket computation
    let mut toolchain_buckets: HashMap<String, ToolchainBucket> = HashMap::new();
    let mut total_sum_dep: u64 = 0;
    let mut total_union_dep: u64 = 0;

    for (tc, indices) in &toolchain_repos {
        let tc_repos: Vec<&Repo> = indices.iter().map(|&i| &repos[i]).collect();
        let (sum, union) = estimate_bucket(&tc_repos);
        let reclaimable = sum.saturating_sub(union);
        toolchain_buckets.insert(
            tc.clone(),
            ToolchainBucket {
                repo_count: tc_repos.len(),
                sum_dep_bytes: sum,
                estimated_union_bytes: union,
                estimated_reclaimable_bytes: reclaimable,
            },
        );
        total_sum_dep += sum;
        total_union_dep += union;
    }

    let total_reclaimable = total_sum_dep.saturating_sub(total_union_dep);

    let total_target: u64 = repos.iter().map(|r| r.target_bytes).sum();

    // Disk stats (best-effort)
    let (disk_used_pct, disk_free_bytes) = disk_stats(opts.roots.first().map(String::as_str));

    let summary = Summary {
        total_target_bytes: total_target,
        sum_dep_build_bytes: total_sum_dep,
        estimated_union_bytes: total_union_dep,
        estimated_reclaimable_bytes: total_reclaimable,
        repo_count: repos.len(),
        toolchain_buckets,
        disk_used_pct,
        disk_free_bytes,
        scanned_at: opts.scanned_at.clone(),
    };

    // Build hot_packages list: packages with multiplicity > 1, ranked by
    // estimated_redundant_bytes descending.
    let hot_packages = build_hot_packages(repos, &pkg_mult, &opts);

    let repo_reports: Vec<RepoReport> = repos.iter().map(repo_to_report).collect();

    // Collect warnings from repos
    for repo in repos {
        if let Some(w) = &repo.warning {
            warnings.push(format!("{}: {}", repo.path, w));
        }
    }

    Survey {
        summary,
        repos: repo_reports,
        hot_packages,
        warnings: warnings.clone(),
    }
}

/// Estimate (sum_dep_bytes, union_dep_bytes) for a toolchain bucket.
///
/// For each repo, we apportion its dep_build_bytes equally across its locked
/// packages. A package's union cost = its per-repo cost (once). The sum cost
/// = per-repo cost × number of repos that lock it.
fn estimate_bucket(repos: &[&Repo]) -> (u64, u64) {
    // Per-package, sum of apportioned bytes across repos
    let mut pkg_sum: HashMap<PkgKey, u64> = HashMap::new();
    // Per-package, the single "canonical" cost (first repo's apportionment)
    let mut pkg_union: HashMap<PkgKey, u64> = HashMap::new();

    for repo in repos {
        let n = repo.locked_packages.len();
        if n == 0 {
            continue;
        }

        // Apportion dep_build_bytes equally across locked packages
        let per_pkg = repo.dep_build_bytes / (n as u64).max(1);

        let mut seen: HashSet<PkgKey> = HashSet::new();
        for lp in &repo.locked_packages {
            let key = PkgKey::from(lp);
            if seen.insert(key.clone()) {
                *pkg_sum.entry(key.clone()).or_insert(0) += per_pkg;
                pkg_union.entry(key).or_insert(per_pkg);
            }
        }
    }

    let sum: u64 = pkg_sum.values().sum();
    let union: u64 = pkg_union.values().sum();
    (sum, union)
}

fn build_hot_packages(
    repos: &[Repo],
    pkg_mult: &HashMap<PkgKey, usize>,
    opts: &SurveyOptions,
) -> Vec<HotPackage> {
    // Compute per-package estimated redundant bytes = (multiplicity - 1) × per-repo-cost
    let mut hot: Vec<HotPackage> = pkg_mult
        .iter()
        .filter(|(_, &mult)| mult > 1)
        .map(|(key, &mult)| {
            // Estimate per-repo cost by summing apportioned bytes across repos that lock this pkg
            let per_repo_cost = estimate_per_pkg_cost(repos, key);
            let redundant = per_repo_cost.saturating_mul((mult as u64).saturating_sub(1));
            HotPackage {
                name: key.name.clone(),
                version: key.version.clone(),
                repo_multiplicity: mult,
                estimated_redundant_bytes: redundant,
            }
        })
        .collect();

    // Sort by redundant bytes descending, then name for determinism
    hot.sort_by(|a, b| {
        b.estimated_redundant_bytes
            .cmp(&a.estimated_redundant_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });

    hot.truncate(opts.hot_package_limit);
    hot
}

/// Estimate the per-repo cost of a single package by averaging the apportioned
/// bytes across all repos that lock it.
fn estimate_per_pkg_cost(repos: &[Repo], key: &PkgKey) -> u64 {
    let mut total: u64 = 0;
    let mut count: usize = 0;

    for repo in repos {
        let n = repo.locked_packages.len();
        if n == 0 {
            continue;
        }
        let has_pkg = repo.locked_packages.iter().any(|lp| {
            lp.name == key.name && lp.version == key.version
        });
        if has_pkg {
            total += repo.dep_build_bytes / (n as u64).max(1);
            count += 1;
        }
    }

    if count == 0 {
        0
    } else {
        total / count as u64
    }
}

fn repo_to_report(repo: &Repo) -> RepoReport {
    RepoReport {
        path: repo.path.clone(),
        name: repo.name.clone(),
        toolchain: repo.toolchain.clone(),
        target_bytes: repo.target_bytes,
        dep_build_bytes: repo.dep_build_bytes,
        incremental_bytes: repo.incremental_bytes,
        age_days: repo.age_days,
        locked_package_count: repo.locked_packages.len(),
        warning: repo.warning.clone(),
    }
}

/// Best-effort disk usage statistics.
///
/// We avoid adding libc or nix deps by shelling out to `df -P <path>`,
/// which is always available on Linux. Failures return None gracefully.
fn disk_stats(root: Option<&str>) -> (Option<f64>, Option<u64>) {
    let path = root.map_or("/", |s| s);
    parse_df_output(path)
}

/// Parse `df -P <path>` output to extract disk usage percentage and free bytes.
fn parse_df_output(path: &str) -> (Option<f64>, Option<u64>) {
    let output = std::process::Command::new("df")
        .args(["-P", "--block-size=1", path])
        .output()
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    // df -P output looks like:
    // Filesystem     1B-blocks     Used Available Use% Mounted on
    // /dev/sda1     500000000 480000000  20000000  96% /
    let data_line = stdout.lines().nth(1)?;
    let fields: Vec<&str> = data_line.split_whitespace().collect();
    // fields: [filesystem, 1B-blocks, used, available, use%, mountpoint]
    if fields.len() < 5 {
        return (None, None);
    }
    let free_bytes: u64 = fields.get(3)?.parse().ok()?;
    let use_pct_str = fields.get(4)?.trim_end_matches('%');
    let use_pct: f64 = use_pct_str.parse().ok()?;
    (Some(use_pct), Some(free_bytes))
}
