//! AC7: --format table prints the headline `sum → union (reclaimable)` line
//! and the top-10 hot_packages; exits 0.

use hold_survey::{SurveyOptions, Survey, emit, run_survey};
use tempfile::TempDir;
use std::fs;

fn make_fixture() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    let shared_lock = r#"[metadata]

[[package]]
name = "serde"
version = "1.0.197"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

    for i in 0..3usize {
        let repo_dir = root.join(format!("repo{}", i + 1));
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"repo{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                i + 1
            ),
        )
        .expect("Cargo.toml");
        fs::write(repo_dir.join("Cargo.lock"), shared_lock).expect("lock");
        fs::write(
            repo_dir.join("target/debug/deps/libfake.rlib"),
            vec![0u8; 1024 * 1024],
        )
        .expect("fake dep");
    }

    tmp
}

#[test]
fn table_format_contains_headline_and_packages() {
    let tmp = make_fixture();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    let survey = run_survey(&opts).expect("survey failed");
    let table = emit::emit_table(&survey);

    // Must contain the headline "sum → union" style line
    assert!(
        table.contains("sum") && table.contains("union") && table.contains("reclaimable"),
        "table output should contain sum/union/reclaimable headline; got:\n{table}"
    );

    // Must mention hot packages section when packages exist
    if !survey.hot_packages.is_empty() {
        assert!(
            table.contains("hot packages") || table.contains("Top hot"),
            "table should mention hot packages; got:\n{table}"
        );
    }

    // Should contain serde (the shared package)
    assert!(
        table.contains("serde"),
        "table should list serde as a hot package; got:\n{table}"
    );
}
