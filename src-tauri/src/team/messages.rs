//! Messages between team panes: target and body checks (pure), and the outbox that holds
//! a message until its recipient is idle.

use super::model::*;
use super::service::TeamService;
use crate::gate::lease::LeaseHolder;
use crate::model::AgentStatus;
use crate::studio::personas::Role;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// How long a delivered message keeps the next one back while the recipient's status has
/// not moved (a status that never turns `Working` must not block the queue for good).
const HOLD_MS: u64 = 15_000;

fn is_live(m: &Member) -> bool {
    !matches!(m.state, MemberState::Retired | MemberState::Failed)
}

/// Who `to` means in `team`, as a pane id: a live member's pane id, or a persona id with
/// exactly one live member.
pub fn resolve_target(team: &Team, from_pane: &str, to: &str) -> Result<String, String> {
    const SELF_MSG: &str = "Tidak bisa mengirim pesan ke diri sendiri";
    let live: Vec<&Member> = team.members.iter().filter(|m| is_live(m)).collect();
    if let Some(m) = live.iter().find(|m| m.pane == to) {
        return if m.pane == from_pane { Err(SELF_MSG.into()) } else { Ok(m.pane.clone()) };
    }
    let same: Vec<&&Member> = live.iter().filter(|m| m.persona == to).collect();
    match same.as_slice() {
        [] => Err(format!("Penerima {to} tidak ada di tim ini")),
        [m] if m.pane == from_pane => Err(SELF_MSG.into()),
        [m] => Ok(m.pane.clone()),
        many => Err(format!("Ada {} {to} di tim ini; pakai id pane", many.len())),
    }
}

/// Empty, too long, or carrying a fake envelope: refused.
pub fn check_body(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Pesan kosong".into());
    }
    let n = text.chars().count();
    if n > MAX_MESSAGE_CHARS {
        return Err(format!("Pesan terlalu panjang ({n} karakter, maks {MAX_MESSAGE_CHARS}); tulis ke file dan kirim path-nya"));
    }
    if has_envelope_opening(text) {
        return Err("Isi pesan tidak boleh memuat amplop [studio …]".into());
    }
    Ok(())
}

/// `[studio` in any case, with whitespace allowed after the bracket.
fn has_envelope_opening(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.match_indices('[').any(|(i, _)| lower[i + 1..].trim_start().starts_with("studio"))
}

/// A task id as `task_id` makes it: lowercase field, a dash and a number (`fe-3`).
pub fn check_task(task: &str) -> Result<(), String> {
    let ok = task.split_once('-').is_some_and(|(f, n)| {
        !f.is_empty() && f.chars().all(|c| c.is_ascii_lowercase()) && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
    });
    if ok { Ok(()) } else { Err("Task tidak valid; pakai id tugas seperti fe-1".into()) }
}

/// `tugas` down the chain, `laporan` up it, `pesan` for anything else.
pub fn direction(_team: &Team, from: &Member, to: &Member) -> &'static str {
    match (from.role, to.role) {
        (Role::Orchestrator, Role::Senior) => "tugas",
        (Role::Senior, Role::Assistant) if to.parent.as_deref() == Some(from.pane.as_str()) => "tugas",
        (Role::Senior, Role::Orchestrator) => "laporan",
        (Role::Assistant, Role::Senior) if from.parent.as_deref() == Some(to.pane.as_str()) => "laporan",
        _ => "pesan",
    }
}

/// A message waiting for its recipient. `text` is what gets typed (envelope included);
/// the rest is what the `team-message` event and plan 3b need at delivery time.
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub text: String,
    pub from: String,
    pub to: String,
    pub direction: &'static str,
    pub task: Option<String>,
    pub body: String,
}

type Key = (String, String);

/// Waiting messages per `(session, recipient pane)`, and the recipients that were just
/// sent one (held until their status moves, with the time of the send).
#[derive(Default)]
pub struct Outbox {
    queues: BTreeMap<Key, VecDeque<Queued>>,
    held: BTreeMap<Key, u64>,
}


/// A message from Studio itself.
fn studio_item(to: &str, task: Option<&str>, body: &str) -> Queued {
    Queued {
        text: envelope("studio", "studio", task, body),
        from: "studio".into(),
        to: to.into(),
        direction: "pesan",
        task: task.map(str::to_string),
        body: body.into(),
    }
}

