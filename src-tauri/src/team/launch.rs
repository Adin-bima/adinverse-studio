//! Starts a persona in a pane: `claude --agent studio-<persona>` with the team results
//! folder, after pointing the pane's shell at the project's `CLAUDE_CONFIG_DIR`.

use crate::mcp::agents::quote_path;
use crate::queue::launch::{HerdrApi, start_in_pane};
use crate::studio::personas::{agent_name, is_managed, persona};
use serde_json::{Value, json};
use std::path::Path;

/// Arguments that make `claude` run as the persona and write to the team results folder.
pub fn persona_args(persona: &str, results_dir: &str) -> Vec<String> {
    vec!["--agent".into(), agent_name(persona), "--add-dir".into(), results_dir.into()]
}

/// Pane id from a `pane.split` result (`pane.pane_id`, or a bare `pane_id`).
pub fn new_pane_id(v: &Value) -> Result<String, String> {
    let id = v.pointer("/pane/pane_id").or_else(|| v.get("pane_id")).and_then(Value::as_str).filter(|s| !s.is_empty());
    id.map(str::to_string).ok_or_else(|| "pane baru tidak ditemukan di balasan herdr".to_string())
}

/// Points the pane's shell at the project's config dir (`agent.start` takes no env), by
/// typing the export. `None` leaves the pane as it is.
pub async fn set_config_dir(api: &dyn HerdrApi, session: &str, pane: &str, dir: Option<&str>) -> Result<(), String> {
    let Some(d) = dir else { return Ok(()) };
    let text = format!("export CLAUDE_CONFIG_DIR={}", quote_path(Path::new(d), cfg!(windows)));
    api.call(session, "pane.send_text", json!({ "pane_id": pane, "text": text })).await?;
    api.call(session, "pane.send_keys", json!({ "pane_id": pane, "keys": ["enter"] })).await?;
    Ok(())
}

/// Starts `persona` in `pane` and sends its first prompt. `agent_label` is the herdr agent name.
#[allow(clippy::too_many_arguments)]
pub async fn start_persona(
    api: &dyn HerdrApi,
    session: &str,
    pane: &str,
    persona: &str,
    agent_label: &str,
    results_dir: &str,
    config_dir: Option<&str>,
    prompt: &str,
) -> Result<(), String> {
    set_config_dir(api, session, pane, config_dir).await?;
    start_in_pane(api, session, pane, agent_label, "claude", &persona_args(persona, results_dir), prompt).await
}

/// The persona file must exist in `config_dir` and carry the Studio mark.
pub fn ensure_installed(config_dir: &Path, persona_id: &str) -> Result<(), String> {
    let file = config_dir.join("agents").join(format!("{}.md", agent_name(persona_id)));
    if std::fs::read_to_string(&file).is_ok_and(|t| is_managed(&t)) {
        return Ok(());
    }
    let label = persona(persona_id).map_or(persona_id, |p| p.label);
    Err(format!(
        "Persona {label} belum terpasang di {}; pilih dir itu di Pengaturan → Tim lalu Simpan",
        config_dir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::launch::tests::FakeApi;
    use crate::studio::personas::render_agent_file;

    #[tokio::test]
    async fn persona_start_sequence() {
        let api = FakeApi::default();
        start_persona(&api, "s", "p1", "senior-fe", "Senior FE", "/data/teams/s/epic-toko", Some("/home/u/.claude-kerja"), "halo")
            .await
            .unwrap();
        assert_eq!(api.methods(), ["pane.send_text", "pane.send_keys", "agent.start", "agent.prompt"]);
        let calls = api.calls.lock().unwrap();
        assert_eq!(calls[0].2, json!({"pane_id": "p1", "text": "export CLAUDE_CONFIG_DIR=/home/u/.claude-kerja"}));
        assert_eq!(calls[1].2, json!({"pane_id": "p1", "keys": ["enter"]}));
        assert_eq!(calls[2].2["kind"], "claude");
        assert_eq!(calls[2].2["pane_id"], "p1");
        assert_eq!(calls[2].2["args"], json!(["--agent", "studio-senior-fe", "--add-dir", "/data/teams/s/epic-toko"]));
        drop(calls);
        let api = FakeApi::default();
        start_persona(&api, "s", "p1", "senior-fe", "Senior FE", "/r", None, "halo").await.unwrap();
        assert_eq!(api.methods(), ["agent.start", "agent.prompt"]);
    }

    #[test]
    fn new_pane_id_shapes() {
        assert_eq!(new_pane_id(&json!({"type": "pane_info", "pane": {"pane_id": "w1:p2"}})).unwrap(), "w1:p2");
        assert_eq!(new_pane_id(&json!({"pane_id": "w1:p3"})).unwrap(), "w1:p3");
        assert!(new_pane_id(&json!({})).is_err());
        assert!(new_pane_id(&json!({"pane": {"pane_id": ""}})).is_err());
    }

    #[test]
    fn ensure_installed_checks_mark() {
        let d = tempfile::tempdir().unwrap();
        let e = ensure_installed(d.path(), "senior-fe").unwrap_err();
        assert!(e.contains("belum terpasang"), "{e}");
        std::fs::create_dir_all(d.path().join("agents")).unwrap();
        let f = d.path().join("agents/studio-senior-fe.md");
        std::fs::write(&f, "---\nname: studio-senior-fe\n---\nbuatan sendiri\n").unwrap();
        assert!(ensure_installed(d.path(), "senior-fe").unwrap_err().contains("belum terpasang"));
        std::fs::write(&f, render_agent_file(persona("senior-fe").unwrap(), "inherit")).unwrap();
        ensure_installed(d.path(), "senior-fe").unwrap();
    }
}
