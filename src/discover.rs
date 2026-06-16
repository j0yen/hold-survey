use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repo {
    pub path: PathBuf,
    pub name: String,
    pub toolchain: String,
}

pub fn find_repos(roots: &[PathBuf]) -> Result<Vec<Repo>> {
    let mut repos = Vec::new();
    for root in roots {
        collect_repos(root, &mut repos);
    }
    repos.sort_by(|a, b| a.path.cmp(&b.path));
    repos.dedup_by(|a, b| a.path == b.path);
    Ok(repos)
}

fn collect_repos(root: &Path, repos: &mut Vec<Repo>) {
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == "Cargo.toml") {
            let dir = match path.parent() {
                Some(d) => d,
                None => continue,
            };
            if dir.components().any(|c| c.as_os_str() == "target") {
                continue;
            }
            let name = read_crate_name(path).unwrap_or_else(|| {
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            });
            let toolchain = read_toolchain(dir);
            repos.push(Repo {
                path: dir.to_path_buf(),
                name,
                toolchain,
            });
        }
    }
}

fn read_crate_name(cargo_toml: &Path) -> Option<String> {
    let content = std::fs::read_to_string(cargo_toml).ok()?;
    let val: toml::Value = toml::from_str(&content).ok()?;
    val.get("package")?
        .get("name")?
        .as_str()
        .map(|s| s.to_string())
}

fn read_toolchain(dir: &Path) -> String {
    for filename in &["rust-toolchain.toml", "rust-toolchain"] {
        let p = dir.join(filename);
        if let Ok(content) = std::fs::read_to_string(&p) {
            if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                if let Some(ch) = val
                    .get("toolchain")
                    .and_then(|t| t.get("channel"))
                    .and_then(|c| c.as_str())
                {
                    return ch.to_string();
                }
            }
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    "default".to_string()
}
