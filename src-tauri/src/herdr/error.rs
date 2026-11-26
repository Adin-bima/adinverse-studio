use serde::{Serialize, Serializer};
use std::fmt;

#[derive(Debug)]
pub enum HerdrError {
    NotFound(String),
    Io(std::io::Error),
    Api { code: String, message: String },
    Protocol(String),
    Timeout,
}

impl fmt::Display for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HerdrError::NotFound(m) => write!(f, "not found: {m}"),
            HerdrError::Io(e) => write!(f, "io error: {e}"),
            HerdrError::Api { code, message } => write!(f, "{code}: {message}"),
            HerdrError::Protocol(m) => write!(f, "protocol error: {m}"),
            HerdrError::Timeout => write!(f, "timeout"),
        }
    }
}

impl std::error::Error for HerdrError {}

impl From<std::io::Error> for HerdrError {
    fn from(e: std::io::Error) -> Self {
        HerdrError::Io(e)
    }
}

impl Serialize for HerdrError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_string() {
        let e = HerdrError::Api { code: "c".into(), message: "m".into() };
        assert_eq!(serde_json::to_string(&e).unwrap(), "\"c: m\"");
        assert_eq!(serde_json::to_string(&HerdrError::Timeout).unwrap(), "\"timeout\"");
    }
}
