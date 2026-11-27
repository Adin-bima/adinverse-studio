//! Triage of a bugfix item: which side (FE, BE, both) owns it, written as a note the
//! orchestrator keeps in the team's results folder. Pure: no I/O.

use super::model::sanitize_key;
use crate::studio::project::Backend;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    Fe,
    Be,
    #[serde(rename = "keduanya")]
    Both,
}

impl Domain {
    /// `fe`, `be` or `keduanya`.
    pub fn parse(s: &str) -> Option<Domain> {
        match s.trim() {
            "fe" => Some(Domain::Fe),
            "be" => Some(Domain::Be),
            "keduanya" => Some(Domain::Both),
            _ => None,
        }
    }

    pub fn has_be(self) -> bool {
        matches!(self, Domain::Be | Domain::Both)
    }

    fn label(self) -> &'static str {
        match self {
            Domain::Fe => "FE",
            Domain::Be => "BE",
            Domain::Both => "FE dan BE",
        }
    }
}

/// File stem for an item: same rules as an epic key.
pub fn slug(item: &str) -> Result<String, String> {
    if item.trim().is_empty() {
        return Err("Butir triage wajib diisi".into());
    }
    sanitize_key(item).map_err(|e| e.replacen("Kunci epic", "Butir triage", 1))
}

pub fn triage_markdown(item: &str, domain: Domain, evidence: &str, backend: Backend, at: &str) -> String {
    let mut md = format!("# Triage {item}\n\nRanah: {}\nWaktu: {at}\n\n## Bukti\n\n{evidence}\n", domain.label());
    if domain.has_be() && backend == Backend::External {
        md.push_str("\n## Tindak lanjut BE\n\nBE dikerjakan tim lain: Senior BE membuat packet evidence, bukan perbaikan.\n");
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_external_backend() {
        let md = triage_markdown("Form login", Domain::Both, "401 dari API", Backend::External, "2026-01-01 10:00 UTC");
        assert!(md.starts_with("# Triage Form login\n"), "{md}");
        assert!(md.contains("Ranah: FE dan BE") && md.contains("Waktu: 2026-01-01 10:00 UTC"), "{md}");
        assert!(md.contains("## Bukti\n\n401 dari API"), "{md}");
        assert!(md.contains("## Tindak lanjut BE") && md.contains("packet evidence"), "{md}");
        let fe = triage_markdown("Form login", Domain::Fe, "x", Backend::External, "t");
        assert!(fe.contains("Ranah: FE\n") && !fe.contains("Tindak lanjut"), "{fe}");
        let own = triage_markdown("Form login", Domain::Be, "x", Backend::Own, "t");
        assert!(own.contains("Ranah: BE\n") && !own.contains("Tindak lanjut"), "{own}");
    }

    #[test]
    fn slug_and_domain() {
        assert_eq!(slug("Form login").unwrap(), "form-login");
        assert_eq!(slug("  ").unwrap_err(), "Butir triage wajib diisi");
        assert!(slug("a/b").is_err());
        assert_eq!(Domain::parse("keduanya"), Some(Domain::Both));
        assert_eq!(Domain::parse("x"), None);
        assert!(Domain::Both.has_be() && Domain::Be.has_be() && !Domain::Fe.has_be());
    }
}