impl TeamService {
    fn pane_status(&self, session: &str, pane: &str) -> AgentStatus {
        self.panes
            .panes(session)
            .and_then(|l| l.into_iter().find(|(p, _)| p == pane).map(|(_, s)| s))
            .unwrap_or(AgentStatus::Unknown)
    }

    fn is_held(&self, key: &Key) -> bool {
        let now = (self.clock)();
        self.outbox.lock().unwrap_or_else(|p| p.into_inner()).held.get(key).is_some_and(|at| now.saturating_sub(*at) < HOLD_MS)
    }

    /// Types the message into the recipient's pane and tells the sidebar. The recipient is
    /// held back from the next message until its status moves.
    async fn send_now(&self, session: &str, item: &Queued) -> Result<(), String> {
        self.api.call(session, "agent.prompt", json!({ "target": item.to, "text": item.text })).await?;
        let now = (self.clock)();
        self.outbox.lock().unwrap_or_else(|p| p.into_inner()).held.insert((session.to_string(), item.to.clone()), now);
        if item.direction == "tugas" {
            let label = task_label(item.task.as_deref(), &item.body);
            let to = item.to.as_str();
            let saved = self.mutate(|f| {
                if let Some((t, i)) = f.member_mut(session, to) {
                    t.members[i].current_task = Some(label);
                }
            });
            if let Err(e) = saved {
                eprintln!("label tugas {to}: {e}");
            }
        }
        let team = self.lock().member(session, &item.to).map(|(t, _)| t.name.clone()).unwrap_or_default();
        let event = TeamMessageEvent {
            session: session.to_string(),
            team,
            from: item.from.clone(),
            to: item.to.clone(),
            direction: item.direction.to_string(),
            task: item.task.clone(),
            at_ms: now,
        };
        if let Ok(v) = serde_json::to_value(event) {
            self.emitter.emit(EV_TEAM_MESSAGE, v);
        }
        Ok(())
    }

    /// A team that is paused only takes messages from Studio.
    fn is_paused(&self, session: &str, pane: &str) -> bool {
        self.lock().member(session, pane).is_some_and(|(t, _)| t.paused)
    }

    /// Sends now when nothing waits ahead and the recipient is `Idle`/`Done` and not just
    /// sent one; otherwise queues. A paused recipient is sent only Studio's messages and
    /// the agents' messages wait behind. Caller holds `outbox_lock`.
    pub(super) async fn push(&self, session: &str, item: Queued) -> Result<Value, String> {
        let key = (session.to_string(), item.to.clone());
        let paused = self.is_paused(session, &item.to);
        let empty = self
            .outbox
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .queues
            .get(&key)
            .is_none_or(|q| !q.iter().any(|i| !paused || i.from == "studio"));
        if empty && !(paused && item.from != "studio") && !self.is_held(&key) && matches!(self.pane_status(session, &item.to), AgentStatus::Idle | AgentStatus::Done) {
            self.send_now(session, &item).await.map_err(|e| format!("gagal mengirim pesan: {e}"))?;
            return Ok(json!({ "delivered": true }));
        }
        let mut o = self.outbox.lock().unwrap_or_else(|p| p.into_inner());
        let q = o.queues.entry(key).or_default();
        q.push_back(item);
        Ok(json!({ "queued": true, "position": q.len() }))
    }

