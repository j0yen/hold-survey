use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;

mod dedup;
mod discover;
mod emit;
mod locks;
mod size;

#[derive(Parser, Debug)]
#[command(name = "hold-survey", about = "Measure Cargo dependency duplication across the fleet")]
struct Cli {
    /// Root directories to scan (repeatable; default ~/wintermute)
    #[arg(long, value_name = "DIR")]
    root: Vec<PathBuf>,

    /// Output format: json (default) or table
    #[arg(long, default_value = "json")]
    format: String,

    /// Deterministic timestamp (RFC3339) for reproducible output; also read from HOLD_SCANNED_AT env var
    #[arg(long, value_name = "RFC3339")]
    scanned_at: Option<String>,
}

fn main() -> Result<()> {
    sigpipe::reset();

    let mut cli = Cli::parse();

    // Fall back to env var for scanned_at
    if cli.scanned_at.is_none() {
        cli.scanned_at = std::env::var("HOLD_SCANNED_AT").ok();
    }

    // Default root to ~/wintermute
    if cli.root.is_empty() {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        cli.root.push(PathBuf::from(home).join("wintermute"));
    }

    let repos = discover::find_repos(&cli.root)?;
    let lock_data = locks::parse_all(&repos);
    let size_data = size::measure_all(&repos);
    let dedup_result = dedup::compute(&repos, &lock_data, &size_data);
    let report = emit::build_report(
        &repos,
        &lock_data,
        &size_data,
        &dedup_result,
        cli.scanned_at.as_deref(),
    );

    match cli.format.as_str() {
        "table" => emit::print_table(&report),
        _ => {
            let out = serde_json::to_string_pretty(&report)?;
            println!("{}", out);
        }
    }

    Ok(())
}
