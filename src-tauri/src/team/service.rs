//! The teams of the GUI: `teams.json` in memory, created and closed here. Panes come from
//! herdr (`workspace.create`, `pane.split`, `agent.start`); assistants' slots live in the gate.

use super::launch::{ensure_installed, new_pane_id, start_persona};
use super::auto::approvals::GrantBook;
use super::auto::policy::take_policy_lenient;
use super::auto::scope::ScopeReq;
use crate::studio::layer::load_layer;
use super::model::*;
use crate::app::Emitter;
use crate::datafile::{read_json, update_json};
use crate::gate::GateService;
use crate::gate::lease::LeaseHolder;
use crate::memory::MemoryNotifier;
use crate::queue::launch::{HerdrApi, created_ids};
use crate::queue::scheduler::PaneSource;
use crate::studio::layer::{config_dir_for, repo_key};
use crate::studio::personas::{Role, persona};
use crate::studio::state::StudioSettings;
use crate::studio::team_config::CallerInfo;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTeam {
    pub kind: TeamKind,
    pub epic_key: Option<String>,
    /// Chosen name of a Bebas team; empty or absent means `tim`, `tim-2`, …
    #[serde(default)]
    pub name: Option<String>,
    pub seniors: Vec<String>,
    pub session: String,
    pub cwd: String,
    #[serde(default)]
    pub mode: TeamMode,
    #[serde(default)]
    pub scope: Option<ScopeReq>,
}

pub struct TeamService {
    path: PathBuf,
    pub(super) data_dir: PathBuf,
    pub(super) gate: Arc<GateService>,
    pub(super) api: Arc<dyn HerdrApi>,
    pub(super) panes: Arc<dyn PaneSource>,
    pub(super) studio: Arc<StudioSettings>,
    pub(super) emitter: Arc<dyn Emitter>,
    pub(super) notifier: Arc<dyn MemoryNotifier>,
    pub(super) clock: Clock,
    file: Mutex<TeamsFile>,
    /// One create at a time: the name and limit checks and the insert must not interleave.
    pub(super) create_lock: tokio::sync::Mutex<()>,
    /// Messages waiting for an idle recipient.
    pub(super) outbox: Mutex<super::messages::Outbox>,
    /// One delivery decision at a time: the check of a recipient's status and the send must not interleave.
    pub(super) outbox_lock: tokio::sync::Mutex<()>,
    /// One-time grants of approved actions; memory only.
    pub(super) grants: Mutex<GrantBook>,
    /// Last approval number handed out (see `next_approval_id`).
    pub(super) approval_seq: std::sync::atomic::AtomicU64,
    /// Assistant spawns that passed the project limit but are not members yet, per repo and field.
    pending_spawns: Mutex<std::collections::BTreeMap<(Option<String>, String), usize>>,
}

/// A place taken in the project limit by a spawn in flight; gives it back on drop.
pub(super) struct PendingSpawn<'a> {
    map: &'a Mutex<std::collections::BTreeMap<(Option<String>, String), usize>>,
    key: (Option<String>, String),
}

impl Drop for PendingSpawn<'_> {
    fn drop(&mut self) {
        let mut m = self.map.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(n) = m.get_mut(&self.key) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                m.remove(&self.key);
            }
        }
    }
}

