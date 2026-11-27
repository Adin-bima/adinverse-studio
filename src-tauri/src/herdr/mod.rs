pub mod binary;
pub mod error;
pub mod install;
pub mod rpc;
pub mod sessions;
pub mod start;
pub mod stream;

pub use binary::{HerdrBin, herdr_version, parse_herdr_version, resolve_bin};
pub use error::HerdrError;
pub use rpc::call;
pub use sessions::{SessionInfo, SessionStatus, config_dir, list_sessions, parse_session_list};
pub use start::{ensure_running, validate_new_name};
pub use stream::{
    DEFAULT_SUBSCRIPTIONS, EventEnvelope, StreamItem, SubMsg, parse_stream_line,
    spawn_subscription,
};
