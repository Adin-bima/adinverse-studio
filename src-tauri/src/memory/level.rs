use super::limits::Limits;
use serde::{Deserialize, Serialize};

/// Ordered from best to worst, so `max` is the worse of two levels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Level {
    #[default]
    Ok,
    Tight,
    Low,
    Critical,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Ok => "OK",
            Level::Tight => "TIGHT",
            Level::Low => "LOW",
            Level::Critical => "CRITICAL",
        }
    }
}

pub fn level(avail_mb: u64, l: &Limits) -> Level {
    if avail_mb >= l.ok_mb {
        Level::Ok
    } else if avail_mb >= l.tight_mb {
        Level::Tight
    } else if avail_mb >= l.low_mb {
        Level::Low
    } else {
        Level::Critical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_limits() {
        let l = Limits::default();
        assert_eq!(level(9000, &l), Level::Ok);
        assert_eq!(level(7000, &l), Level::Tight);
        assert_eq!(level(5000, &l), Level::Low);
        assert_eq!(level(3000, &l), Level::Critical);
        assert_eq!(level(8192, &l), Level::Ok);
        assert_eq!(level(4096, &l), Level::Low);
        assert_eq!(level(6144, &l), Level::Tight);
    }

    #[test]
    fn order_best_to_worst() {
        assert!(Level::Ok < Level::Tight && Level::Tight < Level::Low && Level::Low < Level::Critical);
        assert_eq!(Level::Tight.max(Level::Low), Level::Low);
    }

    #[test]
    fn serde_uppercase() {
        assert_eq!(serde_json::to_string(&Level::Critical).unwrap(), "\"CRITICAL\"");
    }
}
