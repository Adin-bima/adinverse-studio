//! Built-in memory watcher: samples available memory and per-session process load.

pub mod level;
pub mod limits;
pub mod sampler;

pub use level::{Level, level};
pub use limits::{LIMITS_FILE, Limits, LimitsCache, SharedLimits};
pub use sampler::{History, MemoryNotifier, MemoryStatus, MemoryWatch, Sample, SessionLoad, UiActivity, sample_once, spawn_sampler, total_ram_mb};
