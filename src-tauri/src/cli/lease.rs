//! `adinverse-studio lease acquire|account|release|renew|list`: leases for agents that
//! cannot hold a connection open. Needs the GUI; the holder is the pane from the env.

use super::args::LeaseCmd;
use super::heavy::{EXIT_DENIED, holder_from_env};
use crate::control::{self, Reply, Request};
use crate::gate::GateName;
use crate::gate::lease::{LeaseHolder, LeaseInfo, LeaseKind};
use crate::gate::service::MAX_CAPACITY_WAIT_S;
use std::collections::HashMap;
use std::time::Duration;

const PREFIX: &str = "[adinverse-studio lease]";
const NEEDS_GUI: &str = "Adinverse Studio belum berjalan; lease butuh aplikasi terbuka";
/// The GUI sends `Waiting` every 30 s; silence longer than this means it is gone.
const REPLY_WAIT: Duration = Duration::from_secs(90);

/// The pane from the env, or the shared `from_origin` message.
fn holder(env: &HashMap<String, String>) -> Result<LeaseHolder, String> {
    holder_from_env(env)
        .map(Ok)
        .unwrap_or_else(|| LeaseHolder::from_origin(&crate::reminders::store::origin_from_env(env)))
}

enum Outcome {
    Reply(Reply),
    Denied(String),
    Failed(String),
}

/// Sends one request and reads `Waiting` frames (shown on stderr) until the final reply.
async fn call(control: &str, req: Request) -> Outcome {
    let Some(mut conn) = control::connect(control).await else {
        return Outcome::Failed(NEEDS_GUI.into());
    };
    let mut reply = control::request(&mut conn, &req).await;
    loop {
        match reply {
            Ok(Reply::Waiting { reason, awaiting_user }) => {
                let user = if awaiting_user { " · menunggu keputusan user" } else { "" };
                eprintln!("{PREFIX} menunggu: {reason}{user}");
            }
            Ok(Reply::Denied { reason }) => return Outcome::Denied(reason),
            Ok(Reply::Error { message }) => return Outcome::Failed(message),
            Ok(other) => return Outcome::Reply(other),
            Err(e) => return Outcome::Failed(e),
        }
        reply = control::next_reply_timeout(&mut conn, REPLY_WAIT).await;
    }
}

fn fail(message: &str, code: i32) -> i32 {
    eprintln!("{PREFIX} {message}");
    code
}

fn timeout_s(t: u64) -> u64 {
    t.min(MAX_CAPACITY_WAIT_S)
}

fn unexpected(reply: &Reply) -> String {
    format!("balasan tidak terduga: {reply:?}")
}

pub async fn run_lease(cmd: LeaseCmd, control: &str, env: &HashMap<String, String>) -> i32 {
    if matches!(cmd, LeaseCmd::List) {
        return list(control).await;
    }
    let holder = match holder(env) {
        Ok(h) => h,
        Err(e) => return fail(&e, 2),
    };
    match cmd {
        LeaseCmd::Acquire { gate, expect, timeout } => {
            let gate = match GateName::parse(&gate) {
                Ok(g) => g,
                Err(e) => return fail(&e.to_string(), 2),
            };
            if gate.is_assistant() {
                return fail("slot asisten diatur Adinverse Studio, tidak bisa dipinjam lewat CLI", 2);
            }
            let req = Request::SlotLease { gate, expect_mb: expect, timeout_s: timeout_s(timeout), holder };
            match call(control, req).await {
                Outcome::Reply(Reply::Lease(info)) if matches!(info.kind, LeaseKind::Slot { .. }) => {
                    println!("{}", info.id);
                    0
                }
                other => finish(other),
            }
        }
        LeaseCmd::Account { mut pools, timeout } => {
            let mut seen = std::collections::HashSet::new();
            pools.retain(|p| seen.insert(p.clone()));
            let req = Request::AccountLease { pools, timeout_s: timeout_s(timeout), holder };
            match call(control, req).await {
                Outcome::Reply(Reply::Lease(info)) => match &info.kind {
                    LeaseKind::Accounts { accounts } => {
                        println!("{} {}", info.id, accounts_text(accounts));
                        0
                    }
                    _ => fail(&unexpected(&Reply::Lease(info)), 1),
                },
                other => finish(other),
            }
        }
        LeaseCmd::Release { id } => {
            if LeaseKind::of_id(&id).is_none() {
                return fail(&format!("id lease tidak dikenal: {id}"), 1);
            }
            match call(control, Request::LeaseRelease { id, holder }).await {
                Outcome::Reply(Reply::Ok) => 0,
                other => finish(other),
            }
        }
        LeaseCmd::Renew { id } => {
            if LeaseKind::of_id(&id).is_none() {
                return fail(&format!("id lease tidak dikenal: {id}"), 1);
            }
            match call(control, Request::LeaseRenew { id, holder }).await {
                Outcome::Reply(Reply::Lease(_)) => 0,
                other => finish(other),
            }
        }
        LeaseCmd::List => unreachable!("handled above"),
    }
}

