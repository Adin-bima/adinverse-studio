//! Perakit `team_config`: satu JSON untuk agen (persona aktif, batas, gate, lapisan project).

use super::personas::{ASSISTANT_FIELDS, PERSONAS, Role};
use super::project::{Backend, ProjectLayer};
use super::settings::TeamSettings;
use crate::gate::GateName;
use crate::memory::limits::Limits;
use crate::team::auto::policy::full_auto_blockers;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Siapa yang bertanya; diisi lewat `AppControl::caller_lookup`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallerInfo {
    pub persona: String,
    pub team: String,
    pub kind: String,
    pub results_dir: String,
    pub task_id: Option<String>,
    pub senior_pane: Option<String>,
    pub orchestrator_pane: Option<String>,
    /// `manual` atau `fullAuto`.
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub paused: bool,
    /// `{scope, source, allow, makefile, targets, qa_check_min, items_path}`; hanya di full auto.
    #[serde(default)]
    pub auto: Option<Value>,
}

fn paths(v: Vec<std::path::PathBuf>) -> Vec<String> {
    v.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Orchestrator => "orchestrator",
        Role::Senior => "senior",
        Role::Assistant => "assistant",
    }
}

fn project_json(settings: &TeamSettings, l: &ProjectLayer, caller: Option<&CallerInfo>) -> Value {
    // Persona terpasang saja yang relevan bagi pemanggil tanpa identitas.
    let (rules, skills) = match caller {
        Some(c) => (json!(paths(l.rules_for(&c.persona))), json!(l.skills_for(&c.persona))),
        None => {
            let ids: Vec<&str> = settings.installed_personas().iter().map(|p| p.id).collect();
            (
                Value::Object(ids.iter().map(|id| (id.to_string(), json!(paths(l.rules_for(id))))).collect()),
                Value::Object(ids.iter().map(|id| (id.to_string(), json!(l.skills_for(id)))).collect()),
            )
        }
    };
    json!({
        "studio_md": l.path.to_string_lossy(),
        "rules": rules,
        "skills": skills,
        "heavy_commands": l.heavy_patterns(),
        "browser_commands": l.browser_patterns(),
        "pools": l.front.account_pools.keys().collect::<Vec<_>>(),
        "backend": match l.front.backend { Backend::Own => "own", Backend::External => "external" },
        "done_definition": l.has_done_definition(),
        "errors": l.errors,
        "warnings": l.warnings,
        "auto": {
            "makefile": l.front.auto.makefile,
            "targets": l.external_targets(),
            "suggested_allow": l.front.auto.external,
            "full_auto_blockers": full_auto_blockers(settings.enabled, Some(l)),
        },
    })
}