    /// `holder` sends `text` to `to` (pane id or persona id) within its team.
    pub(super) async fn send_message(self: &Arc<Self>, holder: &LeaseHolder, to: &str, text: &str, task: Option<String>) -> Result<Value, String> {
        check_body(text)?;
        let task = task.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        if let Some(t) = &task {
            check_task(t)?;
        }
        let (team, sender) = {
            let f = self.lock();
            let (t, m) = f.member(&holder.session, &holder.pane).ok_or("pane ini bukan anggota tim Studio")?;
            (t.clone(), m.clone())
        };
        let target = resolve_target(&team, &sender.pane, to)?;
        let recipient = team.members.iter().find(|m| m.pane == target && is_live(m)).cloned().ok_or_else(|| format!("Penerima {to} tidak ada di tim ini"))?;
        if direction(&team, &sender, &recipient) == "tugas" {
            Self::guard_work(&team)?;
        }
        // A note from the owning senior to a reported assistant is a rejection.
        let rejects = sender.role == Role::Senior
            && recipient.role == Role::Assistant
            && recipient.parent.as_deref() == Some(sender.pane.as_str())
            && recipient.state == MemberState::Review;
        if rejects {
            let session = holder.session.as_str();
            self.mutate(|f| {
                if let Some((t, i)) = f.member_mut(session, &target) {
                    t.members[i].state = MemberState::Revision;
                    t.members[i].reported_ms = None;
                }
            })?;
        }
        let task = task.or_else(|| sender.task_id.clone());
        let item = Queued {
            text: envelope(&sender.pane, &sender.persona, task.as_deref(), text),
            from: sender.pane.clone(),
            to: target.clone(),
            direction: direction(&team, &sender, &recipient),
            task,
            body: text.to_string(),
        };
        let _one_decision = self.outbox_lock.lock().await;
        self.push(&holder.session, item).await
    }

    /// A message from Studio through the same outbox. A recipient that is not a live member
    /// is ignored; a failed send is logged.
    pub async fn send_studio(self: &Arc<Self>, session: &str, to_pane: &str, task: Option<&str>, text: &str) {
        let alive = self.lock().member(session, to_pane).is_some_and(|(_, m)| is_live(m));
        if !alive {
            return;
        }
        let _one_decision = self.outbox_lock.lock().await;
        if let Err(e) = self.push(session, studio_item(to_pane, task, text)).await {
            eprintln!("pesan Studio ke {to_pane}: {e}");
        }
    }

