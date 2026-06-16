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
        r#"
[[package]]
name = "alpha-only"
version = "0.1.0"
"#,
        r#"
[[package]]
name = "beta-only"
version = "0.2.0"
"#,
        r#"
[[package]]
name = "gamma-only"
version = "0.3.0"
"#,
    ]
    .iter()
    .enumerate()
    {
        let repo_dir = root.join(format!("repo{}", i + 1));
        fs::create_dir_all(repo_dir.join("target/debug/deps"))
            .expect("create deps dir");

        // Cargo.toml
        fs::write(
            repo_dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"repo{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                i + 1
            ),
        )
        .expect("write Cargo.toml");

        // Cargo.lock with shared packages + one unique package
        let lock_content = format!(
            "[metadata]\n\n{}{}",
            shared_pkgs, extra_pkg
        );
        fs::write(repo_dir.join("Cargo.lock"), lock_content)
            .expect("write Cargo.lock");

        // Create fake dep files so dep_build_bytes > 0
        for j in 0..5u32 {
            let file_path = repo_dir.join(format!("target/debug/deps/libfake{j}.rlib"));
            // 1 MiB each file
            fs::write(&file_path, vec![0u8; 1024 * 1024])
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