/// Exit code for an outcome that is not the success the command expects.
fn finish(o: Outcome) -> i32 {
    match o {
        Outcome::Denied(reason) => fail(&format!("ditolak: {reason}"), EXIT_DENIED),
        Outcome::Failed(message) => fail(&message, 1),
        Outcome::Reply(other) => fail(&unexpected(&other), 1),
    }
}

async fn list(control: &str) -> i32 {
    match call(control, Request::LeaseList).await {
        Outcome::Reply(Reply::Leases { leases, .. }) => {
            if leases.is_empty() {
                println!("tidak ada lease aktif");
            }
            let now = crate::memory::sampler::now_ms();
            for l in &leases {
                println!("{}", lease_line(l, now));
            }
            0
        }
        other => finish(other),
    }
}

fn accounts_text(accounts: &std::collections::BTreeMap<String, String>) -> String {
    accounts.iter().map(|(pool, name)| format!("{pool}={name}")).collect::<Vec<_>>().join(" ")
}

/// `s3  browser slot 2  kerja/w1:p2  sisa 12 mnt` or `a4  admin=ADMIN3  kerja/w1:p2  sisa 14 mnt`.
pub fn lease_line(l: &LeaseInfo, now_ms: u64) -> String {
    let what = match &l.kind {
        LeaseKind::Slot { gate, slot } => format!("{} slot {slot}", gate.as_str()),
        LeaseKind::Accounts { accounts } => accounts_text(accounts),
    };
    let minutes = l.expires_ms.saturating_sub(now_ms).div_ceil(60_000);
    format!("{}  {what}  {}  sisa {minutes} mnt", l.id, l.holder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{self, handler::AppControl, spawn_server};
    use crate::gate::lease::{LeaseHolder, LeaseInfo, LeaseKind};
    use crate::gate::GateName;
    use crate::memory::Sample;
    use std::collections::HashMap;
    use std::sync::Arc;

    fn pane_env() -> HashMap<String, String> {
        [("HERDR_SESSION", "kerja"), ("HERDR_PANE_ID", "w1:p2")].map(|(k, v)| (k.to_string(), v.to_string())).into()
    }

    fn control_for(dir: &std::path::Path) -> String {
        control::control_name(dir, &dir.file_name().unwrap().to_string_lossy().replace('.', ""))
    }

    fn gate_server(dir: &std::path::Path) -> (String, Arc<crate::gate::GateService>, impl Sized) {
        let name = control_for(dir);
        let (tx, rx) = tokio::sync::watch::channel(Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() });
        std::mem::forget(tx);
        let gate = crate::gate::GateService::with_limits(
            rx,
            Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.to_path_buf(),
            crate::memory::Limits::default(),
        );
        let srv = spawn_server(
            name.clone(),
            Arc::new(AppControl {
                reminders: crate::reminders::scheduler::ReminderService::headless(dir),
                memory: None,
                gate: Some(gate.clone()),
                queue: None,
                studio: None,
                caller_lookup: None,
                teams: None,
                favorites: None,
            }),
        );
        (name, gate, srv)
    }

    fn acquire(gate: &str) -> LeaseCmd {
        LeaseCmd::Acquire { gate: gate.into(), expect: None, timeout: 5 }
    }

    #[tokio::test]
    async fn acquire_prints_id_and_release() {
        let dir = tempfile::tempdir().unwrap();
        let (name, gate, _srv) = gate_server(dir.path());
        let env = pane_env();
        assert_eq!(run_lease(acquire("browser"), &name, &env).await, 0);
        let leases = gate.list_leases();
        assert_eq!(leases.len(), 1);
        assert_eq!(leases[0].id, "s1");
        assert_eq!(gate.usage().iter().find(|u| u.gate == GateName::browser()).unwrap().in_use, 1);
        assert_eq!(run_lease(LeaseCmd::Renew { id: "s1".into() }, &name, &env).await, 0);
        assert_eq!(run_lease(LeaseCmd::List, &name, &env).await, 0);
        assert_eq!(run_lease(LeaseCmd::Release { id: "s1".into() }, &name, &env).await, 0);
        assert_eq!(gate.usage().iter().find(|u| u.gate == GateName::browser()).unwrap().in_use, 0);
        assert_eq!(run_lease(LeaseCmd::Release { id: "s1".into() }, &name, &env).await, 1);
    }

    #[tokio::test]
    async fn bad_ids_and_gates_are_refused_before_sending() {
        let dir = tempfile::tempdir().unwrap();
        let (name, gate, _srv) = gate_server(dir.path());
        let env = pane_env();
        assert_eq!(run_lease(acquire("assistant:fe"), &name, &env).await, 2);
        assert_eq!(run_lease(acquire("Bad Name"), &name, &env).await, 2);
        assert!(gate.list_leases().is_empty());
        assert_eq!(run_lease(LeaseCmd::Release { id: "x9".into() }, &name, &env).await, 1);
        assert_eq!(run_lease(LeaseCmd::Renew { id: "s".into() }, &name, &env).await, 1);
    }

    #[tokio::test]
    async fn no_gui_exit_1() {
        let dir = tempfile::tempdir().unwrap();
        let name = control_for(dir.path());
        assert_eq!(run_lease(acquire("browser"), &name, &pane_env()).await, 1);
        assert_eq!(run_lease(LeaseCmd::List, &name, &HashMap::new()).await, 1);
    }

    #[tokio::test]
    async fn no_pane_exit_2() {
        let dir = tempfile::tempdir().unwrap();
        let (name, gate, _srv) = gate_server(dir.path());
        let none = HashMap::new();
        assert_eq!(run_lease(acquire("browser"), &name, &none).await, 2);
        assert_eq!(run_lease(LeaseCmd::Account { pools: vec!["admin".into()], timeout: 1 }, &name, &none).await, 2);
        assert_eq!(run_lease(LeaseCmd::Release { id: "s1".into() }, &name, &none).await, 2);
        assert_eq!(run_lease(LeaseCmd::Renew { id: "s1".into() }, &name, &none).await, 2);
        assert_eq!(run_lease(LeaseCmd::List, &name, &none).await, 0);
        assert!(gate.list_leases().is_empty());
    }

    #[test]
    fn list_format() {
        let holder = LeaseHolder { session: "kerja".into(), pane: "w1:p2".into() };
        let slot = LeaseInfo {
            id: "s3".into(),
            holder: holder.clone(),
            kind: LeaseKind::Slot { gate: GateName::browser(), slot: 2 },
            acquired_ms: 0,
            expires_ms: 1_000_000 + 12 * 60_000,
        };
        assert_eq!(lease_line(&slot, 1_000_000), "s3  browser slot 2  kerja/w1:p2  sisa 12 mnt");
        let acc = LeaseInfo {
            id: "a4".into(),
            holder,
            kind: LeaseKind::Accounts { accounts: [("admin", "ADMIN3")].map(|(k, v)| (k.to_string(), v.to_string())).into() },
            acquired_ms: 0,
            expires_ms: 1_000_000 + 14 * 60_000,
        };
        assert_eq!(lease_line(&acc, 1_000_000), "a4  admin=ADMIN3  kerja/w1:p2  sisa 14 mnt");
        assert_eq!(lease_line(&acc, 5_000_000), "a4  admin=ADMIN3  kerja/w1:p2  sisa 0 mnt");
    }
}
