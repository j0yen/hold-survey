//! AC8: Missing/unparseable Cargo.lock in one repo is reported in a warnings
//! array and does not abort the scan of the others.

use hold_survey::{SurveyOptions, run_survey};
use tempfile::TempDir;
use std::fs;

fn make_fixture_with_missing_lock() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    // Repo 1: good Cargo.lock
    {
        let repo_dir = root.join("good-repo");
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            "[package]\nname = \"good-repo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("Cargo.toml");
        fs::write(
            repo_dir.join("Cargo.lock"),
            "[metadata]\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
        )
        .expect("lock");
        fs::write(
            repo_dir.join("target/debug/deps/libfake.rlib"),
            vec![0u8; 512 * 1024],
        )
        .expect("fake dep");
    }

    // Repo 2: no Cargo.lock
    {
        let repo_dir = root.join("no-lock-repo");
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            "[package]\nname = \"no-lock-repo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("Cargo.toml");
        // Intentionally NO Cargo.lock
        fs::write(
            repo_dir.join("target/debug/deps/libother.rlib"),
            vec![0u8; 256 * 1024],
        )
        .expect("fake dep");
    }

    // Repo 3: unparseable Cargo.lock
    {
        let repo_dir = root.join("bad-lock-repo");
        fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
        fs::write(
            repo_dir.join("Cargo.toml"),
            "[package]\nname = \"bad-lock-repo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("Cargo.toml");
        fs::write(
            repo_dir.join("Cargo.lock"),
            "THIS IS NOT VALID TOML %%% [[[\n",
        )
        .expect("bad lock");
    }

    tmp
}

#[test]
fn missing_lock_warns_but_continues() {
    let tmp = make_fixture_with_missing_lock();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    // Must not panic or return error
    let survey = run_survey(&opts).expect("survey should succeed despite missing locks");

    // Should have found all 3 repos
    assert!(
        survey.summary.repo_count >= 3,
        "expected ≥3 repos; got {}",
        survey.summary.repo_count
    );

    // Warnings should mention the problematic repos
    assert!(
        !survey.warnings.is_empty(),
        "warnings should be non-empty when Cargo.lock is missing or unparseable"
    );

    let warning_text = survey.warnings.join("\n");
    let has_missing = warning_text.contains("not found") || warning_text.contains("Cargo.lock");
    assert!(
        has_missing,
        "warnings should mention missing/bad Cargo.lock; got: {:?}",
        survey.warnings
    );

    // The good repo should still appear in results
    let good_repo = survey.repos.iter().find(|r| {
        r.name.as_deref() == Some("good-repo")
    });
    assert!(
        good_repo.is_some(),
        "good-repo should still appear in repos despite other repos having bad locks"
    );
}
