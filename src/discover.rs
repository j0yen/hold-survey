//! Discover Cargo repos under the configured root directories.

use std::path::Path;

use anyhow::Result;
use walkdir::WalkDir;

use crate::{LockedPackage, Repo};

/// Find every directory containing a `Cargo.toml` under the given roots.
///
/// Each discovered directory becomes a `Repo`. The `locked_packages` field is
/// populated by parsing `Cargo.lock` if present. The `toolchain` is read from
/// `rust-toolchain.toml` or `rust-toolchain` if present; otherwise "default".
///
/// Warnings (e.g., missing or unparseable `Cargo.lock`) are appended to `warnings`.
///
/// # Errors
///
/// Returns an error only if a root path cannot be read at all. Per-repo
/// errors are recorded as warnings, not propagated.
pub fn discover_repos(roots: &[String], warnings: &mut Vec<String>) -> Result<Vec<Repo>> {
    let mut repos: Vec<Repo> = Vec::new();

    for root in roots {
        let root_path = shellexpand::tilde(root);
        let root_path = root_path.as_ref();

        for entry in WalkDir::new(root_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                // Prune target/ directories to avoid re-entering build outputs
                // and avoid recursing into nested workspaces found inside targets.
                let name = e.file_name().to_string_lossy();
                e.file_type().is_dir() && name != "target" && !name.starts_with('.')
            })
        {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    warnings.push(format!("walkdir error: {err}"));
                    continue;
                }
            };

            let cargo_toml = entry.path().join("Cargo.toml");
            if !cargo_toml.exists() {
                continue;
            }

            let dir = entry.path();
            let repo = build_repo(dir, warnings);
            repos.push(repo);
        }
    }

    Ok(repos)
}

fn build_repo(dir: &Path, warnings: &mut Vec<String>) -> Repo {
    let path_str = dir.to_string_lossy().into_owned();

    // Read crate name from Cargo.toml
    let name = read_cargo_name(dir);

    // Read toolchain from rust-toolchain.toml or rust-toolchain
    let toolchain = read_toolchain(dir);

    // Parse Cargo.lock
    let (locked_packages, lock_warning) = parse_cargo_lock(dir);
    if let Some(w) = lock_warning {
        warnings.push(format!("{path_str}: {w}"));
    }

    Repo {
        path: path_str,
        name,
        toolchain,
        target_bytes: 0,
        dep_build_bytes: 0,
        incremental_bytes: 0,
        newest_mtime_secs: None,
        age_days: None,
        locked_packages,
        warning: None,
    }
}

fn read_cargo_name(dir: &Path) -> Option<String> {
    let cargo_toml = dir.join("Cargo.toml");
    let content = std::fs::read_to_string(&cargo_toml).ok()?;
    let doc: toml::Value = content.parse().ok()?;
    doc.get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_owned)
}

fn read_toolchain(dir: &Path) -> String {
    // Try rust-toolchain.toml first
    let toml_path = dir.join("rust-toolchain.toml");
    if let Ok(content) = std::fs::read_to_string(&toml_path) {
        if let Ok(doc) = content.parse::<toml::Value>() {
            if let Some(channel) = doc
                .get("toolchain")
                .and_then(|t| t.get("channel"))
                .and_then(|c| c.as_str())
            {
                return channel.to_owned();
            }
        }
    }

    // Try rust-toolchain (plain file with just the channel name)
    let plain_path = dir.join("rust-toolchain");
    if let Ok(content) = std::fs::read_to_string(&plain_path) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            // Could be TOML format or plain channel name
            if let Ok(doc) = trimmed.parse::<toml::Value>() {
                if let Some(channel) = doc
                    .get("toolchain")
                    .and_then(|t| t.get("channel"))
                    .and_then(|c| c.as_str())
                {
                    return channel.to_owned();
                }
            } else {
                return trimmed.to_owned();
            }
        }
    }

    "default".to_owned()
}

/// Parse Cargo.lock, returning the package list and an optional warning string.
fn parse_cargo_lock(dir: &Path) -> (Vec<LockedPackage>, Option<String>) {
    let lock_path = dir.join("Cargo.lock");
    if !lock_path.exists() {
        return (
            Vec::new(),
            Some("Cargo.lock not found; package set unknown".to_owned()),
        );
    }

    let content = match std::fs::read_to_string(&lock_path) {
        Ok(c) => c,
        Err(err) => {
            return (
                Vec::new(),
                Some(format!("Cargo.lock unreadable: {err}")),
            );
        }
    };

    let doc: toml::Value = match content.parse() {
        Ok(d) => d,
        Err(err) => {
            return (
                Vec::new(),
                Some(format!("Cargo.lock unparseable: {err}")),
            );
        }
    };

    let packages = match doc.get("package").and_then(|p| p.as_array()) {
        Some(pkgs) => pkgs
            .iter()
            .filter_map(|pkg| {
                let name = pkg.get("name")?.as_str()?.to_owned();
                let version = pkg.get("version")?.as_str()?.to_owned();
                let source = pkg
                    .get("source")
                    .and_then(|s| s.as_str())
                    .map(str::to_owned);
                Some(LockedPackage {
                    name,
                    version,
                    source,
                })
            })
            .collect(),
        None => Vec::new(),
    };

    (packages, None)
}

// shellexpand is not in our deps — implement tilde expansion manually
mod shellexpand {
    pub fn tilde(s: &str) -> std::borrow::Cow<'_, str> {
        if let Some(rest) = s.strip_prefix("~/") {
            if let Some(home) = std::env::var_os("HOME") {
                let mut path = home.into_string().unwrap_or_default();
                path.push('/');
                path.push_str(rest);
                return std::borrow::Cow::Owned(path);
            }
        } else if s == "~" {
            if let Some(home) = std::env::var_os("HOME") {
                if let Ok(h) = home.into_string() {
                    return std::borrow::Cow::Owned(h);
                }
            }
        }
        std::borrow::Cow::Borrowed(s)
    }
}
