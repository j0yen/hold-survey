//! AC1: `hold-survey --help` lists --root, --format, --scanned-at; exits 0.

use std::process::Command;

fn binary_path() -> std::path::PathBuf {
    // Locate the binary next to the test binary in target/debug/
    let mut p = std::env::current_exe()
        .unwrap_or_else(|_| std::path::PathBuf::from("target/debug/hold-survey"));
    p.pop(); // remove test binary filename
    // If we're in deps/, go up one more
    if p.ends_with("deps") {
        p.pop();
    }
    p.push("hold-survey");
    p
}

#[test]
fn help_exits_zero_and_lists_flags() {
    let bin = binary_path();

    // Try running the binary directly; fall back to `cargo run -- --help`
    let output = if bin.exists() {
        Command::new(&bin)
            .arg("--help")
            .output()
            .expect("failed to run hold-survey --help")
    } else {
        Command::new("cargo")
            .args(["run", "--quiet", "--", "--help"])
            .current_dir(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            )
            .output()
            .expect("failed to run cargo run -- --help")
    };

    assert!(
        output.status.success(),
        "hold-survey --help exited non-zero: {:?}",
        output.status
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}{stderr}");

    assert!(
        combined.contains("--root") || combined.contains("-r") || combined.contains("root"),
        "--root flag not found in help output:\n{combined}"
    );
    assert!(
        combined.contains("--format") || combined.contains("format"),
        "--format flag not found in help output:\n{combined}"
    );
    assert!(
        combined.contains("--scanned-at") || combined.contains("scanned-at") || combined.contains("scanned_at"),
        "--scanned-at flag not found in help output:\n{combined}"
    );
}
