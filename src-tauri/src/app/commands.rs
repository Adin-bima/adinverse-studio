use super::persist::Persisted;
use super::registry::Registry;
use crate::herdr::SessionInfo;
use serde_json::Value;
use std::sync::Arc;
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

type Reg<'a> = State<'a, Arc<Registry>>;

#[tauri::command]
pub async fn list_sessions(reg: Reg<'_>) -> Result<Vec<SessionInfo>, String> {
    reg.list_sessions().await
}

#[tauri::command]
pub async fn load_persisted(reg: Reg<'_>) -> Result<Persisted, String> {
    Ok(reg.load_persisted().await)
}

#[tauri::command]
pub async fn save_persisted(reg: Reg<'_>, p: Persisted) -> Result<(), String> {
    reg.save_persisted(p).await
}

#[tauri::command]
pub async fn attach(
    reg: Reg<'_>,
    name: String,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let sink = Box::new(move |bytes: Vec<u8>| {
        let _ = on_data.send(InvokeResponseBody::Raw(bytes));
    });
    reg.inner().attach(&name, cols, rows, sink).await
}

#[tauri::command]
pub async fn detach(reg: Reg<'_>, name: String) -> Result<(), String> {
    reg.detach(&name).await;
    Ok(())
}

#[tauri::command]
pub async fn create_session(reg: Reg<'_>, name: String, cwd: String) -> Result<(), String> {
    reg.create_session(&name, &cwd).await
}

#[tauri::command]
pub async fn stop_session(reg: Reg<'_>, name: String) -> Result<(), String> {
    reg.stop_session(&name).await
}

#[tauri::command]
pub async fn pty_write(reg: Reg<'_>, name: String, data: String) -> Result<(), String> {
    reg.pty_write(&name, data).await
}

#[tauri::command]
pub async fn pty_resize(reg: Reg<'_>, name: String, cols: u16, rows: u16) -> Result<(), String> {
    reg.pty_resize(&name, cols, rows)
}

#[tauri::command]
pub async fn herdr_call(
    reg: Reg<'_>,
    name: String,
    method: String,
    params: Value,
) -> Result<Value, String> {
    reg.herdr_call(&name, &method, params).await
}

#[tauri::command]
pub async fn set_active_session(reg: Reg<'_>, name: Option<String>) -> Result<(), String> {
    reg.set_active_session(name);
    Ok(())
}
