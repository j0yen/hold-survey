//! AC4: repos[].toolchain reflects a fixture rust-toolchain.toml; repos with
//! differing toolchains land in distinct summary.toolchain_buckets and their
//! dep bytes are NOT deduplicated against each other.

use hold_survey::{SurveyOptions, run_survey};
use tempfile::TempDir;
use std::fs;

fn make_fixture_tree() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    let shared_lock = r#"[metadata]

[[package]]
name = "serde"
version = "1.0.197"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

    // Repo A: toolchain 1.85.0
    {
        let repo_dir = root.join("repo-185");
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            "[package]\nname = \"repo-185\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write Cargo.toml");
        fs::write(repo_dir.join("Cargo.lock"), shared_lock).expect("write lock");
        fs::write(
            repo_dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.85.0\"\n",
        )
        .expect("write toolchain");
        fs::write(
            repo_dir.join("target/debug/deps/libfake185.rlib"),
            vec![0u8; 1024 * 1024],
        )
        .expect("write fake dep");
    }

    // Repo B: toolchain 1.88.0
    {
        let repo_dir = root.join("repo-188");
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            "[package]\nname = \"repo-188\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write Cargo.toml");
        fs::write(repo_dir.join("Cargo.lock"), shared_lock).expect("write lock");
        fs::write(
            repo_dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.88.0\"\n",
        )
        .expect("write toolchain");
        fs::write(
            repo_dir.join("target/debug/deps/libfake188.rlib"),
            vec![0u8; 1024 * 1024],
        )
        .expect("write fake dep");
    }

    tmp
}

#[test]
fn toolchain_reflected_and_buckets_separate() {
    let tmp = make_fixture_tree();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    let survey = run_survey(&opts).expect("survey failed");

    // Both repos should appear with correct toolchains
    let repo_185 = survey.repos.iter().find(|r| r.name == "repo-185");
    let repo_188 = survey.repos.iter().find(|r| r.name == "repo-188");

    assert!(repo_185.is_some(), "repo-185 not found in repos");
    assert!(repo_188.is_some(), "repo-188 not found in repos");

    assert_eq!(
        repo_185.expect("checked").toolchain,
        "1.85.0",
        "repo-185 toolchain should be 1.85.0"
    );
    assert_eq!(
        repo_188.expect("checked").toolchain,
        "1.88.0",
        "repo-188 toolchain should be 1.88.0"
    );

    // Both toolchains should appear as distinct buckets
    let buckets = &survey.summary.toolchain_buckets;
    let has_185 = buckets.iter().any(|b| b.toolchain == "1.85.0");
    let has_188 = buckets.iter().any(|b| b.toolchain == "1.88.0");

    assert!(
        has_185,
        "toolchain_buckets should contain 1.85.0; got: {:?}",
        buckets.iter().map(|b| &b.toolchain).collect::<Vec<_>>()
    );
    assert!(
        has_188,
        "toolchain_buckets should contain 1.88.0; got: {:?}",
        buckets.iter().map(|b| &b.toolchain).collect::<Vec<_>>()
    );

    // Each bucket should have exactly 1 repo
    let b185 = buckets.iter().find(|b| b.toolchain == "1.85.0").expect("1.85.0 bucket");
    let b188 = buckets.iter().find(|b| b.toolchain == "1.88.0").expect("1.88.0 bucket");

    assert_eq!(b185.repo_count, 1, "bucket 1.85.0 should have 1 repo");
    assert_eq!(b188.repo_count, 1, "bucket 1.88.0 should have 1 repo");

    // Within a single-repo bucket, reclaimable should be 0 (nothing to dedup)
    assert_eq!(
        b185.estimated_reclaimable_bytes, 0,
        "single-repo bucket 1.85.0 should have 0 reclaimable"
    );
    assert_eq!(
        b188.estimated_reclaimable_bytes, 0,
        "single-repo bucket 1.88.0 should have 0 reclaimable"
    );
}
