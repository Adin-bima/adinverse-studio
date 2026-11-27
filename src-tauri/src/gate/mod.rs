//! Capacity gate for heavy commands and the agent task queue.

pub mod accounts;
pub mod lease;
pub mod lease_ops;
pub mod names;
pub mod rules;
pub mod service;
pub mod slots;

pub use names::GateName;
pub use rules::{
    Decision, GateState, HoldReason, Need, SwapInfo, decide, gate_level, gb, override_confirms, reason_text, swap_info,
};
pub use service::{EV_GATE_USAGE, GateService, GateUsage, GateUsageView, LimitAnswer, LimitNotifier, Outcome, PoolUsage, SlotGuard, SlotHolder, Waiter, WaiterView};
