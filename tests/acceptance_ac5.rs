//! AC5: The tool writes no files and modifies no config (fixture-tree checksum
//! is unchanged after a run).

use hold_survey::{SurveyOptions, run_survey};
use tempfile::TempDir;
use std::fs;
use std::collections::HashMap;

fn make_simple_fixture() -> TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    let repo_dir = root.join("myrepo");
    fs::create_dir_all(repo_dir.join("target/debug/deps")).expect("mkdir");
    fs::write(
        repo_dir.join("Cargo.toml"),
        "[package]\nname = \"myrepo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("write Cargo.toml");
    fs::write(
        repo_dir.join("Cargo.lock"),
        "[metadata]\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
    )
    .expect("write lock");
    fs::write(
        repo_dir.join("target/debug/deps/libfoo.rlib"),
        b"fake artifact content",
    )
    .expect("write fake dep");

    tmp
}

/// Collect a map of (relative_path → (file_size, file_contents_hash)) for all files under `root`.
fn snapshot_tree(root: &std::path::Path) -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .into_owned();
        let content = fs::read(entry.path()).unwrap_or_default();
        let size = content.len() as u64;
        // Simple checksum: sum of bytes XOR with FNV-ish hash
        let hash = content.iter().fold(0u64, |acc, &b| {
            acc.wrapping_mul(31).wrapping_add(b as u64)
        });
        map.insert(rel, (size, hash));
    }
    map
}

#[test]
fn tool_writes_nothing() {
    let tmp = make_simple_fixture();
    let root_str = tmp.path().to_string_lossy().into_owned();

    let before = snapshot_tree(tmp.path());

    let opts = SurveyOptions {
        roots: vec![root_str],
        scanned_at: "2026-06-16T00:00:00Z".to_owned(),
        hot_package_limit: 10,
    };

    run_survey(&opts).expect("survey failed");

    let after = snapshot_tree(tmp.path());

    assert_eq!(
        before, after,
        "fixture tree was modified by hold-survey run"
    );
}
