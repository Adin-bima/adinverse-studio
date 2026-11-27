//! Team tools: one request to the GUI's `TeamService`, answered after zero or more `Waiting`.

use super::tools::{McpCtx, unexpected};
use crate::control::{self, Reply, Request};
use crate::gate::lease::LeaseHolder;
use crate::team::ops::TeamOp;
use serde_json::Value;
use std::time::Duration;

const NEEDS_GUI: &str = "Adinverse Studio belum berjalan; tim butuh aplikasi terbuka";

/// Runs `op` as the pane this MCP server runs in (the holder comes from the pane's env,
/// never from an argument).
pub async fn team_call(ctx: &McpCtx, op: TeamOp) -> Result<Value, String> {
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    let mut conn = control::connect(&ctx.control).await.ok_or(NEEDS_GUI)?;
    let mut reply = control::request(&mut conn, &Request::Team { holder, op }).await;
    loop {
        match reply {
            Ok(Reply::Waiting { .. }) => {}
            Ok(Reply::Json(v)) => return Ok(v),
            Ok(other) => return Err(unexpected(other)),
            Err(e) => return Err(e),
        }
        reply = control::next_reply_timeout(&mut conn, Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::store::Origin;

    fn ctx(dir: &std::path::Path, origin: Origin) -> McpCtx {
        McpCtx { data_dir: dir.to_path_buf(), control: "nope".into(), origin, fake_avail_mb: None, cwd: None }
    }

    #[tokio::test]
    async fn needs_gui_and_pane() {
        let dir = tempfile::tempdir().unwrap();
        let op = || TeamOp::SpawnSenior { persona: "senior-be".into() };
        let with_pane = Origin { session: Some("s".into()), pane_id: Some("p1".into()), ..Default::default() };
        let e = team_call(&ctx(dir.path(), with_pane), op()).await.unwrap_err();
        assert!(e.contains("belum berjalan"), "{e}");
        let e = team_call(&ctx(dir.path(), Origin::default()), op()).await.unwrap_err();
        assert!(e.contains("pane herdr"), "{e}");
    }
}
