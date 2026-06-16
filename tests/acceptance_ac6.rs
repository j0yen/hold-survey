//! AC6: With --scanned-at fixed, output is byte-identical across two runs.

use hold_survey::{SurveyOptions, run_survey};
use tempfile::TempDir;
use std::fs;

fn make_fixture() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    for i in 0..2usize {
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
        fs::write(
            repo_dir.join("Cargo.lock"),
            "[metadata]\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
        )
        .expect("lock");
        fs::write(
            repo_dir.join("target/debug/deps/libfake.rlib"),
            vec![42u8; 512 * 1024],
        )
        .expect("fake dep");
    }

    tmp
}

#[test]
fn deterministic_with_fixed_scanned_at() {
    let tmp = make_fixture();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let opts = SurveyOptions {
        roots: vec![root_str.clone()],
        scanned_at: "2026-01-01T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    let survey1 = run_survey(&opts).expect("first run");
    let survey2 = run_survey(&opts).expect("second run");

    let json1 = serde_json::to_string(&survey1).expect("serialize 1");
    let json2 = serde_json::to_string(&survey2).expect("serialize 2");

    assert_eq!(
        json1, json2,
        "output should be byte-identical across two runs with fixed --scanned-at"
    );
}
