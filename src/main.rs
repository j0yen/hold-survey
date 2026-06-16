//! hold-survey — read-only measurement of Rust dep-build redundancy.

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};

use hold_survey::{SurveyOptions, emit, run_survey};

/// Measure Rust dependency-build redundancy across a fleet of repos.
///
/// Walks repos under configured roots, parses each Cargo.lock, sizes
/// each repo's target/ directory, and estimates how many bytes could be
/// saved by sharing a single build cache. Writes nothing; modifies nothing.
#[derive(Debug, Parser)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Root directory to scan. Can be specified multiple times.
    /// Defaults to ~/wintermute.
    #[arg(long, short = 'r', value_name = "DIR")]
    root: Vec<String>,

    /// Output format.
    #[arg(long, default_value = "json")]
    format: Format,

    /// Fixed RFC 3339 timestamp to use for scanned_at (for deterministic output).
    /// Overrides the HOLD_SCANNED_AT environment variable.
    #[arg(long, value_name = "RFC3339", env = "HOLD_SCANNED_AT")]
    scanned_at: Option<String>,
}

/// Output format for the survey.
#[derive(Debug, Clone, ValueEnum)]
enum Format {
    /// Machine-readable JSON (default).
    Json,
    /// Human-readable table.
    Table,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let roots = if args.root.is_empty() {
        vec!["~/wintermute".to_owned()]
    } else {
        args.root
    };

    let scanned_at = args
        .scanned_at
        .unwrap_or_else(|| {
            // Best-effort wall-clock; non-deterministic without --scanned-at
            chrono_now()
        });

    let opts = SurveyOptions {
        roots,
        scanned_at,
        hot_package_limit: 10,
    };

    let survey = run_survey(&opts).context("survey failed")?;

    match args.format {
        Format::Json => {
            let json = emit::emit_json(&survey).context("JSON serialization failed")?;
            println!("{json}");
        }
        Format::Table => {
            let table = emit::emit_table(&survey);
            print!("{table}");
        }
    }

    Ok(())
}

/// Return the current UTC time as RFC 3339, without pulling in chrono.
fn chrono_now() -> String {
    // Use the system date command for a dependency-free timestamp.
    // Falls back to a static string if it fails.
    std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_owned())
}
