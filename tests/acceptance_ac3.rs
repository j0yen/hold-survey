//! AC3: A package locked in all fixture repos appears in hot_packages with
//! repo_multiplicity equal to the repo count.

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

[[package]]
name = "tokio"
version = "1.37.0"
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
        // 2 MiB dep bytes
        fs::write(
            repo_dir.join("target/debug/deps/libfake.rlib"),
            vec![0u8; 2 * 1024 * 1024],
        )
        .expect("fake dep");
    }

    tmp
}

#[test]
fn hot_package_multiplicity_equals_repo_count() {
    let tmp = make_fixture_tree();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    let survey = run_survey(&opts).expect("survey failed");

    let serde_entry = survey
        .hot_packages
        .iter()
        .find(|p| p.name == "serde" && p.version == "1.0.197");

    assert!(
        serde_entry.is_some(),
        "serde 1.0.197 not found in hot_packages; got: {:?}",
        survey
            .hot_packages
            .iter()
            .map(|p| format!("{}@{}", p.name, p.version))
            .collect::<Vec<_>>()
    );

    let serde = serde_entry.expect("already checked above");
    assert_eq!(
        serde.repo_multiplicity,
        survey.summary.repo_count,
        "serde repo_multiplicity ({}) should equal repo_count ({})",
        serde.repo_multiplicity,
        survey.summary.repo_count
    );
}
