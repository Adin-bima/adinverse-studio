//! Pure account pools: pick one free account per wanted pool, all or nothing.

use crate::datafile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const POOLS_FILE: &str = "pools.json";

pub type Pools = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Got(BTreeMap<String, String>),
    Wait(String),
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PoolsFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    pools: Pools,
}

pub fn load_pools(dir: &Path) -> Result<Pools, String> {
    let file: PoolsFile =
        datafile::read_json(&dir.join(POOLS_FILE)).map_err(|e| format!("{POOLS_FILE}: {e}"))?;
    validate_pools(&file.pools).map_err(|e| format!("{POOLS_FILE}: {e}"))?;
    Ok(file.pools)
}

fn valid_pool_name(n: &str) -> bool {
    let mut chars = n.chars();
    matches!(chars.next(), Some('a'..='z'))
        && n.len() <= 32
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'))
}

pub fn validate_pools(p: &Pools) -> Result<(), String> {
    for (name, accounts) in p {
        if !valid_pool_name(name) {
            return Err(format!("nama pool {name} tidak valid"));
        }
        let mut seen = BTreeSet::new();
        for a in accounts {
            let len = a.chars().count();
            if len == 0 || len > 64 || a.chars().any(char::is_control) {
                return Err(format!("nama akun di pool {name} tidak valid"));
            }
            if !seen.insert(a) {
                return Err(format!("akun {a} ganda di pool {name}"));
            }
        }
    }
    Ok(())
}

pub fn pick(pools: &Pools, wanted: &[String], held: &BTreeSet<(String, String)>) -> Result<Pick, String> {
    if wanted.is_empty() {
        return Err("isi minimal satu pool".to_string());
    }
    let names: BTreeSet<&String> = wanted.iter().collect();
    // Every name is checked before any wait: a used-up pool must not hide an unknown one.
    for name in &names {
        match pools.get(*name) {
            None => return Err(format!("pool {name} tidak dikenal")),
            Some(accounts) if accounts.is_empty() => return Err(format!("pool {name} kosong")),
            Some(_) => {}
        }
    }
    let mut got = BTreeMap::new();
    for name in names {
        let accounts = &pools[name];
        let free = accounts.iter().find(|a| !held.contains(&(name.clone(), (*a).clone())));
        match free {
            Some(a) => {
                got.insert(name.clone(), a.clone());
            }
            None => {
                let n = accounts.len();
                return Ok(Pick::Wait(format!("pool {name} habis ({n}/{n} dipakai)")));
            }
        }
    }
    Ok(Pick::Got(got))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pools() -> Pools {
        let mut p = Pools::new();
        p.insert("admin".into(), vec!["ADMIN1".into(), "ADMIN2".into(), "ADMIN3".into()]);
        p.insert("bo".into(), vec!["BO1".into(), "BO2".into(), "BO3".into()]);
        p
    }

    fn held(items: &[(&str, &str)]) -> BTreeSet<(String, String)> {
        items.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn w(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn unpaired_pick() {
        let h = held(&[("admin", "ADMIN1"), ("admin", "ADMIN2"), ("bo", "BO1")]);
        let got = pick(&pools(), &w(&["admin", "bo"]), &h).unwrap();
        let want: BTreeMap<String, String> =
            [("admin".to_string(), "ADMIN3".to_string()), ("bo".to_string(), "BO2".to_string())].into();
        assert_eq!(got, Pick::Got(want));
    }

    #[test]
    fn all_or_nothing() {
        let h = held(&[("admin", "ADMIN1"), ("admin", "ADMIN2"), ("admin", "ADMIN3")]);
        let got = pick(&pools(), &w(&["bo", "admin"]), &h).unwrap();
        assert_eq!(got, Pick::Wait("pool admin habis (3/3 dipakai)".into()));
    }

    #[test]
    fn errors() {
        let h = BTreeSet::new();
        assert_eq!(pick(&pools(), &w(&["qa"]), &h), Err("pool qa tidak dikenal".into()));
        assert_eq!(pick(&pools(), &[], &h), Err("isi minimal satu pool".into()));
        let dup = pick(&pools(), &w(&["bo", "bo"]), &h).unwrap();
        assert!(matches!(dup, Pick::Got(m) if m.len() == 1));
    }

    #[test]
    fn unknown_or_empty_pool_is_an_error_even_after_a_used_up_pool() {
        let all_admin = held(&[("admin", "ADMIN1"), ("admin", "ADMIN2"), ("admin", "ADMIN3")]);
        assert_eq!(pick(&pools(), &w(&["admin", "qa"]), &all_admin), Err("pool qa tidak dikenal".into()));
        let mut p = pools();
        p.insert("qa".into(), Vec::new());
        assert_eq!(pick(&p, &w(&["qa"]), &BTreeSet::new()), Err("pool qa kosong".into()));
        assert_eq!(pick(&p, &w(&["admin", "qa"]), &all_admin), Err("pool qa kosong".into()));
    }

    #[test]
    fn load_missing_and_invalid() {
        let dir = std::env::temp_dir().join(format!("pools-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join(POOLS_FILE));
        assert!(load_pools(&dir).unwrap().is_empty());

        std::fs::write(dir.join(POOLS_FILE), r#"{"pools":{"Admin":["A"]}}"#).unwrap();
        assert!(load_pools(&dir).unwrap_err().contains("pools.json"));

        std::fs::write(dir.join(POOLS_FILE), r#"{"pools":{"admin":["A","A"]}}"#).unwrap();
        assert!(load_pools(&dir).unwrap_err().contains("pools.json"));

        std::fs::write(dir.join(POOLS_FILE), "{bad").unwrap();
        assert!(load_pools(&dir).unwrap_err().starts_with("pools.json:"));

        std::fs::write(dir.join(POOLS_FILE), r#"{"version":1,"pools":{"admin":["ADMIN1"],"bo":["BO1"]}}"#).unwrap();
        assert_eq!(load_pools(&dir).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