pub fn team_config(
    settings: &TeamSettings,
    limits: &Limits,
    layer: Option<&ProjectLayer>,
    caller: Option<&CallerInfo>,
) -> Value {
    let assistant_limits: serde_json::Map<String, Value> = ASSISTANT_FIELDS
        .iter()
        .map(|f| {
            let laptop = settings.assistant_limit(f);
            let v = layer.and_then(|l| l.front.limits.get(*f)).map_or(laptop, |p| laptop.min(*p));
            (f.to_string(), json!(v))
        })
        .collect();
    let assistant_modes: serde_json::Map<String, Value> =
        ASSISTANT_FIELDS.iter().map(|f| (f.to_string(), json!(settings.assistant_mode(f).as_str()))).collect();
    let installed = settings.installed_personas();
    let personas: Vec<Value> = PERSONAS
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "label": p.label,
                "role": role_name(p.role),
                "enabled": installed.iter().any(|i| i.id == p.id),
                "model": settings.model_of(p.id),
            })
        })
        .collect();
    json!({
        "enabled": settings.enabled,
        "persona": caller.map(|c| c.persona.as_str()),
        "team": caller.map(|c| json!({
            "name": c.team,
            "kind": c.kind,
            "results_dir": c.results_dir,
            "task_id": c.task_id,
            "senior_pane": c.senior_pane,
            "orchestrator_pane": c.orchestrator_pane,
            "mode": c.mode,
            "paused": c.paused,
            "auto": c.auto,
        })),
        "personas": personas,
        "assistant_limits": assistant_limits,
        "assistant_modes": assistant_modes,
        "total_assistants": settings.total_assistants,
        "team_limit": settings.team_limit,
        "gates": [
            { "gate": "heavy", "slots": limits.slots_for(&GateName::heavy()) },
            { "gate": "browser", "slots": limits.slots_for(&GateName::browser()) },
        ],
        "project": layer.map(|l| project_json(settings, l, caller)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::project::parse_studio;
    use crate::studio::settings::{Preset, preset_values};
    use std::path::Path;

    const DOC: &str = "---
version: 1
rules:
  all: [docs/agent/umum.md]
  senior-fe: [docs/agent/fe.md]
heavy_commands: [\"pnpm exec vitest\", \"cargo test\"]
account_pools:
  admin: { accounts: [ADMIN1] }
limits: { fe: 4 }
---
## Definisi selesai
Lolos review.
";

    fn kuat() -> TeamSettings {
        let v = preset_values(Preset::Kuat);
        TeamSettings { enabled: true, assistant_limits: v.assistant_limits, total_assistants: v.total_assistants, ..TeamSettings::default_for(None) }
    }

    fn layer() -> ProjectLayer {
        parse_studio(DOC, Path::new("/proj/STUDIO.md"))
    }

    fn caller() -> CallerInfo {
        CallerInfo {
            persona: "senior-fe".into(),
            team: "tim-a".into(),
            kind: "feature".into(),
            results_dir: "/r".into(),
            task_id: None,
            senior_pane: None,
            orchestrator_pane: Some("p9".into()),
            mode: "manual".into(),
            paused: false,
            auto: None,
        }
    }

    #[test]
    fn auto_fields() {
        let mut c = caller();
        c.mode = "fullAuto".into();
        c.auto = Some(json!({"scope": "plans", "source": "p.md", "allow": ["push"], "makefile": "ops/studio.mk", "targets": [], "qa_check_min": 30, "items_path": null}));
        let v = team_config(&kuat(), &Limits::default(), Some(&layer()), Some(&c));
        assert_eq!(v["team"]["mode"], "fullAuto");
        assert_eq!(v["team"]["paused"], false);
        assert_eq!(v["team"]["auto"]["allow"], json!(["push"]));
        let blockers = v["project"]["auto"]["full_auto_blockers"].as_array().unwrap();
        assert!(blockers.iter().any(|b| b.as_str().unwrap().contains("auto.makefile belum diisi")));
        assert!(v["project"]["auto"]["makefile"].is_null());
        let v = team_config(&kuat(), &Limits::default(), Some(&layer()), Some(&caller()));
        assert_eq!(v["team"]["mode"], "manual");
        assert!(v["team"]["auto"].is_null());
    }

    #[test]
    fn effective_limits_and_project() {
        let l = layer();
        let limits = Limits { heavy_slots: 3, browser_slots: 5, ..Limits::default() };
        let v = team_config(&kuat(), &limits, Some(&l), None);
        assert_eq!(v["enabled"], true);
        assert_eq!(v["assistant_limits"]["fe"], 4);
        assert_eq!(v["assistant_limits"]["qa"], 10);
        assert_eq!(v["gates"], json!([{"gate": "heavy", "slots": 3}, {"gate": "browser", "slots": 5}]));
        assert_eq!(v["project"]["heavy_commands"], json!(["pnpm exec vitest", "cargo test"]));
        assert_eq!(v["project"]["done_definition"], true);
        assert_eq!(v["project"]["pools"], json!(["admin"]));
        assert_eq!(v["project"]["backend"], "own");
        assert_eq!(v["personas"].as_array().unwrap().len(), 11);
    }

    #[test]
    fn caller_gets_own_rules() {
        let l = layer();
        let v = team_config(&kuat(), &Limits::default(), Some(&l), Some(&caller()));
        assert_eq!(v["persona"], "senior-fe");
        assert_eq!(v["team"]["name"], "tim-a");
        assert_eq!(v["team"]["orchestrator_pane"], "p9");
        assert_eq!(v["project"]["rules"], json!(["/proj/docs/agent/umum.md", "/proj/docs/agent/fe.md"]));
        let v = team_config(&kuat(), &Limits::default(), Some(&l), None);
        assert_eq!(v["project"]["rules"]["senior-fe"].as_array().unwrap().len(), 2);
        assert_eq!(v["project"]["rules"]["senior-qa"].as_array().unwrap().len(), 1);
        assert!(v["persona"].is_null());
        assert!(v["team"].is_null());
    }

    #[test]
    fn off_and_no_project() {
        let s = TeamSettings::default_for(None);
        let v = team_config(&s, &Limits::default(), None, None);
        assert_eq!(v["enabled"], false);
        assert!(v["project"].is_null());
        assert!(v["team"].is_null());
    }

    #[test]
    fn reports_assistant_modes() {
        let mut s = kuat();
        s.assistant_modes.insert("fe".into(), crate::studio::settings::AssistantMode::Subagent);
        let v = team_config(&s, &Limits::default(), None, None);
        assert_eq!(v["assistant_modes"], json!({"fe": "subagent", "qa": "pane", "be": "pane", "product": "pane"}));
    }
}
