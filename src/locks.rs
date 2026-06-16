//! Cargo.lock analysis: compute per-package multiplicity across the fleet.

use std::collections::HashMap;

use crate::{LockedPackage, Repo};

/// (name, version) pair — source is ignored for multiplicity since we treat
/// different versions as different packages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PkgKey {
    pub name: String,
    pub version: String,
}

impl From<&LockedPackage> for PkgKey {
    fn from(p: &LockedPackage) -> Self {
        Self {
            name: p.name.clone(),
            version: p.version.clone(),
        }
    }
}

/// For each (name, version) package, count how many repos lock it.
pub fn package_multiplicity(repos: &[Repo]) -> HashMap<PkgKey, usize> {
    let mut map: HashMap<PkgKey, usize> = HashMap::new();
    for repo in repos {
        // Collect distinct packages for THIS repo (dedup within the same repo)
        let mut seen_in_repo: std::collections::HashSet<PkgKey> =
            std::collections::HashSet::new();
        for pkg in &repo.locked_packages {
            let key = PkgKey::from(pkg);
            if seen_in_repo.insert(key.clone()) {
                *map.entry(key).or_insert(0) += 1;
            }
        }
    }
    map
}
