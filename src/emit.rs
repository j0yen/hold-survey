use humansize::{format_size, BINARY};
use serde::{Deserialize, Serialize};

use crate::dedup::DedupeResult;
use crate::discover::Repo;
use crate::locks::LockMap;
use crate::size::SizeMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolchainBucketJson {
    pub toolchain: String,
    pub sum_dep_bytes: u64,
    pub estimated_union_bytes: u64,
    pub estimated_reclaimable_bytes: u64,
    pub repo_count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HotPackageJson {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
    pub repo_multiplicity: usize,
    pub estimated_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RepoJson {
    pub path: String,
    pub name: String,
    pub toolchain: String,
    pub total_target_bytes: u64,
    pub dep_build_bytes: u64,
    pub incremental_bytes: u64,
    pub package_count: usize,
    pub warning: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    pub total_target_bytes: u64,
    pub sum_dep_build_bytes: u64,
    pub estimated_union_bytes: u64,
    pub estimated_reclaimable_bytes: u64,
    pub repo_count: usize,
    pub toolchain_buckets: Vec<ToolchainBucketJson>,
    pub disk_used_pct: Option<f64>,
    pub disk_free_bytes: Option<u64>,
    pub scanned_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub summary: Summary,
    pub repos: Vec<RepoJson>,
    pub hot_packages: Vec<HotPackageJson>,
    pub warnings: Vec<String>,
}

pub fn build_report(
    repos: &[Repo],
    lock_map: &LockMap,
    size_map: &SizeMap,
    dedup: &DedupeResult,
    scanned_at: Option<&str>,
) -> Report {
    let mut warnings = Vec::new();

    let repo_jsons: Vec<RepoJson> = repos
        .iter()
        .map(|repo| {
            let size = size_map.get(&repo.path);
            let lock = lock_map.get(&repo.path);
            if let Some(l) = lock {
                if let Some(w) = &l.warning {
                    warnings.push(w.clone());
                }
            }
            RepoJson {
                path: repo.path.display().to_string(),
                name: repo.name.clone(),
                toolchain: repo.toolchain.clone(),
                total_target_bytes: size.map(|s| s.total_target_bytes).unwrap_or(0),
                dep_build_bytes: size.map(|s| s.dep_build_bytes).unwrap_or(0),
                incremental_bytes: size.map(|s| s.incremental_bytes).unwrap_or(0),
                package_count: lock.map(|l| l.packages.len()).unwrap_or(0),
                warning: lock.and_then(|l| l.warning.clone()),
            }
        })
        .collect();

    let hot_packages: Vec<HotPackageJson> = dedup
        .hot_packages
        .iter()
        .take(10)
        .map(|hp| HotPackageJson {
            name: hp.package.name.clone(),
            version: hp.package.version.clone(),
            source: hp.package.source.clone(),
            repo_multiplicity: hp.repo_multiplicity,
            estimated_bytes: hp.estimated_bytes,
        })
        .collect();

    let toolchain_buckets = dedup
        .toolchain_buckets
        .iter()
        .map(|b| ToolchainBucketJson {
            toolchain: b.toolchain.clone(),
            sum_dep_bytes: b.sum_dep_bytes,
            estimated_union_bytes: b.estimated_union_bytes,
            estimated_reclaimable_bytes: b.estimated_reclaimable_bytes,
            repo_count: b.repo_count,
        })
        .collect();

    Report {
        summary: Summary {
            total_target_bytes: dedup.total_target_bytes,
            sum_dep_build_bytes: dedup.sum_dep_build_bytes,
            estimated_union_bytes: dedup.estimated_union_bytes,
            estimated_reclaimable_bytes: dedup.estimated_reclaimable_bytes,
            repo_count: repos.len(),
            toolchain_buckets,
            disk_used_pct: dedup.disk_used_pct,
            disk_free_bytes: dedup.disk_free_bytes,
            scanned_at: scanned_at.map(|s| s.to_string()),
        },
        repos: repo_jsons,
        hot_packages,
        warnings,
    }
}

pub fn print_table(report: &Report) {
    let s = &report.summary;
    println!(
        "sum {} -> union {} (reclaimable {})",
        format_size(s.sum_dep_build_bytes, BINARY),
        format_size(s.estimated_union_bytes, BINARY),
        format_size(s.estimated_reclaimable_bytes, BINARY),
    );
    println!();
    println!("Top hot packages (by estimated reclaimable bytes):");
    for (i, pkg) in report.hot_packages.iter().take(10).enumerate() {
        println!(
            "  {:2}. {:<40} x{:3} repos  ~{}",
            i + 1,
            format!("{}@{}", pkg.name, pkg.version),
            pkg.repo_multiplicity,
            format_size(pkg.estimated_bytes, BINARY),
        );
    }
    println!();
    println!(
        "Repos: {}  |  Total target: {}",
        s.repo_count,
        format_size(s.total_target_bytes, BINARY),
    );
    if let (Some(used_pct), Some(free)) = (s.disk_used_pct, s.disk_free_bytes) {
        println!(
            "Disk: {:.0}% used, {} free",
            used_pct,
            format_size(free, BINARY),
        );
    }
}
