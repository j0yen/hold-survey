use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::discover::Repo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SizeData {
    pub total_target_bytes: u64,
    pub dep_build_bytes: u64,
    pub incremental_bytes: u64,
    pub newest_mtime_secs: Option<i64>,
    pub age_days: Option<f64>,
}

pub type SizeMap = HashMap<PathBuf, SizeData>;

pub fn measure_all(repos: &[Repo]) -> SizeMap {
    let mut map = HashMap::new();
    for repo in repos {
        let data = measure_repo(&repo.path);
        map.insert(repo.path.clone(), data);
    }
    map
}

fn measure_repo(repo_path: &Path) -> SizeData {
    let target_dir = repo_path.join("target");
    if !target_dir.exists() {
        return SizeData {
            total_target_bytes: 0,
            dep_build_bytes: 0,
            incremental_bytes: 0,
            newest_mtime_secs: None,
            age_days: None,
        };
    }

    let mut total_target_bytes = 0u64;
    let mut dep_build_bytes = 0u64;
    let mut incremental_bytes = 0u64;
    let mut newest_mtime: Option<i64> = None;

    for entry in WalkDir::new(&target_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let size = meta.len();
        total_target_bytes += size;

        if let Ok(mtime) = meta.modified() {
            use std::time::UNIX_EPOCH;
            if let Ok(dur) = mtime.duration_since(UNIX_EPOCH) {
                let secs = dur.as_secs() as i64;
                newest_mtime = Some(match newest_mtime {
                    Some(prev) => prev.max(secs),
                    None => secs,
                });
            }
        }

        let path = entry.path();
        let mut in_deps = false;
        let mut in_incremental = false;
        for comp in path.components() {
            let name = comp.as_os_str();
            if name == "deps" {
                in_deps = true;
            }
            if name == "incremental" {
                in_incremental = true;
            }
        }
        if in_deps {
            dep_build_bytes += size;
        }
        if in_incremental {
            incremental_bytes += size;
        }
    }

    let age_days = newest_mtime.map(|mtime| {
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(mtime);
        let diff_secs = (now - mtime).max(0);
        diff_secs as f64 / 86400.0
    });

    SizeData {
        total_target_bytes,
        dep_build_bytes,
        incremental_bytes,
        newest_mtime_secs: newest_mtime,
        age_days,
    }
}