impl TeamService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data_dir: &Path,
        gate: Arc<GateService>,
        api: Arc<dyn HerdrApi>,
        panes: Arc<dyn PaneSource>,
        studio: Arc<StudioSettings>,
        emitter: Arc<dyn Emitter>,
        notifier: Arc<dyn MemoryNotifier>,
    ) -> Arc<Self> {
        let now: Clock = Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64)
        });
        Self::with_clock(data_dir, gate, api, panes, studio, emitter, notifier, now)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_clock(
        data_dir: &Path,
        gate: Arc<GateService>,
        api: Arc<dyn HerdrApi>,
        panes: Arc<dyn PaneSource>,
        studio: Arc<StudioSettings>,
        emitter: Arc<dyn Emitter>,
        notifier: Arc<dyn MemoryNotifier>,
        clock: Clock,
    ) -> Arc<Self> {
        let path = data_dir.join(TEAMS_FILE);
        let file = read_json::<TeamsFile>(&path).unwrap_or_else(|e| {
            eprintln!("{TEAMS_FILE}: {e}; mulai kosong");
            TeamsFile::default()
        });
        Arc::new(Self {
            path,
            data_dir: data_dir.to_path_buf(),
            gate,
            api,
            panes,
            studio,
            emitter,
            notifier,
            clock,
            file: Mutex::new(file),
            create_lock: tokio::sync::Mutex::new(()),
            outbox: Mutex::default(),
            outbox_lock: tokio::sync::Mutex::new(()),
            grants: Mutex::default(),
            approval_seq: std::sync::atomic::AtomicU64::new(0),
            pending_spawns: Mutex::default(),
        })
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, TeamsFile> {
        self.file.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Live teams only.
    pub fn view(&self) -> TeamsFile {
        let f = self.lock();
        TeamsFile { version: f.version, teams: f.live().cloned().collect(), digest_day: f.digest_day.clone() }
    }

    /// Who a pane is, for `team_config` and the team tools; `None` for a pane outside any live team.
    pub fn caller(&self, h: &LeaseHolder) -> Option<CallerInfo> {
        let f = self.lock();
        let (team, m) = f.member(&h.session, &h.pane)?;
        let results_dir = match (&m.role, &m.task_id) {
            (Role::Assistant, Some(task)) => Path::new(&team.results_dir).join("tasks").join(task).to_string_lossy().into_owned(),
            _ => team.results_dir.clone(),
        };
        Some(CallerInfo {
            persona: m.persona.clone(),
            team: team.name.clone(),
            kind: match team.kind {
                TeamKind::Bebas => "bebas",
                TeamKind::Epic => "epic",
                TeamKind::Bugfix => "bugfix",
            }
            .to_string(),
            results_dir,
            task_id: m.task_id.clone(),
            senior_pane: m.parent.clone(),
            orchestrator_pane: team
                .members
                .iter()
                .find(|o| o.role == Role::Orchestrator && o.state != MemberState::Retired)
                .map(|o| o.pane.clone()),
            mode: match team.mode {
                TeamMode::Manual => "manual",
                TeamMode::FullAuto => "fullAuto",
            }
            .to_string(),
            paused: team.paused,
            auto: team.auto.as_ref().filter(|_| team.mode == TeamMode::FullAuto).map(|a| {
                serde_json::json!({
                    "scope": a.scope.word(),
                    "source": a.source,
                    "allow": a.policy.allow,
                    "makefile": a.policy.makefile,
                    "targets": a.policy.targets,
                    "qa_check_min": a.qa_check_min,
                    "items_path": null,
                })
            }),
        })
    }

    /// Spawns of `field` in `repo` that are in flight (not members yet).
    pub(super) fn pending_spawns(&self, repo: Option<&str>, field: &str) -> usize {
        self.pending_spawns.lock().unwrap_or_else(|p| p.into_inner()).get(&(repo.map(str::to_string), field.to_string())).copied().unwrap_or(0)
    }

    /// Takes a place for a spawn in flight. Call under `create_lock`, with the limit checked.
    pub(super) fn begin_spawn(&self, repo: Option<&str>, field: &str) -> PendingSpawn<'_> {
        let key = (repo.map(str::to_string), field.to_string());
        *self.pending_spawns.lock().unwrap_or_else(|p| p.into_inner()).entry(key.clone()).or_insert(0) += 1;
        PendingSpawn { map: &self.pending_spawns, key }
    }

    /// Closes a herdr space. A space that is already gone counts as closed.
    pub(super) async fn close_space(&self, session: &str, ws: &str) -> Result<(), String> {
        match self.api.call(session, "workspace.close", json!({ "workspace_id": ws })).await {
            Ok(_) => Ok(()),
            Err(e) if e.contains("not_found") => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Applies `f` to the teams, writes `teams.json` and emits `teams-changed`.
    pub(super) fn mutate<R>(&self, f: impl FnOnce(&mut TeamsFile) -> R) -> Result<R, String> {
        let (out, snapshot) = {
            let mut g = self.lock();
            let out = f(&mut g);
            (out, g.clone())
        };
        update_json(&self.path, |v: &mut TeamsFile| *v = snapshot)
            .map_err(|e| format!("Gagal menyimpan {TEAMS_FILE}: {e}"))?;
        self.emitter.emit(EV_TEAMS, json!({ "teams": self.view().teams }));
        Ok(out)
    }

    /// Checks, then one space for the team: orchestrator left, seniors stacked on the right.
    /// The team is saved with its members `Starting` before any persona starts; a persona
    /// that fails to start is `Failed` and the team stays.
    pub async fn create_team(self: &Arc<Self>, req: NewTeam) -> Result<Team, String> {
        let _one_at_a_time = self.create_lock.lock().await;
        let settings = self.studio.get();
        if !settings.enabled {
            return Err("Fitur tim belum aktif di Pengaturan".into());
        }
        if !settings.persona_on("orchestrator") {
            return Err("Orchestrator dimatikan di Pengaturan".into());
        }
        let mut seniors = Vec::new();
        for id in &req.seniors {
            let def = persona(id).filter(|p| p.role == Role::Senior).ok_or_else(|| format!("Persona {id} bukan senior"))?;
            if !seniors.iter().any(|p: &&crate::studio::personas::PersonaDef| p.id == def.id) {
                seniors.push(def);
            }
        }
        if let Some(off) = seniors.iter().find(|p| !settings.persona_on(p.id)) {
            return Err(format!("{} dimatikan di Pengaturan", off.label));
        }
        if req.kind == TeamKind::Bebas && seniors.is_empty() && !settings.manual_seniors {
            return Err("Pilih minimal satu senior".into());
        }
        let name = {
            let f = self.lock();
            let taken: Vec<&str> = f.live().filter(|t| t.session == req.session).map(|t| t.name.as_str()).collect();
            let live = f.live_count();
            let limit = settings.team_limit as usize;
            if live >= limit {
                return Err(format!("Batas tim tercapai ({live}/{limit})"));
            }
            let key = if req.kind == TeamKind::Bebas { req.name.as_deref() } else { req.epic_key.as_deref() };
            team_name(req.kind, key, &taken)?
        };
        // Full auto is checked like `set_mode` does, before any herdr call or folder.
        let auto = match req.mode {
            TeamMode::FullAuto => Some(self.prepare_full_auto(&req.cwd, req.kind, req.scope.as_ref(), None)?.0),
            TeamMode::Manual => None,
        };
        // Every mode gets a snapshot, so editing STUDIO.md later cannot loosen the hook.
        let policy = load_layer(Path::new(&req.cwd), &settings).map(|l| take_policy_lenient(&l, (self.clock)()));
        let cwd = Path::new(&req.cwd);
        let project_dir = config_dir_for(cwd, &settings);
        let install_dir = project_dir.clone().or_else(|| dirs::home_dir().map(|h| h.join(".claude")));
        if let Some(dir) = &install_dir {
            let orchestrator = persona("orchestrator").expect("orchestrator persona");
            for p in std::iter::once(orchestrator).chain(seniors.iter().copied()) {
                ensure_installed(dir, p.id)?;
            }
        }
        let config_dir = project_dir.map(|d| d.to_string_lossy().into_owned());
        let env = config_dir.as_ref().map(|d| json!({ "CLAUDE_CONFIG_DIR": d }));
        let results = self.data_dir.join("teams").join(path_part(&req.session)).join(&name);
        std::fs::create_dir_all(&results).map_err(|e| format!("Gagal membuat folder hasil tim: {e}"))?;
        let results_dir = results.to_string_lossy().into_owned();

        let session = req.session.as_str();
        let mut params = json!({ "cwd": req.cwd, "label": name, "focus": true });
        if let Some(e) = &env {
            params["env"] = e.clone();
        }
        let created = self.api.call(session, "workspace.create", params).await.map_err(|e| format!("Gagal membuat space tim: {e}"))?;
        let (ws, first) = created_ids(&created).ok_or("pane awal space tim tidak ditemukan")?;
        let mut panes = vec![first.clone()];
        let mut target = first;
        for i in 0..seniors.len() {
            let direction = if i == 0 { "right" } else { "down" };
            let mut params = json!({ "target_pane_id": target, "direction": direction });
            if let Some(e) = &env {
                params["env"] = e.clone();
            }
            let made = match self.api.call(session, "pane.split", params).await.and_then(|v| new_pane_id(&v)) {
                Ok(id) => id,
                Err(e) => {
                    // A half-built space helps nobody; the team is not created.
                    let _ = self.api.call(session, "workspace.close", json!({ "workspace_id": ws })).await;
                    return Err(format!("Gagal membagi pane tim: {e}"));
                }
            };
            panes.push(made.clone());
            target = made;
        }

        let now = (self.clock)();
        let orchestrator = persona("orchestrator").expect("orchestrator persona");
        let members: Vec<Member> = std::iter::once(orchestrator)
            .chain(seniors.iter().copied())
            .zip(&panes)
            .map(|(p, pane)| Member {
                pane: pane.clone(),
                workspace_id: ws.clone(),
                persona: p.id.to_string(),
                role: p.role,
                field: p.field.map(str::to_string),
                parent: None,
                task_id: None,
                title: None,
                cwd: req.cwd.clone(),
                branch: None,
                state: MemberState::Starting,
                lease_ids: Vec::new(),
                created_ms: now,
                reported_ms: None,
                report_path: None,
                current_task: None,
                context_path: None,
            })
            .collect();
        let team = Team {
            name: name.clone(),
            kind: req.kind,
            mode: req.mode,
            session: req.session.clone(),
            workspace_id: ws,
            cwd: req.cwd.clone(),
            repo: repo_key(cwd),
            config_dir,
            results_dir: results_dir.clone(),
            created_ms: now,
            next_task: 1,
            closed: false,
            paused: false,
            auto,
            policy,
            approvals: Vec::new(),
            members,
        };
        self.mutate(|f| f.teams.push(team.clone()))?;

        let kind_word = match req.kind {
            TeamKind::Bebas => "bebas",
            TeamKind::Epic => "epic",
            TeamKind::Bugfix => "bugfix",
        };
        let mut set = tokio::task::JoinSet::new();
        for m in &team.members {
            let def = persona(&m.persona).expect("persona of member");
            let tail = if m.role == Role::Orchestrator { "tunggu tugas dari user." } else { "tunggu tugas." };
            let prompt = envelope(
                "studio",
                "studio",
                None,
                &format!("Kamu {} tim {name} ({kind_word}). Panggil team_config() lalu {tail}", def.label),
            );
            let (api, session, pane, results_dir) = (self.api.clone(), req.session.clone(), m.pane.clone(), results_dir.clone());
            let label = format!("{} · {name}", def.label);
            let persona_id = m.persona.clone();
            set.spawn(async move {
                // `CLAUDE_CONFIG_DIR` already went in through `env` when the pane was made.
                let r = start_persona(api.as_ref(), &session, &pane, &persona_id, &label, &results_dir, None, &prompt).await;
                (pane, def.label, r)
            });
        }
        let mut outcome = Vec::new();
        while let Some(done) = set.join_next().await {
            match done {
                Ok(o) => outcome.push(o),
                Err(e) => eprintln!("peluncuran persona: {e}"),
            }
        }
        let errors: Vec<String> = outcome
            .iter()
            .filter_map(|(_, label, r)| r.as_ref().err().map(|e| format!("{label}: {e}")))
            .collect();
        let saved = self.mutate(|f| {
            let t = f.teams.iter_mut().find(|t| t.session == req.session && t.name == name)?;
            for (pane, _, r) in &outcome {
                if let Some(m) = t.members.iter_mut().find(|m| m.pane == *pane) {
                    m.state = if r.is_ok() { MemberState::Working } else { MemberState::Failed };
                }
            }
            Some(t.clone())
        })?;
        if !errors.is_empty() {
            self.notifier.alert(&format!("Tim {name} dibuat"), &format!("{} pane gagal: {}", errors.len(), errors.join("; ")));
        }
        let saved = saved.ok_or_else(|| format!("Tim {name} hilang saat dibuat"))?;
        if saved.mode == TeamMode::FullAuto {
            self.announce_full_auto(&saved).await;
            self.label_team(&saved).await;
        }
        Ok(saved)
    }

    /// Releases every lease of the live members (assistant slots too), closes the team's
    /// space and each assistant's space (a failing close is ignored), retires everyone and
    /// marks the team closed. The results folder stays.
    pub async fn close_team(self: &Arc<Self>, session: &str, name: &str) -> Result<(), String> {
        let team = self
            .lock()
            .live()
            .find(|t| t.session == session && t.name == name)
            .cloned()
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
        let mut spaces = vec![team.workspace_id.clone()];
        for m in team.members.iter().filter(|m| m.state != MemberState::Retired) {
            if m.role == Role::Assistant && !spaces.contains(&m.workspace_id) {
                spaces.push(m.workspace_id.clone());
            }
        }
        // A member goes (leases and all) only when its space closed; the rest stays tracked.
        let mut closed: Vec<String> = Vec::new();
        let mut failed: Option<String> = None;
        for ws in spaces {
            match self.close_space(session, &ws).await {
                Ok(()) => closed.push(ws),
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        let gone: Vec<String> = team.members.iter().filter(|m| m.state != MemberState::Retired && closed.contains(&m.workspace_id)).map(|m| m.pane.clone()).collect();
        for pane in &gone {
            self.gate.release_holder(&LeaseHolder { session: session.to_string(), pane: pane.clone() }, true);
        }
        self.mutate(|f| {
            if let Some(t) = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name) {
                for m in t.members.iter_mut().filter(|m| gone.contains(&m.pane)) {
                    m.state = MemberState::Retired;
                }
                t.closed = failed.is_none();
            }
        })?;
        match failed {
            Some(e) => Err(format!("Gagal menutup space tim {name}: {e}")),
            None => Ok(()),
        }
    }
}

/// A session name as one folder name.
fn path_part(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;
    use crate::control::ReplySink;
    use crate::gate::GateName;
    use crate::memory::limits::Limits;
    use crate::memory::sampler::Sample;
    use crate::queue::launch::tests::FakeApi;
    use crate::model::AgentStatus;
    use crate::queue::scheduler::PaneList;
    use crate::studio::personas::{PERSONAS, render_agent_file};
    use crate::studio::settings::TeamSettings;
    use tokio::sync::watch;

    #[derive(Default)]
    pub(crate) struct Events(pub(crate) Mutex<Vec<(String, Value)>>);
    impl Emitter for Events {
        fn emit(&self, event: &str, payload: Value) {
            self.0.lock().unwrap().push((event.into(), payload));
        }
    }

    #[derive(Default)]
    pub(crate) struct Alerts(pub(crate) Mutex<Vec<(String, String)>>);
    impl MemoryNotifier for Alerts {
        fn alert(&self, title: &str, body: &str) {
            self.0.lock().unwrap().push((title.into(), body.into()));
        }
    }

    /// Pane statuses the test sets by hand; a session never set is not attached.
    pub(crate) struct FakePanes {
        lists: Mutex<std::collections::HashMap<String, PaneList>>,
        tx: watch::Sender<u64>,
    }
    impl FakePanes {
        pub(crate) fn new() -> Self {
            Self { lists: Mutex::default(), tx: watch::Sender::new(0) }
        }

        /// Replaces the pane list of `session` and signals a change.
        pub(crate) fn set(&self, session: &str, list: &[(&str, AgentStatus)]) {
            let list = list.iter().map(|(p, s)| (p.to_string(), *s)).collect();
            self.lists.lock().unwrap().insert(session.into(), list);
            self.tx.send_modify(|n| *n += 1);
        }
    }
    impl PaneSource for FakePanes {
        fn panes(&self, session: &str) -> Option<PaneList> {
            self.lists.lock().unwrap().get(session).cloned()
        }
        fn changes(&self) -> watch::Receiver<u64> {
            self.tx.subscribe()
        }
    }

    pub(crate) struct Fx {
        pub(crate) svc: Arc<TeamService>,
        pub(crate) api: Arc<FakeApi>,
        pub(crate) gate: Arc<GateService>,
        pub(crate) panes: Arc<FakePanes>,
        pub(crate) events: Arc<Events>,
        pub(crate) alerts: Arc<Alerts>,
        pub(crate) studio: Arc<StudioSettings>,
        pub(crate) data: tempfile::TempDir,
        pub(crate) repo: tempfile::TempDir,
        pub(crate) cfg: tempfile::TempDir,
        /// The service clock (ms); starts at 1000.
        pub(crate) now: Arc<std::sync::atomic::AtomicU64>,
        _tx: watch::Sender<Sample>,
    }

    fn install_all(cfg: &Path) {
        std::fs::create_dir_all(cfg.join("agents")).unwrap();
        for p in PERSONAS {
            std::fs::write(cfg.join("agents").join(format!("studio-{}.md", p.id)), render_agent_file(p, "inherit")).unwrap();
        }
    }

    pub(crate) fn fx() -> Fx {
        fx_with(Limits::default())
    }

    pub(crate) fn fx_with(limits: Limits) -> Fx {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        let cfg = tempfile::tempdir().unwrap();
        install_all(cfg.path());
        let studio = StudioSettings::new(data.path().to_path_buf(), None);
        let mut s = studio.get();
        s.enabled = true;
        s.team_limit = 2;
        s.project_config_dirs.insert(repo_key(repo.path()).unwrap(), cfg.path().to_string_lossy().into_owned());
        studio.save(s).unwrap();
        let (tx, rx) = watch::channel(Sample { at_ms: 1, avail_mb: 20000, total_mb: 32768, ..Sample::default() });
        let events = Arc::new(Events::default());
        let gate = GateService::with_limits(rx, events.clone(), data.path().to_path_buf(), limits);
        let api = Arc::new(FakeApi::default());
        api.set("workspace.create", Ok(json!({"workspace": {"workspace_id": "w1"}, "root_pane": {"pane_id": "w1:p1"}})));
        for id in ["w1:p2", "w1:p3"] {
            api.reply("pane.split", Ok(json!({"type": "pane_info", "pane": {"pane_id": id}})));
        }
        let alerts = Arc::new(Alerts::default());
        let panes = Arc::new(FakePanes::new());
        let now = Arc::new(std::sync::atomic::AtomicU64::new(1000));
        let clock = now.clone();
        let svc = TeamService::with_clock(
            data.path(),
            gate.clone(),
            api.clone(),
            panes.clone(),
            studio.clone(),
            events.clone(),
            alerts.clone(),
            Arc::new(move || clock.load(std::sync::atomic::Ordering::SeqCst)),
        );
        Fx { svc, api, gate, panes, events, alerts, studio, data, repo, cfg, now, _tx: tx }
    }

    pub(crate) fn req(f: &Fx, seniors: &[&str]) -> NewTeam {
        NewTeam {
            kind: TeamKind::Epic,
            epic_key: Some("toko".into()),
            name: None,
            seniors: seniors.iter().map(|s| s.to_string()).collect(),
            session: "kerja".into(),
            cwd: f.repo.path().to_string_lossy().into_owned(),
            mode: TeamMode::Manual,
            scope: None,
        }
    }

    pub(crate) fn set(f: &Fx, edit: impl FnOnce(&mut TeamSettings)) {
        let mut s = f.studio.get();
        edit(&mut s);
        f.studio.save(s).unwrap();
    }

    fn non_prompt(api: &FakeApi) -> Vec<String> {
        api.methods().into_iter().filter(|m| m != "agent.prompt").collect()
    }

    #[tokio::test]
    async fn creates_epic_with_layout() {
        let f = fx();
        let t = f.svc.create_team(req(&f, &["senior-fe", "senior-qa"])).await.unwrap();
        assert_eq!(t.name, "epic-toko");
        assert_eq!(
            non_prompt(&f.api),
            ["workspace.create", "pane.split", "pane.split", "agent.start", "agent.start", "agent.start"]
        );
        let calls = f.api.calls.lock().unwrap().clone();
        let cfg = f.cfg.path().to_string_lossy().into_owned();
        assert_eq!(calls[0].2["label"], "epic-toko");
        assert_eq!(calls[0].2["focus"], true);
        assert_eq!(calls[0].2["env"], json!({"CLAUDE_CONFIG_DIR": cfg}));
        assert_eq!(calls[1].2["target_pane_id"], "w1:p1");
        assert_eq!(calls[1].2["direction"], "right");
        assert_eq!(calls[1].2["env"], json!({"CLAUDE_CONFIG_DIR": cfg}));
        assert_eq!(calls[2].2["target_pane_id"], "w1:p2");
        assert_eq!(calls[2].2["direction"], "down");
        // The config dir goes through `env`, never typed into the shell.
        assert_eq!(f.api.count("pane.send_text"), 0);
        let starts: Vec<_> = calls.iter().filter(|c| c.1 == "agent.start").map(|c| c.2["pane_id"].as_str().unwrap().to_string()).collect();
        assert_eq!(starts.len(), 3);
        for p in ["w1:p1", "w1:p2", "w1:p3"] {
            assert!(starts.iter().any(|s| s == p), "{p}");
        }
        let prompts: Vec<_> = calls.iter().filter(|c| c.1 == "agent.prompt").map(|c| c.2["text"].as_str().unwrap().to_string()).collect();
        assert!(prompts.contains(&"[studio from=studio persona=studio task=-] Kamu Senior FE tim epic-toko (epic). Panggil team_config() lalu tunggu tugas.".to_string()), "{prompts:?}");
        assert!(prompts.iter().any(|p| p.contains("Kamu Orchestrator tim epic-toko (epic). Panggil team_config() lalu tunggu tugas dari user.")));
        assert_eq!(t.members.len(), 3);
        assert_eq!(t.members[0].role, Role::Orchestrator);
        assert!(t.members.iter().all(|m| m.state == MemberState::Working));
        let on_disk: TeamsFile = read_json(&f.data.path().join(TEAMS_FILE)).unwrap();
        assert_eq!(on_disk.teams.len(), 1);
        assert_eq!(on_disk.teams[0].members.len(), 3);
        assert!(on_disk.teams[0].members.iter().all(|m| m.state == MemberState::Working));
        assert!(f.events.0.lock().unwrap().iter().any(|(e, p)| e == EV_TEAMS && p["teams"][0]["name"] == "epic-toko"));
        assert!(std::path::Path::new(&t.results_dir).is_dir());
        assert!(t.results_dir.ends_with("teams/kerja/epic-toko"), "{}", t.results_dir);
        assert_eq!(f.svc.view().teams.len(), 1);
    }

    #[tokio::test]
    async fn create_checks_in_order() {
        let f = fx();
        set(&f, |s| s.enabled = false);
        let e = f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap_err();
        assert_eq!(e, "Fitur tim belum aktif di Pengaturan");
        set(&f, |s| {
            s.enabled = true;
            s.personas.get_mut("orchestrator").unwrap().enabled = false;
        });
        assert_eq!(f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap_err(), "Orchestrator dimatikan di Pengaturan");
        set(&f, |s| s.personas.get_mut("orchestrator").unwrap().enabled = true);
        assert_eq!(f.svc.create_team(req(&f, &["senior-xx"])).await.unwrap_err(), "Persona senior-xx bukan senior");
        assert_eq!(f.svc.create_team(req(&f, &["fe-assistant"])).await.unwrap_err(), "Persona fe-assistant bukan senior");
        set(&f, |s| s.personas.get_mut("senior-fe").unwrap().enabled = false);
        assert_eq!(f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap_err(), "Senior FE dimatikan di Pengaturan");
        set(&f, |s| {
            s.personas.get_mut("senior-fe").unwrap().enabled = true;
            s.team_limit = 1;
        });
        f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap();
        let calls = f.api.calls.lock().unwrap().len();
        let mut again = req(&f, &["senior-fe"]);
        again.epic_key = Some("lain".into());
        assert_eq!(f.svc.create_team(again).await.unwrap_err(), "Batas tim tercapai (1/1)");
        assert_eq!(f.api.calls.lock().unwrap().len(), calls);
    }

    #[tokio::test]
    async fn bebas_team_names_and_seniors() {
        let f = fx();
        set(&f, |s| {
            s.enabled = true;
            s.manual_seniors = false;
            s.team_limit = 5;
        });
        let bebas = |f: &Fx, name: Option<&str>, seniors: &[&str]| {
            let mut r = req(f, seniors);
            r.kind = TeamKind::Bebas;
            r.epic_key = None;
            r.name = name.map(str::to_string);
            r
        };
        assert_eq!(f.svc.create_team(bebas(&f, None, &[])).await.unwrap_err(), "Pilih minimal satu senior");
        assert!(f.api.calls.lock().unwrap().is_empty());
        assert_eq!(f.svc.create_team(bebas(&f, None, &["senior-fe"])).await.unwrap().name, "tim");
        assert_eq!(f.svc.create_team(bebas(&f, Some(""), &["senior-fe"])).await.unwrap().name, "tim-2");
        let t = f.svc.create_team(bebas(&f, Some("Riset Baru"), &["senior-fe"])).await.unwrap();
        assert_eq!((t.name.as_str(), t.kind), ("riset-baru", TeamKind::Bebas));
        assert_eq!(f.svc.create_team(bebas(&f, Some("riset-baru"), &["senior-fe"])).await.unwrap_err(), "Tim riset-baru sudah ada");
    }

    #[tokio::test]
    async fn refusals_make_no_herdr_call() {
        let f = fx();
        set(&f, |s| s.enabled = false);
        f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap_err();
        set(&f, |s| s.enabled = true);
        let mut bad = req(&f, &["senior-fe"]);
        bad.epic_key = Some("a/b".into());
        assert_eq!(f.svc.create_team(bad).await.unwrap_err(), "Kunci epic hanya huruf, angka, '-'");
        assert!(f.api.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn not_installed_is_refused() {
        let f = fx();
        std::fs::remove_file(f.cfg.path().join("agents/studio-senior-qa.md")).unwrap();
        let e = f.svc.create_team(req(&f, &["senior-fe", "senior-qa"])).await.unwrap_err();
        assert!(e.contains("belum terpasang"), "{e}");
        assert!(f.api.calls.lock().unwrap().is_empty());
        assert!(f.svc.view().teams.is_empty());
    }

    #[tokio::test]
    async fn failed_senior_keeps_team() {
        let f = fx();
        f.api.reply("agent.start", Ok(json!({})));
        f.api.reply("agent.start", Err("boom".into()));
        f.api.reply("agent.start", Ok(json!({})));
        let t = f.svc.create_team(req(&f, &["senior-fe", "senior-qa"])).await.unwrap();
        let failed: Vec<_> = t.members.iter().filter(|m| m.state == MemberState::Failed).collect();
        assert_eq!(failed.len(), 1);
        assert_eq!(t.members.iter().filter(|m| m.state == MemberState::Working).count(), 2);
        let alerts = f.alerts.0.lock().unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].0, "Tim epic-toko dibuat");
        assert!(alerts[0].1.starts_with("1 pane gagal: "), "{}", alerts[0].1);
        assert!(alerts[0].1.contains("boom"));
        drop(alerts);
        let on_disk: TeamsFile = read_json(&f.data.path().join(TEAMS_FILE)).unwrap();
        assert_eq!(on_disk.teams[0].members.iter().filter(|m| m.state == MemberState::Failed).count(), 1);
    }

    #[tokio::test]
    async fn close_releases_and_closes() {
        let f = fx();
        let t = f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap();
        let holder = LeaseHolder { session: "kerja".into(), pane: "w9:p1".into() };
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.gate.lease_slot(GateName::assistant("fe").unwrap(), None, holder.clone(), 5, &out).await.unwrap();
        let asst = Member {
            pane: "w9:p1".into(),
            workspace_id: "w9".into(),
            persona: "fe-assistant".into(),
            role: Role::Assistant,
            field: Some("fe".into()),
            parent: Some("w1:p2".into()),
            task_id: Some("fe-1".into()),
            title: None,
            cwd: t.cwd.clone(),
            branch: None,
            state: MemberState::Working,
            lease_ids: vec![],
            created_ms: 1000,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        };
        f.svc.mutate(|file| file.teams[0].members.push(asst)).unwrap();
        assert_eq!(f.gate.holder_leases(&holder).len(), 1);
        f.api.calls.lock().unwrap().clear();
        f.svc.close_team("kerja", "epic-toko").await.unwrap();
        let closes: Vec<_> = f.api.calls.lock().unwrap().iter().filter(|c| c.1 == "workspace.close").map(|c| c.2["workspace_id"].as_str().unwrap().to_string()).collect();
        assert_eq!(closes, ["w1", "w9"]);
        assert!(f.gate.holder_leases(&holder).is_empty());
        assert!(f.svc.view().teams.is_empty());
        let on_disk: TeamsFile = read_json(&f.data.path().join(TEAMS_FILE)).unwrap();
        assert!(on_disk.teams[0].closed);
        assert!(on_disk.teams[0].members.iter().all(|m| m.state == MemberState::Retired));
        assert!(std::path::Path::new(&t.results_dir).is_dir());
        assert_eq!(f.svc.close_team("kerja", "epic-toko").await.unwrap_err(), "Tim epic-toko tidak ditemukan");
    }

    #[tokio::test]
    async fn caller_info() {
        let f = fx();
        let t = f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap();
        let orch = f.svc.caller(&LeaseHolder { session: "kerja".into(), pane: "w1:p1".into() }).unwrap();
        assert_eq!(orch.persona, "orchestrator");
        assert_eq!(orch.team, "epic-toko");
        assert_eq!(orch.kind, "epic");
        assert_eq!(orch.task_id, None);
        assert_eq!(orch.results_dir, t.results_dir);
        assert_eq!(orch.orchestrator_pane.as_deref(), Some("w1:p1"));
        let asst = Member {
            pane: "w9:p1".into(),
            workspace_id: "w9".into(),
            persona: "fe-assistant".into(),
            role: Role::Assistant,
            field: Some("fe".into()),
            parent: Some("w1:p2".into()),
            task_id: Some("fe-1".into()),
            title: None,
            cwd: t.cwd.clone(),
            branch: None,
            state: MemberState::Working,
            lease_ids: vec![],
            created_ms: 1000,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        };
        f.svc.mutate(|file| file.teams[0].members.push(asst)).unwrap();
        let c = f.svc.caller(&LeaseHolder { session: "kerja".into(), pane: "w9:p1".into() }).unwrap();
        assert_eq!(c.persona, "fe-assistant");
        assert_eq!(c.senior_pane.as_deref(), Some("w1:p2"));
        assert_eq!(c.task_id.as_deref(), Some("fe-1"));
        assert!(c.results_dir.ends_with("tasks/fe-1"), "{}", c.results_dir);
        assert_eq!(c.orchestrator_pane.as_deref(), Some("w1:p1"));
        assert!(f.svc.caller(&LeaseHolder { session: "kerja".into(), pane: "w7:p7".into() }).is_none());
        assert!(f.svc.caller(&LeaseHolder { session: "lain".into(), pane: "w1:p1".into() }).is_none());
    }

    #[tokio::test]
    async fn reloads_from_disk() {
        let f = fx();
        f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap();
        let again = TeamService::new(
            f.data.path(),
            f.gate.clone(),
            f.api.clone(),
            Arc::new(FakePanes::new()),
            f.studio.clone(),
            f.events.clone(),
            f.alerts.clone(),
        );
        assert_eq!(again.view().teams.len(), 1);
    }
}
