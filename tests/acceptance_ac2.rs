//! AC2: Against a fixture tree of ≥3 fake repos with overlapping locked packages,
//! the JSON summary.estimated_reclaimable_bytes > 0 and equals
//! sum_dep_build_bytes - estimated_union_bytes.

use hold_survey::{SurveyOptions, run_survey};
use tempfile::TempDir;
use std::fs;

fn make_fixture_tree() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    // Three repos, each with Cargo.toml + Cargo.lock + target/debug/deps
    let shared_pkgs = r#"
[[package]]
name = "serde"
version = "1.0.197"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "anyhow"
version = "1.0.80"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

    for (i, extra_pkg) in [
        "\n[[package]]\nname = \"alpha-only\"\nversion = \"0.1.0\"\n",
        "\n[[package]]\nname = \"beta-only\"\nversion = \"0.2.0\"\n",
        "\n[[package]]\nname = \"gamma-only\"\nversion = \"0.3.0\"\n",
    ]
    .iter()
    .enumerate()
    {
        let repo_dir = root.join(format!("repo{}", i + 1));
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("create deps dir");

        fs::write(
            repo_dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"repo{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                i + 1
            ),
        )
        .expect("write Cargo.toml");

        let lock_content = format!("[metadata]\n{}{}", shared_pkgs, extra_pkg);
        fs::write(repo_dir.join("Cargo.lock"), lock_content).expect("write Cargo.lock");

        // 5 MiB of dep files
        for j in 0..5u32 {
            fs::write(
                repo_dir.join(format!("target/debug/deps/libfake{j}.rlib")),
                vec![0u8; 1024 * 1024],
            )
            .expect("write fake dep file");
        }
    }

    tmp
}

#[test]
fn reclaimable_bytes_positive_and_consistent() {
    let tmp = make_fixture_tree();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    let survey = run_survey(&opts).expect("survey failed");

    let s = &survey.summary;
    assert!(
        s.repo_count >= 3,
        "expected ≥3 repos, got {}",
        s.repo_count
    );
    assert!(
        s.sum_dep_build_bytes > 0,
        "sum_dep_build_bytes should be > 0"
    );
    assert!(
        s.estimated_reclaimable_bytes > 0,
        "estimated_reclaimable_bytes should be > 0 (shared serde+anyhow)"
    );
    assert_eq!(
        s.estimated_reclaimable_bytes,
        s.sum_dep_build_bytes.saturating_sub(s.estimated_union_bytes),
        "reclaimable must equal sum - union"
    );
}
