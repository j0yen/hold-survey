//! Output formatting: JSON (default) and table (--format table).

use humansize::{BINARY, format_size};

use crate::{HotPackage, Survey};

/// Emit the survey as a JSON string.
///
/// # Errors
///
/// Returns an error if serialization fails (should not happen with well-formed data).
pub fn emit_json(survey: &Survey) -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(survey)?)
}

/// Emit a human-readable table summary.
pub fn emit_table(survey: &Survey) -> String {
    let mut out = String::new();

    let s = &survey.summary;

    out.push_str("=== hold-survey: Rust dep-build redundancy estimate ===\n\n");

    out.push_str(&format!(
        "Repos scanned:          {}\n",
        s.repo_count
    ));
    out.push_str(&format!(
        "Total target/ bytes:    {}\n",
        format_size(s.total_target_bytes, BINARY)
    ));
    out.push_str(&format!(
        "Sum dep-build bytes:    {}\n",
        format_size(s.sum_dep_build_bytes, BINARY)
    ));
    out.push_str(&format!(
        "Estimated union bytes:  {}\n",
        format_size(s.estimated_union_bytes, BINARY)
    ));
    out.push_str(&format!(
        "Estimated reclaimable:  {} (sum → union)\n",
        format_size(s.estimated_reclaimable_bytes, BINARY)
    ));

    if let Some(pct) = s.disk_used_pct {
        out.push_str(&format!("Disk used:              {pct:.0}%\n"));
    }
    if let Some(free) = s.disk_free_bytes {
        out.push_str(&format!(
            "Disk free:              {}\n",
            format_size(free, BINARY)
        ));
    }

    out.push('\n');
    out.push_str(&format!("Scanned at:             {}\n", s.scanned_at));

    // Toolchain buckets
    if !s.toolchain_buckets.is_empty() {
        out.push_str("\n--- Toolchain buckets ---\n");
        let mut buckets: Vec<(&String, _)> = s.toolchain_buckets.iter().collect();
        buckets.sort_by_key(|(k, _)| *k);
        for (tc, b) in buckets {
            out.push_str(&format!(
                "  {tc}: {} repos, sum={}, union={}, reclaimable={}\n",
                b.repo_count,
                format_size(b.sum_dep_bytes, BINARY),
                format_size(b.estimated_union_bytes, BINARY),
                format_size(b.estimated_reclaimable_bytes, BINARY),
            ));
        }
    }

    // Hot packages
    if !survey.hot_packages.is_empty() {
        out.push_str("\n--- Top hot packages (most redundancy) ---\n");
        out.push_str(&format!(
            "  {:<30} {:<12} {:>6}  {}\n",
            "Package", "Version", "Repos", "Est. redundant"
        ));
        out.push_str(&format!("  {}\n", "-".repeat(70)));
        for pkg in survey.hot_packages.iter().take(10) {
            out.push_str(&format_hot_package(pkg));
        }
    }

    if !survey.warnings.is_empty() {
        out.push_str(&format!("\n--- Warnings ({}) ---\n", survey.warnings.len()));
        for w in &survey.warnings {
            out.push_str(&format!("  ! {w}\n"));
        }
    }

    out
}

fn format_hot_package(pkg: &HotPackage) -> String {
    format!(
        "  {:<30} {:<12} {:>6}  {}\n",
        truncate(&pkg.name, 30),
        truncate(&pkg.version, 12),
        pkg.repo_multiplicity,
        format_size(pkg.estimated_redundant_bytes, BINARY),
    )
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        s
    } else {
        &s[..max]
    }
}
