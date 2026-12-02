//! User-triggered diagnostics use the active mixed proxy when connected.
use super::connection::{lookup_exit_geo, NodeGeo};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use reqwest::{Client, Proxy};
use serde::Serialize;
use std::time::Duration;
use tauri::State;
use xboard_core::kernel::ConnectionState;
use xboard_core::profile::network::NetworkSettings;

#[tauri::command]
pub fn network_settings(state: State<'_, AppState>) -> CommandResult<NetworkSettings> {
    let store = state
        .persistence
        .get()
        .ok_or_else(|| CommandError::new("persistence", "偏好设置尚未就绪"))?;
    Ok(store.network_settings())
}

#[tauri::command]
pub async fn save_network_settings(
    state: State<'_, AppState>,
    settings: NetworkSettings,
) -> CommandResult<()> {
    settings.validate()?;
    let _lock = state.connection_lock.lock().await;
    let store = state
        .persistence
        .get()
        .ok_or_else(|| CommandError::new("persistence", "偏好设置尚未就绪"))?;
    store.save_network_settings(&settings)?;
    if let Some(manager) = state.kernel.get() {
        manager.set_network_settings(settings);
    }
    Ok(())
}

fn diagnostic_client(state: &AppState) -> CommandResult<Client> {
    let mut builder = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .user_agent("Sufe Desktop network diagnostics")
        .https_only(true);
    match state.kernel.get().map(|m| m.state()).unwrap_or_default() {
        ConnectionState::Connected { mixed_port, .. } => {
            let proxy = Proxy::all(format!("http://127.0.0.1:{mixed_port}"))
                .map_err(|e| CommandError::new("network", e.to_string()))?;
            builder = builder.proxy(proxy);
        }
        ConnectionState::Connecting { .. } => {
            return Err(CommandError::new("connection_busy", "连接状态正在更新"))
        }
        _ => (),
    }
    builder
        .build()
        .map_err(|e| CommandError::new("network", e.to_string()))
}

#[tauri::command]
pub async fn exit_location(state: State<'_, AppState>) -> CommandResult<NodeGeo> {
    let client = diagnostic_client(&state)?;
    lookup_exit_geo(&client, "").await
}

#[derive(Serialize)]
pub struct ServiceProbe {
    name: &'static str,
    status: Option<u16>,
}

async fn probe(client: &Client, name: &'static str, url: &'static str) -> ServiceProbe {
    // Use GET because HEAD is rejected by some otherwise available websites.
    // Only response headers are needed. Never forward account credentials.
    let status = client
        .get(url)
        .send()
        .await
        .ok()
        .map(|r| r.status().as_u16());
    ServiceProbe { name, status }
}

#[tauri::command]
pub async fn check_services(state: State<'_, AppState>) -> CommandResult<Vec<ServiceProbe>> {
    let client = diagnostic_client(&state)?;
    let (chatgpt, claude, gemini) = tokio::join!(
        probe(&client, "ChatGPT", "https://chatgpt.com/"),
        probe(&client, "Claude", "https://claude.ai/"),
        probe(&client, "Gemini", "https://gemini.google.com/")
    );
    Ok(vec![chatgpt, claude, gemini])
}
