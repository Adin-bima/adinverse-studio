//! Capacity gate for heavy commands and the agent task queue.

pub mod rules;
pub mod service;
pub mod slots;

pub use rules::{
    Decision, GateState, HoldReason, Need, SwapInfo, decide, gate_level, gb, override_confirms, reason_text, swap_info,
};
pub use service::{GateService, LimitAnswer, LimitNotifier, Outcome, SlotGuard, SlotHolder, Waiter};
