//! Scope of a full-auto team: items and their states. Pure.

use crate::team::auto::policy::AutoPolicy;
use crate::team::model::TeamKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScopeKind {
    Plans,
    Epic,
    Query,
}

impl ScopeKind {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Plans => "plans",
            Self::Epic => "epic",
            Self::Query => "query",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Antre,
    Kerja,
    NungguQa,
    Selesai,
    Buntu,
}

impl ItemState {
    fn word(self) -> &'static str {
        match self {
            Self::Antre => "antre",
            Self::Kerja => "kerja",
            Self::NungguQa => "nunggu_qa",
            Self::Selesai => "selesai",
            Self::Buntu => "buntu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeItem {
    pub id: String,
    pub title: String,
    pub state: ItemState,
    pub note: Option<String>,
    pub commit: Option<String>,
    pub pr: Option<String>,
    pub qa: Option<String>,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoRun {
    pub scope: ScopeKind,
    /// Plan paths one per line, an epic key, or the query text.
    pub source: String,
    pub items: Vec<ScopeItem>,
    pub items_set: bool,
    pub qa_check_min: u32,
    pub last_qa_check_ms: u64,
    pub finished: bool,
    pub policy: AutoPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeReq {
    pub kind: ScopeKind,
    pub source: String,
    pub qa_check_min: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Updated,
    BecameStuck,
    LeftStuck,
    AllDone,
}

fn new_item(id: String, title: String, now: u64) -> ScopeItem {
    ScopeItem { id, title, state: ItemState::Antre, note: None, commit: None, pr: None, qa: None, updated_ms: now }
}

pub fn validate_scope(req: &ScopeReq, team_kind: TeamKind) -> Result<(Vec<ScopeItem>, u32), String> {
    if req.source.trim().is_empty() {
        return Err("Lingkup wajib diisi".into());
    }
    if req.kind == ScopeKind::Epic && team_kind != TeamKind::Epic {
        return Err("Lingkup epic hanya untuk tim epic".into());
    }
    let min = req.qa_check_min.unwrap_or(30);
    if !(5..=240).contains(&min) {
        return Err("Interval cek QA 5 sampai 240 menit".into());
    }
    let items = if req.kind == ScopeKind::Plans {
        let lines: Vec<&str> = req.source.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.len() > 50 {
            return Err("Maks 50 plan".into());
        }
        lines.iter().enumerate().map(|(i, l)| new_item(format!("plan-{}", i + 1), l.to_string(), 0)).collect()
    } else {
        Vec::new()
    };
    Ok((items, min))
}

/// Epic/query orchestrators fill the items once.
pub fn set_items(run: &mut AutoRun, items: Vec<(String, String)>, now: u64) -> Result<usize, String> {
    if run.items_set {
        return Err("Butir lingkup sudah diambil saat mulai".into());
    }
    if items.is_empty() || items.len() > 200 {
        return Err("Butir harus 1 sampai 200".into());
    }
    let mut seen: Vec<&str> = Vec::new();
    for (id, _) in &items {
        if id.trim().is_empty() || seen.contains(&id.as_str()) {
            return Err(format!("Id butir ganda atau kosong: {id}"));
        }
        seen.push(id);
    }
    let n = items.len();
    run.items = items.into_iter().map(|(id, t)| new_item(id, t, now)).collect();
    run.items_set = true;
    Ok(n)
}

#[allow(clippy::too_many_arguments)]
pub fn progress(
    run: &mut AutoRun,
    id: &str,
    state: ItemState,
    note: Option<String>,
    commit: Option<String>,
    pr: Option<String>,
    qa: Option<String>,
    now: u64,
) -> Result<Progress, String> {
    let idx = run.items.iter().position(|i| i.id == id).ok_or_else(|| format!("Butir {id} tidak ada"))?;
    if run.finished {
        return Err("Lingkup sudah selesai".into());
    }
    if state == ItemState::Antre {
        return Err("Status antre hanya dari Studio".into());
    }
    let keep = |v: Option<String>| v.filter(|s| !s.is_empty());
    let (note, commit, pr, qa) = (keep(note), keep(commit), keep(pr), keep(qa));
    if state == ItemState::Buntu && note.is_none() {
        return Err("Butir buntu wajib berisi pertanyaan di note".into());
    }
    // Plans run in list order: every change but `buntu` needs the previous plan done.
    if run.scope == ScopeKind::Plans && state != ItemState::Buntu && idx > 0 {
        let prev = &run.items[idx - 1];
        if prev.state != ItemState::Selesai {
            return Err(format!("Plan berurutan: selesaikan {} dulu", prev.id));
        }
    }
    // Epic and query items go through the company QA wait before they are done, unless the
    // note says QA was not needed.
    if matches!(run.scope, ScopeKind::Epic | ScopeKind::Query) && state == ItemState::Selesai {
        let from = run.items[idx].state;
        let no_qa = from == ItemState::Kerja
            && note.as_deref().is_some_and(|n| {
                let n = n.to_lowercase();
                n.contains("tanpa qa") || n.contains("qa tidak perlu") || n.contains("tidak perlu qa")
            });
        if from != ItemState::NungguQa && from != ItemState::Selesai && !no_qa {
            return Err(format!("Butir {id} harus lewat nunggu_qa dulu (atau beri note \"tanpa QA\" bila QA tidak perlu)"));
        }
    }
    let item = &mut run.items[idx];
    let was_stuck = item.state == ItemState::Buntu;
    item.state = state;
    if note.is_some() {
        item.note = note;
    }
    if commit.is_some() {
        item.commit = commit;
    }
    if pr.is_some() {
        item.pr = pr;
    }
    if qa.is_some() {
        item.qa = qa;
    }
    item.updated_ms = now;
    Ok(if run.items.iter().all(|i| i.state == ItemState::Selesai) {
        Progress::AllDone
    } else if state == ItemState::Buntu && !was_stuck {
        Progress::BecameStuck
    } else if was_stuck && state != ItemState::Buntu {
        Progress::LeftStuck
    } else {
        Progress::Updated
    })
}

pub fn allow_warnings(allow: &[String], scope: ScopeKind) -> Vec<String> {
    let has = |t: &str| allow.iter().any(|a| a == t);
    let mut out = Vec::new();
    if has("merge-release") {
        out.push("merge-release menggabungkan ke branch rilis tanpa kamu".to_string());
    }
    if matches!(scope, ScopeKind::Epic | ScopeKind::Query)
        && !["merge-shared", "tracker-transition", "tracker-comment"].iter().all(|t| has(t))
    {
        out.push(
            "Serah terima ke QA perusahaan akan berhenti di daftar approval (izinkan merge-shared, tracker-transition, tracker-comment)"
                .to_string(),
        );
    }
    out
}

fn cell(v: &str) -> String {
    let t = v.replace('|', "\\|").replace('\n', " ");
    if t.trim().is_empty() { "-".into() } else { t }
}

pub fn final_report(team: &str, run: &AutoRun, at: &str) -> String {
    let first = run.source.lines().next().unwrap_or("");
    let mut s = format!(
        "# Laporan akhir {team}\n\nWaktu: {at}\nLingkup: {} — {first}\n\n| Butir | Judul | Hasil | Commit | PR | QA |\n|---|---|---|---|---|---|\n",
        run.scope.word()
    );
    for i in &run.items {
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            cell(&i.id),
            cell(&i.title),
            i.state.word(),
            cell(i.commit.as_deref().unwrap_or("")),
            cell(i.pr.as_deref().unwrap_or("")),
            cell(i.qa.as_deref().unwrap_or("")),
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(kind: ScopeKind, source: &str, min: Option<u32>) -> ScopeReq {
        ScopeReq { kind, source: source.into(), qa_check_min: min }
    }

    fn run(scope: ScopeKind, n: usize) -> AutoRun {
        AutoRun {
            scope,
            source: "a.md".into(),
            items: (1..=n).map(|i| new_item(format!("plan-{i}"), format!("p{i}.md"), 0)).collect(),
            items_set: true,
            qa_check_min: 30,
            last_qa_check_ms: 0,
            finished: false,
            policy: AutoPolicy::default(),
        }
    }

    fn go(r: &mut AutoRun, id: &str, s: ItemState, note: Option<&str>) -> Result<Progress, String> {
        progress(r, id, s, note.map(String::from), None, None, None, 5)
    }

    #[test]
    fn validate_cases() {
        let (items, min) = validate_scope(&req(ScopeKind::Plans, "a.md\n\nb.md", None), TeamKind::Epic).unwrap();
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["plan-1", "plan-2"]);
        assert!(items.iter().all(|i| i.state == ItemState::Antre));
        assert_eq!(min, 30);
        let many = (0..51).map(|i| format!("{i}.md")).collect::<Vec<_>>().join("\n");
        assert_eq!(validate_scope(&req(ScopeKind::Plans, &many, None), TeamKind::Epic).unwrap_err(), "Maks 50 plan");
        assert_eq!(
            validate_scope(&req(ScopeKind::Epic, "TOKO-1", None), TeamKind::Bugfix).unwrap_err(),
            "Lingkup epic hanya untuk tim epic"
        );
        assert_eq!(
            validate_scope(&req(ScopeKind::Epic, "TOKO-1", None), TeamKind::Bebas).unwrap_err(),
            "Lingkup epic hanya untuk tim epic"
        );
        assert_eq!(validate_scope(&req(ScopeKind::Plans, "a.md", None), TeamKind::Bebas).unwrap().0.len(), 1);
        assert!(validate_scope(&req(ScopeKind::Query, "x", None), TeamKind::Bebas).unwrap().0.is_empty());
        assert_eq!(
            validate_scope(&req(ScopeKind::Query, "x", Some(4)), TeamKind::Epic).unwrap_err(),
            "Interval cek QA 5 sampai 240 menit"
        );
        assert_eq!(validate_scope(&req(ScopeKind::Query, " ", None), TeamKind::Epic).unwrap_err(), "Lingkup wajib diisi");
        assert!(validate_scope(&req(ScopeKind::Epic, "TOKO-1", Some(240)), TeamKind::Epic).unwrap().0.is_empty());
    }

    #[test]
    fn set_items_once() {
        let mut r = run(ScopeKind::Query, 0);
        r.items_set = false;
        assert!(set_items(&mut r, vec![("a".into(), "A".into()), ("a".into(), "B".into())], 1)
            .unwrap_err()
            .contains("Id butir ganda atau kosong"));
        assert_eq!(set_items(&mut r, vec![("a".into(), "A".into()), ("b".into(), "B".into())], 1), Ok(2));
        assert!(set_items(&mut r, vec![("c".into(), "C".into())], 2).unwrap_err().contains("sudah diambil"));
    }

    #[test]
    fn plans_in_order() {
        let mut r = run(ScopeKind::Plans, 2);
        assert_eq!(go(&mut r, "plan-2", ItemState::Kerja, None).unwrap_err(), "Plan berurutan: selesaikan plan-1 dulu");
        assert!(go(&mut r, "plan-1", ItemState::Kerja, None).is_ok());
        assert!(go(&mut r, "plan-1", ItemState::Selesai, None).is_ok());
        assert!(go(&mut r, "plan-2", ItemState::Kerja, None).is_ok());
    }

    /// I8: the order holds for every state change but `buntu`.
    #[test]
    fn plans_order_holds_for_every_state() {
        let mut r = run(ScopeKind::Plans, 3);
        for st in [ItemState::Selesai, ItemState::NungguQa, ItemState::Kerja] {
            assert_eq!(go(&mut r, "plan-2", st, None).unwrap_err(), "Plan berurutan: selesaikan plan-1 dulu");
        }
        // Stuck is the way out when a plan cannot go on, whatever the order.
        assert_eq!(go(&mut r, "plan-2", ItemState::Buntu, Some("butuh jawaban?")), Ok(Progress::BecameStuck));
        assert_eq!(r.items[1].state, ItemState::Buntu);
        assert_eq!(go(&mut r, "plan-3", ItemState::Selesai, None).unwrap_err(), "Plan berurutan: selesaikan plan-2 dulu");
        assert!(go(&mut r, "plan-1", ItemState::Selesai, None).is_ok());
    }

    /// I8: epic and query items cannot skip the company QA wait.
    #[test]
    fn epic_and_query_need_qa_wait_before_done() {
        for kind in [ScopeKind::Epic, ScopeKind::Query] {
            let mut r = run(kind, 2);
            for from in [ItemState::Antre, ItemState::Kerja] {
                r.items[0].state = from;
                let e = go(&mut r, "plan-1", ItemState::Selesai, None).unwrap_err();
                assert!(e.contains("nunggu_qa"), "{e}");
                assert_eq!(r.items[0].state, from);
            }
            r.items[0].state = ItemState::Buntu;
            assert!(go(&mut r, "plan-1", ItemState::Selesai, Some("tanpa QA")).is_err());
            r.items[0].state = ItemState::Kerja;
            assert!(go(&mut r, "plan-1", ItemState::Selesai, Some("hanya docs, tanpa QA")).is_ok());
            assert!(go(&mut r, "plan-2", ItemState::NungguQa, None).is_ok());
            assert!(go(&mut r, "plan-2", ItemState::Selesai, None).is_ok());
        }
    }

    #[test]
    fn progress_transitions() {
        let mut r = run(ScopeKind::Epic, 2);
        assert_eq!(go(&mut r, "x", ItemState::Kerja, None).unwrap_err(), "Butir x tidak ada");
        assert_eq!(go(&mut r, "plan-1", ItemState::Antre, None).unwrap_err(), "Status antre hanya dari Studio");
        assert_eq!(
            go(&mut r, "plan-1", ItemState::Buntu, None).unwrap_err(),
            "Butir buntu wajib berisi pertanyaan di note"
        );
        assert_eq!(go(&mut r, "plan-1", ItemState::Buntu, Some("pilih A atau B?")), Ok(Progress::BecameStuck));
        assert_eq!(go(&mut r, "plan-1", ItemState::Kerja, None), Ok(Progress::LeftStuck));
        assert_eq!(r.items[0].note.as_deref(), Some("pilih A atau B?"));
        assert_eq!(go(&mut r, "plan-1", ItemState::NungguQa, None), Ok(Progress::Updated));
        assert_eq!(go(&mut r, "plan-1", ItemState::Selesai, None), Ok(Progress::Updated));
        assert_eq!(go(&mut r, "plan-2", ItemState::NungguQa, None), Ok(Progress::Updated));
        assert_eq!(go(&mut r, "plan-2", ItemState::Selesai, None), Ok(Progress::AllDone));
        r.finished = true;
        assert_eq!(go(&mut r, "plan-1", ItemState::Kerja, None).unwrap_err(), "Lingkup sudah selesai");
    }

    #[test]
    fn allow_warnings_cases() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let w = allow_warnings(&s(&["push"]), ScopeKind::Query);
        assert!(w.iter().any(|x| x.contains("Serah terima ke QA perusahaan")));
        let w = allow_warnings(
            &s(&["merge-release", "merge-shared", "tracker-transition", "tracker-comment"]),
            ScopeKind::Epic,
        );
        assert_eq!(w, vec!["merge-release menggabungkan ke branch rilis tanpa kamu"]);
        assert!(allow_warnings(&[], ScopeKind::Plans).is_empty());
    }

    #[test]
    fn final_report_table() {
        let mut r = run(ScopeKind::Plans, 2);
        r.items[0].state = ItemState::Selesai;
        r.items[0].commit = Some("abc123".into());
        r.items[0].pr = Some("a|b".into());
        let t = final_report("epic-toko", &r, "2026-11-28T10:00:00+07:00");
        assert!(t.starts_with("# Laporan akhir epic-toko\n"));
        assert!(t.contains("Waktu: 2026-11-28T10:00:00+07:00"));
        assert!(t.contains("Lingkup: plans — a.md"));
        assert!(t.contains("| plan-1 | p1.md | selesai | abc123 | a\\|b | - |"), "{t}");
        assert!(t.contains("| plan-2 | p2.md | antre | - | - | - |"), "{t}");
    }
}
