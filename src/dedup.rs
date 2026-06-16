use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::discover::Repo;
use crate::locks::{LockMap, Package};
use crate::size::SizeMap;

#[derive(Debug, Clone)]
pub struct ToolchainBucket {
    pub toolchain: String,
    pub sum_dep_bytes: u64,
    pub estimated_union_bytes: u64,
    pub estimated_reclaimable_bytes: u64,
    pub repo_count: usize,
}

#[derive(Debug, Clone)]
pub struct HotPackage {
    pub package: Package,
    pub repo_multiplicity: usize,
    pub estimated_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DedupeResult {
    pub total_target_bytes: u64,
    pub sum_dep_build_bytes: u64,
    pub estimated_union_bytes: u64,
    pub estimated_reclaimable_bytes: u64,
    pub toolchain_buckets: Vec<ToolchainBucket>,
    pub hot_packages: Vec<HotPackage>,
    pub disk_used_pct: Option<f64>,
    pub disk_free_bytes: Option<u64>,
}

pub fn compute(repos: &[Repo], lock_map: &LockMap, size_map: &SizeMap) -> DedupeResult {
    let mut by_toolchain: HashMap<String, Vec<&Repo>> = HashMap::new();
    for repo in repos {
        by_toolchain
            .entry(repo.toolchain.clone())
            .or_default()
            .push(repo);
    }

    let mut total_target_bytes = 0u64;
    let mut sum_dep_build_bytes = 0u64;
    let mut estimated_union_bytes_global = 0u64;

    let mut toolchain_buckets = Vec::new();

    let mut pkg_bytes_global: HashMap<(Package, String), u64> = HashMap::new();
    let mut pkg_repos_global: HashMap<Package, HashSet<PathBuf>> = HashMap::new();

    for (toolchain, tc_repos) in &by_toolchain {
        let mut tc_sum_dep = 0u64;

        for repo in tc_repos {
            if let Some(size) = size_map.get(&repo.path) {
                total_target_bytes += size.total_target_bytes;
                tc_sum_dep += size.dep_build_bytes;
                sum_dep_build_bytes += size.dep_build_bytes;
            }
        }

        let mut pkg_byte_estimate: HashMap<Package, u64> = HashMap::new();
        for repo in tc_repos {
            let dep_bytes = size_map
                .get(&repo.path)
                .map(|s| s.dep_build_bytes)
                .unwrap_or(0);
            let lock = match lock_map.get(&repo.path) {
                Some(l) => l,
                None => continue,
            };
            let pkg_count = lock.packages.len();
            if pkg_count == 0 {
                continue;
            }
            let per_pkg = dep_bytes / pkg_count as u64;
            for pkg in &lock.packages {
                let est = pkg_byte_estimate.entry(pkg.clone()).or_insert(0);
                *est = (*est).max(per_pkg);

                pkg_repos_global
                    .entry(pkg.clone())
                    .or_default()
                    .insert(repo.path.clone());
            }
        }

        let tc_union: u64 = pkg_byte_estimate.values().sum();
        let tc_reclaimable = tc_sum_dep.saturating_sub(tc_union);
        estimated_union_bytes_global += tc_union;

        for (pkg, est) in &pkg_byte_estimate {
            pkg_bytes_global
                .entry((pkg.clone(), toolchain.clone()))
                .or_insert(*est);
        }

        toolchain_buckets.push(ToolchainBucket {
            toolchain: toolchain.clone(),
            sum_dep_bytes: tc_sum_dep,
            estimated_union_bytes: tc_union,
            estimated_reclaimable_bytes: tc_reclaimable,
            repo_count: tc_repos.len(),
        });
    }

    toolchain_buckets.sort_by(|a, b| a.toolchain.cmp(&b.toolchain));

    let estimated_reclaimable_bytes =
        sum_dep_build_bytes.saturating_sub(estimated_union_bytes_global);

    let mut hot_packages: Vec<HotPackage> = pkg_repos_global
        .iter()
        .map(|(pkg, repo_set)| {
            let multiplicity = repo_set.len();
            let est: u64 = pkg_bytes_global
                .iter()
                .filter(|((p, _), _)| p == pkg)
                .map(|(_, b)| *b)
                .sum();
            HotPackage {
                package: pkg.clone(),
                repo_multiplicity: multiplicity,
                estimated_bytes: est * multiplicity as u64,
            }
        })
        .collect();

    hot_packages.sort_by(|a, b| {
        b.estimated_bytes
            .cmp(&a.estimated_bytes)
            .then(a.package.name.cmp(&b.package.name))
    });
    hot_packages.truncate(20);

    let (disk_used_pct, disk_free_bytes) = get_disk_stats();

    DedupeResult {
        total_target_bytes,
        sum_dep_build_bytes,
        estimated_union_bytes: estimated_union_bytes_global,
        estimated_reclaimable_bytes,
        toolchain_buckets,
        hot_packages,
        disk_used_pct,
        disk_free_bytes,
    }
}

fn get_disk_stats() -> (Option<f64>, Option<u64>) {
    let output = match std::process::Command::new("df")
        .args(["-B1", "/"])
        .output()
    {
        Ok(o) => o,
        Err(_) => return (None, None),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = match stdout.lines().nth(1) {
        Some(l) => l,
        None => return (None, None),
    };
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() >= 5 {
        let total: u64 = cols[1].parse().unwrap_or(0);
        let available: u64 = cols[3].parse().unwrap_or(0);
        let used_pct = if total > 0 {
            Some((total - available) as f64 / total as f64 * 100.0)
        } else {
            None
        };
        (used_pct, Some(available))
    } else {
        (None, None)
    }
}
