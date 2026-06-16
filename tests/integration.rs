use std::fs;
use std::path::Path;
use std::process::Command;

fn hold_survey_bin() -> std::path::PathBuf {
    // Build path relative to Cargo's output
    let mut p = std::env::current_exe().expect("current_exe");
    // strip: target/debug/deps/integration-<hash>
    p.pop(); // hash part
    if p.ends_with("deps") {
        p.pop();
    }
    p.push("hold-survey");
    p
}

/// Create a minimal Cargo.toml (workspace=false, no members)
fn write_cargo_toml(dir: &Path, name: &str) {
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"
"#
        ),
    )
    .unwrap();
}

/// Write a Cargo.lock with given packages (name, version)
fn write_cargo_lock(dir: &Path, packages: &[(&str, &str)]) {
    let mut content = String::from("version = 3\n\n");
    for (name, version) in packages {
        content.push_str(&format!(
            "[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n\n"
        ));
    }
    fs::write(dir.join("Cargo.lock"), content).unwrap();
}

/// Write a rust-toolchain.toml
fn write_toolchain(dir: &Path, channel: &str) {
    fs::write(
        dir.join("rust-toolchain.toml"),
        format!("[toolchain]\nchannel = \"{channel}\"\n"),
    )
    .unwrap();
}

/// Write dummy files in target/debug/deps/ of given total size
fn write_target_deps(dir: &Path, total_bytes: u64) {
    let deps_dir = dir.join("target").join("debug").join("deps");
    fs::create_dir_all(&deps_dir).unwrap();
    let content = vec![b'x'; total_bytes as usize];
    fs::write(deps_dir.join("dummy.rlib"), &content).unwrap();
}

fn run_survey(args: &[&str]) -> (std::process::ExitStatus, String, String) {
    let bin = hold_survey_bin();
    let out = Command::new(&bin)
        .args(args)
        .output()
        .expect("failed to run hold-survey");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn ac1_help_exits_zero() {
    let (status, stdout, _) = run_survey(&["--help"]);
    assert!(status.success(), "help should exit 0");
    assert!(
        stdout.contains("--root") || stdout.contains("--format") || stdout.contains("Measure"),
        "help should mention flags, got: {stdout}"
    );
}

#[test]
fn ac2_reclaimable_positive_and_consistent() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Two repos sharing common packages
    let repo_a = root.join("repo_a");
    let repo_b = root.join("repo_b");
    fs::create_dir_all(&repo_a).unwrap();
    fs::create_dir_all(&repo_b).unwrap();

    write_cargo_toml(&repo_a, "repo-a");
    write_cargo_toml(&repo_b, "repo-b");
    write_toolchain(&repo_a, "1.85");
    write_toolchain(&repo_b, "1.85");

    // Both repos share serde+anyhow, plus each has a unique dep
    write_cargo_lock(
        &repo_a,
        &[("serde", "1.0.0"), ("anyhow", "1.0.0"), ("only_a", "1.0.0")],
    );
    write_cargo_lock(
        &repo_b,
        &[("serde", "1.0.0"), ("anyhow", "1.0.0"), ("only_b", "1.0.0")],
    );

    // 3000 bytes each in deps
    write_target_deps(&repo_a, 3000);
    write_target_deps(&repo_b, 3000);

    let root_str = root.to_str().unwrap();
    let (status, stdout, _stderr) = run_survey(&["--root", root_str]);
    assert!(status.success(), "should exit 0");

    let report: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let sum = report["summary"]["sum_dep_build_bytes"]
        .as_u64()
        .expect("sum_dep_build_bytes");
    let union = report["summary"]["estimated_union_bytes"]
        .as_u64()
        .expect("estimated_union_bytes");
    let reclaimable = report["summary"]["estimated_reclaimable_bytes"]
        .as_u64()
        .expect("estimated_reclaimable_bytes");

    assert_eq!(
        reclaimable,
        sum.saturating_sub(union),
        "reclaimable must equal sum - union"
    );
    assert!(reclaimable > 0, "shared packages should yield reclaimable > 0");
}

#[test]
fn ac3_shared_package_in_hot_packages() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let repo_a = root.join("repo_a");
    let repo_b = root.join("repo_b");
    let repo_c = root.join("repo_c");
    fs::create_dir_all(&repo_a).unwrap();
    fs::create_dir_all(&repo_b).unwrap();
    fs::create_dir_all(&repo_c).unwrap();

    for (dir, name) in [(&repo_a, "repo-a"), (&repo_b, "repo-b"), (&repo_c, "repo-c")] {
        write_cargo_toml(dir, name);
        write_toolchain(dir, "1.85");
        write_cargo_lock(dir, &[("shared-dep", "2.0.0"), ("unique", "1.0.0")]);
        write_target_deps(dir, 9000);
    }

    let root_str = root.to_str().unwrap();
    let (status, stdout, _) = run_survey(&["--root", root_str]);
    assert!(status.success());

    let report: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let hot = report["hot_packages"].as_array().expect("hot_packages array");

    let found = hot.iter().find(|p| p["name"].as_str() == Some("shared-dep"));
    assert!(
        found.is_some(),
        "shared-dep should appear in hot_packages; got: {hot:?}"
    );
    let multiplicity = found.unwrap()["repo_multiplicity"].as_u64().unwrap_or(0);
    assert_eq!(multiplicity, 3, "shared-dep should appear in 3 repos");
}

