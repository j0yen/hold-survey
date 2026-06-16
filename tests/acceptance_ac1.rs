//! AC1: `hold-survey --help` lists --root, --format, --scanned-at; exits 0.

use std::process::Command;

fn binary_path() -> std::path::PathBuf {
    let mut p = std::env::current_exe()
        .unwrap_or_else(|_| std::path::PathBuf::from("target/debug/hold-survey"));
    // current_exe is the test binary; walk up to find the crate binary
    p.pop(); // deps/
    p.pop(); // debug/
    p.push("hold-survey");
    p
}

#[test]
fn help_exits_zero_and_lists_flags() {
    let bin = binary_path();
    let output = Command::new(&bin)
        .arg("--help")
        .output()
        .unwrap_or_else(|_| {
            // Try cargo run fallback
            std::process::Command::new("cargo")
                .args(["run", "--quiet", "--", "--help"])
                .output()
                .expect("failed to run hold-survey --help")
        });

    assert!(
        output.status.success(),
        "hold-survey --help exited non-zero: {:?}",
        output.status
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}{stderr}");

    assert!(
        combined.contains("--root") || combined.contains("-r"),
        "--root flag not found in help output:\n{combined}"
    );
    assert!(
        combined.contains("--format"),
        "--format flag not found in help output:\n{combined}"
    );
    assert!(
        combined.contains("--scanned-at"),
        "--scanned-at flag not found in help output:\n{combined}"
    );
}
