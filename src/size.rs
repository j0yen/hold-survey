//! Size measurement for `target/` directories.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::WalkDir;

use crate::Repo;

/// Measure the `target/` directory of a repo in-place.
///
/// Sets `target_bytes`, `dep_build_bytes`, `incremental_bytes`,
/// `newest_mtime_secs`, and `age_days` on the repo.
pub fn measure_target(repo: &mut Repo) {
    let target = Path::new(&repo.path).join("target");
    if !target.exists() {
        return;
    }

    let mut total: u64 = 0;
    let mut dep_bytes: u64 = 0;
    let mut inc_bytes: u64 = 0;
    let mut newest_mtime: Option<i64> = None;

    for entry in WalkDir::new(&target)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let metadata = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };

        if !metadata.is_file() {
            continue;
        }

        let file_size = metadata.len();
        total += file_size;

        // Update newest mtime
        if let Ok(mtime) = metadata.modified() {
            if let Ok(dur) = mtime.duration_since(UNIX_EPOCH) {
                #[allow(clippy::cast_possible_truncation)]
                let secs = dur.as_secs() as i64;
                match newest_mtime {
                    None => newest_mtime = Some(secs),
                    Some(prev) if secs > prev => newest_mtime = Some(secs),
                    _ => {}
                }
            }
        }

        // Classify by parent path segment
        let path_str = entry.path().to_string_lossy();
        if is_under_deps(&path_str, &target.to_string_lossy()) {
            dep_bytes += file_size;
        } else if is_under_incremental(&path_str, &target.to_string_lossy()) {
            inc_bytes += file_size;
        }
    }

    repo.target_bytes = total;
    repo.dep_build_bytes = dep_bytes;
    repo.incremental_bytes = inc_bytes;
    repo.newest_mtime_secs = newest_mtime;

    // Compute age_days relative to now
    if let Some(newest) = newest_mtime {
        if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
            #[allow(clippy::cast_possible_truncation)]
            let now_secs = now.as_secs() as i64;
            let delta = now_secs.saturating_sub(newest);
            #[allow(clippy::cast_precision_loss)]
            let days = delta as f64 / 86_400.0;
            repo.age_days = Some(days);
        }
    }
}

/// Returns true if `path_str` is under a `target/*/deps` directory.
fn is_under_deps(path_str: &str, target_prefix: &str) -> bool {
    // We look for target/<something>/deps/ in the path
    let rel = path_str.strip_prefix(target_prefix).unwrap_or(path_str);
    // rel should start with / then profile name then /deps/
    is_under_segment(rel, "deps")
}

/// Returns true if `path_str` is under a `target/*/incremental` directory.
fn is_under_incremental(path_str: &str, target_prefix: &str) -> bool {
    let rel = path_str.strip_prefix(target_prefix).unwrap_or(path_str);
    is_under_segment(rel, "incremental")
}

/// Check if a relative path (starting from inside target/) has a segment equal to `seg`
/// at depth 2 (i.e., `/<profile>/<seg>/...`).
fn is_under_segment(rel: &str, seg: &str) -> bool {
    // rel = "/<profile>/deps/..." or "/debug/deps/..."
    let parts: Vec<&str> = rel.trim_start_matches('/').splitn(3, '/').collect();
    parts.get(1).map_or(false, |s| *s == seg)
}