#[test]
fn ac4_different_toolchains_separate_buckets() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let repo_old = root.join("repo_old");
    let repo_new = root.join("repo_new");
    fs::create_dir_all(&repo_old).unwrap();
    fs::create_dir_all(&repo_new).unwrap();

    write_cargo_toml(&repo_old, "repo-old");
    write_cargo_toml(&repo_new, "repo-new");
    write_toolchain(&repo_old, "1.85");
    write_toolchain(&repo_new, "1.88");

    write_cargo_lock(&repo_old, &[("serde", "1.0.0")]);
    write_cargo_lock(&repo_new, &[("serde", "1.0.0")]);
    write_target_deps(&repo_old, 1000);
    write_target_deps(&repo_new, 1000);

    let root_str = root.to_str().unwrap();
    let (status, stdout, _) = run_survey(&["--root", root_str]);
    assert!(status.success());

    let report: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let buckets = report["summary"]["toolchain_buckets"]
        .as_array()
        .expect("toolchain_buckets");

    assert_eq!(buckets.len(), 2, "should have 2 toolchain buckets");
    let toolchains: Vec<&str> = buckets
        .iter()
        .filter_map(|b| b["toolchain"].as_str())
        .collect();
    assert!(
        toolchains.contains(&"1.85"),
        "should have 1.85 bucket"
    );
    assert!(
        toolchains.contains(&"1.88"),
        "should have 1.88 bucket"
    );
}

#[test]
fn ac5_no_files_written_by_scan() {
    use std::collections::HashMap;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let repo = root.join("repo_a");
    fs::create_dir_all(&repo).unwrap();
    write_cargo_toml(&repo, "repo-a");
    write_toolchain(&repo, "1.85");
    write_cargo_lock(&repo, &[("serde", "1.0.0")]);
    write_target_deps(&repo, 500);

    // Collect checksums before
    fn collect_checksums(dir: &Path) -> HashMap<std::path::PathBuf, u64> {
        let mut map = HashMap::new();
        for entry in walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            map.insert(entry.path().to_path_buf(), size);
        }
        map
    }

    let before = collect_checksums(root);

    let root_str = root.to_str().unwrap();
    let (status, _, _) = run_survey(&["--root", root_str]);
    assert!(status.success());

    let after = collect_checksums(root);
    assert_eq!(
        before, after,
        "scan should not write any files to the fixture tree"
    );
}

#[test]
fn ac6_deterministic_with_scanned_at() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let repo = root.join("repo_a");
    fs::create_dir_all(&repo).unwrap();
    write_cargo_toml(&repo, "repo-a");
    write_toolchain(&repo, "1.85");
    write_cargo_lock(&repo, &[("serde", "1.0.0")]);
    write_target_deps(&repo, 500);

    let root_str = root.to_str().unwrap();
    let ts = "2024-01-01T00:00:00Z";

    let (_, out1, _) = run_survey(&["--root", root_str, "--scanned-at", ts]);
    let (_, out2, _) = run_survey(&["--root", root_str, "--scanned-at", ts]);

    // Parse both, compare summary (age_days will differ across runs without fixed ts)
    let r1: serde_json::Value = serde_json::from_str(&out1).expect("JSON 1");
    let r2: serde_json::Value = serde_json::from_str(&out2).expect("JSON 2");

    assert_eq!(
        r1["summary"]["scanned_at"],
        r2["summary"]["scanned_at"],
        "scanned_at must be stable"
    );
    assert_eq!(
        r1["summary"]["estimated_reclaimable_bytes"],
        r2["summary"]["estimated_reclaimable_bytes"],
        "reclaimable bytes should be deterministic"
    );
    assert_eq!(
        r1["summary"]["scanned_at"].as_str(),
        Some(ts),
        "scanned_at must match the provided value"
    );
}

#[test]
fn ac7_table_format_prints_headline() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let repo = root.join("repo_a");
    fs::create_dir_all(&repo).unwrap();
    write_cargo_toml(&repo, "repo-a");
    write_toolchain(&repo, "1.85");
    write_cargo_lock(&repo, &[("serde", "1.0.0")]);
    write_target_deps(&repo, 1000);

    let root_str = root.to_str().unwrap();
    let (status, stdout, _) = run_survey(&["--root", root_str, "--format", "table"]);
    assert!(status.success());
    assert!(
        stdout.contains("reclaimable"),
        "table should contain 'reclaimable'; got: {stdout}"
    );
}

#[test]
fn ac8_missing_lock_warns_but_doesnt_abort() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // repo_a has a lock, repo_b does not
    let repo_a = root.join("repo_a");
    let repo_b = root.join("repo_b");
    fs::create_dir_all(&repo_a).unwrap();
    fs::create_dir_all(&repo_b).unwrap();

    write_cargo_toml(&repo_a, "repo-a");
    write_cargo_toml(&repo_b, "repo-b");
    write_toolchain(&repo_a, "1.85");
    write_toolchain(&repo_b, "1.85");
    write_cargo_lock(&repo_a, &[("serde", "1.0.0")]);
    // No Cargo.lock for repo_b
    write_target_deps(&repo_b, 500);

    let root_str = root.to_str().unwrap();
    let (status, stdout, _) = run_survey(&["--root", root_str]);
    assert!(status.success(), "missing lock file should not abort");

    let report: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let warnings = report["warnings"].as_array().expect("warnings array");
    assert!(
        !warnings.is_empty(),
        "missing Cargo.lock should produce a warning"
    );
    let warning_str = warnings[0].as_str().unwrap_or("");
    assert!(
        warning_str.contains("repo_b") || warning_str.contains("Cargo.lock"),
        "warning should mention the problem; got: {warning_str}"
    );
}