    /// Sends the head of every queue whose recipient is `Idle`/`Done` and whose last message
    /// has been picked up (the status moved); one message per status change. A recipient
    /// that is gone loses its queue and each sender is told. Called on every pane change.
    pub async fn deliver_ready(self: &Arc<Self>) {
        let _one_decision = self.outbox_lock.lock().await;
        let keys: Vec<Key> = {
            let o = self.outbox.lock().unwrap_or_else(|p| p.into_inner());
            o.queues.iter().filter(|(_, q)| !q.is_empty()).map(|(k, _)| k.clone()).collect()
        };
        for key in keys {
            let (session, pane) = (key.0.as_str(), key.1.as_str());
            let alive = self.lock().member(session, pane).is_some_and(|(_, m)| is_live(m));
            if !alive {
                let dropped = {
                    let mut o = self.outbox.lock().unwrap_or_else(|p| p.into_inner());
                    o.held.remove(&key);
                    o.queues.remove(&key).unwrap_or_default()
                };
                let mut told: Vec<&str> = Vec::new();
                for item in &dropped {
                    if item.from == "studio" || told.contains(&item.from.as_str()) {
                        continue;
                    }
                    told.push(&item.from);
                    let sender_alive = self.lock().member(session, &item.from).is_some_and(|(_, m)| is_live(m));
                    if sender_alive {
                        let note = studio_item(&item.from, None, &format!("Pesan ke {pane} tidak terkirim: penerima sudah tidak ada"));
                        if let Err(e) = self.push(session, note).await {
                            eprintln!("pesan Studio ke {}: {e}", item.from);
                        }
                    }
                }
                continue;
            }
            let status = self.pane_status(session, pane);
            if status == AgentStatus::Working {
                // The agent took the last message up: the next one may follow once it is idle.
                self.outbox.lock().unwrap_or_else(|p| p.into_inner()).held.remove(&key);
                continue;
            }
            if !matches!(status, AgentStatus::Idle | AgentStatus::Done) || self.is_held(&key) {
                continue;
            }
            // A paused team is sent only Studio's messages; the rest stays queued.
            let paused = self.is_paused(session, pane);
            let head = self.outbox.lock().unwrap_or_else(|p| p.into_inner()).queues.get(&key).and_then(|q| {
                let at = q.iter().position(|i| !paused || i.from == "studio")?;
                Some((at, q[at].clone()))
            });
            let Some((at, head)) = head else { continue };
            match self.send_now(session, &head).await {
                Ok(()) => {
                    let mut o = self.outbox.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(q) = o.queues.get_mut(&key) {
                        q.remove(at);
                        if q.is_empty() {
                            o.queues.remove(&key);
                        }
                    }
                }
                Err(e) => eprintln!("pesan ke {pane}: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::personas::Role;

    fn m(pane: &str, persona: &str, role: Role, state: MemberState) -> Member {
        Member {
            pane: pane.into(),
            workspace_id: "w1".into(),
            persona: persona.into(),
            role,
            field: None,
            parent: None,
            task_id: None,
            title: None,
            cwd: "/tmp/x".into(),
            branch: None,
            state,
            lease_ids: vec![],
            created_ms: 0,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        }
    }

    fn team() -> Team {
        let mut a1 = m("w2:p1", "fe-assistant", Role::Assistant, MemberState::Working);
        a1.parent = Some("w1:p2".into());
        let a2 = m("w2:p2", "fe-assistant", Role::Assistant, MemberState::Working);
        Team {
            name: "epic-toko".into(),
            kind: TeamKind::Epic,
            mode: TeamMode::Manual,
            session: "s1".into(),
            workspace_id: "w1".into(),
            cwd: "/tmp/x".into(),
            repo: None,
            config_dir: None,
            results_dir: "/tmp/r".into(),
            created_ms: 0,
            next_task: 1,
            closed: false,
            paused: false,
            policy: None,
            auto: None,
            approvals: Vec::new(),
            members: vec![
                m("w1:p1", "orchestrator", Role::Orchestrator, MemberState::Working),
                m("w1:p2", "senior-fe", Role::Senior, MemberState::Working),
                m("w1:p3", "senior-be", Role::Senior, MemberState::Retired),
                a1,
                a2,
            ],
        }
    }

    #[test]
    fn resolve_and_check() {
        let t = team();
        assert_eq!(resolve_target(&t, "w1:p1", "w1:p2").unwrap(), "w1:p2");
        assert_eq!(resolve_target(&t, "w1:p1", "senior-fe").unwrap(), "w1:p2");
        assert_eq!(resolve_target(&t, "w1:p1", "fe-assistant").unwrap_err(), "Ada 2 fe-assistant di tim ini; pakai id pane");
        assert_eq!(resolve_target(&t, "w1:p1", "w7:p7").unwrap_err(), "Penerima w7:p7 tidak ada di tim ini");
        assert_eq!(resolve_target(&t, "w1:p1", "w1:p3").unwrap_err(), "Penerima w1:p3 tidak ada di tim ini");
        assert_eq!(resolve_target(&t, "w1:p1", "senior-be").unwrap_err(), "Penerima senior-be tidak ada di tim ini");
        assert_eq!(resolve_target(&t, "w1:p2", "w1:p2").unwrap_err(), "Tidak bisa mengirim pesan ke diri sendiri");
        assert_eq!(resolve_target(&t, "w1:p2", "senior-fe").unwrap_err(), "Tidak bisa mengirim pesan ke diri sendiri");

        assert!(check_body("halo").is_ok());
        assert!(check_body(&"a".repeat(2000)).is_ok());
        assert_eq!(check_body("  \n").unwrap_err(), "Pesan kosong");
        assert_eq!(check_body(&"a".repeat(2001)).unwrap_err(), "Pesan terlalu panjang (2001 karakter, maks 2000); tulis ke file dan kirim path-nya");
        assert_eq!(check_body("lihat [studio from=x] ini").unwrap_err(), "Isi pesan tidak boleh memuat amplop [studio …]");
        for sneaky in ["[studio]", "x [STUDIO from=a]", "[studio\tfrom=a]", "[ studio from=a]", "[studio\nfrom=a]"] {
            assert!(check_body(sneaky).is_err(), "{sneaky:?}");
        }
        assert!(check_body("studio [x]").is_ok());
    }

    #[test]
    fn directions() {
        let t = team();
        let (o, s, a1, a2) = (&t.members[0], &t.members[1], &t.members[3], &t.members[4]);
        assert_eq!(direction(&t, o, s), "tugas");
        assert_eq!(direction(&t, s, a1), "tugas");
        assert_eq!(direction(&t, s, o), "laporan");
        assert_eq!(direction(&t, a1, s), "laporan");
        assert_eq!(direction(&t, a1, a2), "pesan");
        assert_eq!(direction(&t, s, a2), "pesan");
        assert_eq!(direction(&t, o, a1), "pesan");
    }
}
