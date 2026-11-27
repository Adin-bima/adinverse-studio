//! Validated gate names: built-in, project, and per-field assistant gates.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const HEAVY: &str = "heavy";
pub const BROWSER: &str = "browser";
pub const ASSISTANT_PREFIX: &str = "assistant:";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GateName(String);

fn invalid(s: &str) -> String {
    format!("nama gate tidak valid: {s} (huruf kecil, angka, '-')")
}

/// `^[a-z][a-z0-9-]{0,23}$`
fn valid_word(w: &str) -> bool {
    let mut chars = w.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    w.len() <= 24 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl GateName {
    pub fn parse(s: &str) -> Result<GateName, String> {
        let ok = match s.strip_prefix(ASSISTANT_PREFIX) {
            Some(field) => valid_word(field),
            None => valid_word(s) && !s.starts_with("assistant"),
        };
        if ok { Ok(GateName(s.to_string())) } else { Err(invalid(s)) }
    }

    pub fn heavy() -> GateName {
        GateName(HEAVY.to_string())
    }

    pub fn browser() -> GateName {
        GateName(BROWSER.to_string())
    }

    pub fn assistant(field: &str) -> Result<GateName, String> {
        if valid_word(field) {
            Ok(GateName(format!("{ASSISTANT_PREFIX}{field}")))
        } else {
            Err(invalid(&format!("{ASSISTANT_PREFIX}{field}")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_assistant(&self) -> bool {
        self.0.starts_with(ASSISTANT_PREFIX)
    }

    pub fn file_stem(&self) -> String {
        self.0.replace(':', "-")
    }
}

impl fmt::Display for GateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for GateName {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        GateName::parse(&s)
    }
}

impl From<GateName> for String {
    fn from(g: GateName) -> String {
        g.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_builtin_and_project_names() {
        for n in ["heavy", "browser", "docker", "e2e-db"] {
            assert_eq!(GateName::parse(n).unwrap().as_str(), n);
        }
    }

    #[test]
    fn assistant_names() {
        let g = GateName::parse("assistant:fe").unwrap();
        assert!(g.is_assistant());
        assert_eq!(g.file_stem(), "assistant-fe");
        assert_eq!(GateName::assistant("qa").unwrap().as_str(), "assistant:qa");
        assert!(!GateName::heavy().is_assistant());
    }

    #[test]
    fn rejects_bad_names() {
        let long = "a".repeat(25);
        for n in ["", "Heavy", "1x", "a b", "heavy.slot", "assistant", "assistant-fe", "assistant:", "assistant:FE", long.as_str()] {
            let e = GateName::parse(n).unwrap_err();
            assert!(e.contains("nama gate tidak valid"), "{n}: {e}");
        }
    }

    #[test]
    fn serde_roundtrip_and_reject() {
        assert_eq!(serde_json::to_string(&GateName::browser()).unwrap(), "\"browser\"");
        assert_eq!(serde_json::from_str::<GateName>("\"browser\"").unwrap(), GateName::browser());
        assert!(serde_json::from_str::<GateName>("\"x y\"").is_err());
    }
}
