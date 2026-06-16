use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::discover::Repo;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockData {
    pub packages: Vec<Package>,
    pub warning: Option<String>,
}

pub type LockMap = HashMap<PathBuf, LockData>;

pub fn parse_all(repos: &[Repo]) -> LockMap {
    let mut map = HashMap::new();
    for repo in repos {
        let lock_path = repo.path.join("Cargo.lock");
        let data = parse_lock(&lock_path);
        map.insert(repo.path.clone(), data);
    }
    map
}

fn parse_lock(path: &Path) -> LockData {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return LockData {
                packages: vec![],
                warning: Some(format!("Cannot read {}: {}", path.display(), e)),
            };
        }
    };

    let val: toml::Value = match toml::from_str(&content) {
        Ok(v) => v,
        Err(e) => {
            return LockData {
                packages: vec![],
                warning: Some(format!("Cannot parse {}: {}", path.display(), e)),
            };
        }
    };

    let pkgs = val
        .get("package")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let name = entry.get("name")?.as_str()?.to_string();
                    let version = entry.get("version")?.as_str()?.to_string();
                    let source = entry
                        .get("source")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string());
                    Some(Package {
                        name,
                        version,
                        source,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    LockData {
        packages: pkgs,
        warning: None,
    }
}
