//! Subscribe-only node preview.
//!
//! Lets the UI render the full node list before the kernel has ever run —
//! the X-Tunnel-style "open box, see countries" experience. Pulls the user's
//! subscribe URL via the existing `HttpClient`, asks the backend for the
//! Clash flavour, and walks `proxies[]` for `{ name, type, server, port }`.
//! No kernel state is touched; the live `proxies` command keeps owning the
//! kernel-bound view.

use std::collections::HashMap;

use serde::Serialize;
use tauri::State;
use xboard_core::api::SubscribeFetch;
use xboard_core::kernel::{node_probe, KernelKind, ProxyGroup};
use xboard_core::XboardError;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct NodePreview {
    pub name: String,
    /// Lowercase protocol family as it appears in the Clash YAML
    /// (`vless`, `vmess`, `trojan`, `ss`, `hysteria2`, ...).
    pub kind: String,
    pub server: String,
    pub port: u16,
}

#[tauri::command]
pub async fn preview_subscribe_nodes(
    state: State<'_, AppState>,
) -> CommandResult<Vec<NodePreview>> {
    let fetch = fetch_nodes(&state).await?;
    Ok(parse_clash_proxies(&fetch.body))
}

/// Before a connection exists, report the declared groups and inline members.
#[tauri::command]
pub async fn preview_subscribe_groups(
    state: State<'_, AppState>,
) -> CommandResult<Vec<ProxyGroup>> {
    let fetch = fetch_nodes(&state).await?;
    let doc: serde_yaml::Value = serde_yaml::from_slice(&fetch.body).map_err(XboardError::from)?;
    let groups = doc.get("proxy-groups").and_then(|v| v.as_sequence());
    Ok(groups
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let mapping = entry.as_mapping()?;
            let name = str_field(mapping, "name")?;
            let raw = str_field(mapping, "type")?;
            let kind = match raw.as_str() {
                "select" => "Selector",
                "url-test" => "URLTest",
                "fallback" => "Fallback",
                "load-balance" => "LoadBalance",
                "relay" => "Relay",
                _ => &raw,
            }
            .to_owned();
            let all = entry
                .get("proxies")
                .and_then(|v| v.as_sequence())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            Some(ProxyGroup {
                name,
                kind,
                now: None,
                fixed: None,
                all,
            })
        })
        .collect())
}

#[tauri::command]
pub async fn offline_latency_test(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    names: Vec<String>,
) -> CommandResult<HashMap<String, Option<u32>>> {
    static PROBE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _running = PROBE
        .try_lock()
        .map_err(|_| CommandError::new("probe_busy", "A latency test is already running"))?;
    if names.is_empty() || names.len() > node_probe::MAX_PROBE_NODES {
        return Err(CommandError::new(
            "invalid_batch",
            "Invalid latency test batch",
        ));
    }
    let generation = state
        .connection_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    let fetch = fetch_nodes(&state).await?;
    let binary = crate::kernel_slot::active(&app).await?.path;
    let cancelled = async {
        loop {
            if state
                .connection_generation
                .load(std::sync::atomic::Ordering::SeqCst)
                != generation
                || state.snapshot_auth().is_none()
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    };
    tokio::select! {
        result = node_probe::probe_subscription(&binary, &fetch.body, &names) => Ok(result?),
        _ = cancelled => Err(CommandError::new("cancelled", "Latency test cancelled")),
    }
}

async fn fetch_nodes(state: &AppState) -> CommandResult<SubscribeFetch> {
    state
        .snapshot_auth()
        .ok_or_else(|| CommandError::new("unauthorized", "未登录").with_status(401))?;
    let client = state
        .snapshot_client()
        .ok_or_else(|| CommandError::new("not_initialized", "请先选择后端服务地址"))?;
    let subscribe_url = client
        .user_subscribe()
        .await
        .map_err(|_| CommandError::new("subscribe_lookup_failed", "获取订阅链接失败，稍后重试"))?
        .subscribe_url;
    match client
        .fetch_subscribe(&subscribe_url, KernelKind::Mihomo.flag(), None)
        .await
    {
        Ok(fetch) => Ok(fetch),
        Err(XboardError::SubscriptionUnavailable { status }) => Err(CommandError::new(
            "subscription_unavailable",
            "订阅当前不可用，请检查套餐状态后重试",
        )
        .with_status(status)),
        Err(e) => Err(CommandError::new("subscribe_fetch", e.to_string())),
    }
}

fn parse_clash_proxies(body: &[u8]) -> Vec<NodePreview> {
    // The Xboard backend's Clash flavour is YAML with a top-level
    // `proxies:` sequence. Bail quietly on anything that isn't —
    // base64 / Surge / etc. flavours would need their own parsers
    // and we can layer them on later.
    let Ok(doc) = serde_yaml::from_slice::<serde_yaml::Value>(body) else {
        return Vec::new();
    };
    let Some(seq) = doc.get("proxies").and_then(|v| v.as_sequence()) else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(seq.len());
    for entry in seq {
        let Some(map) = entry.as_mapping() else {
            continue;
        };
        let name = str_field(map, "name");
        let server = str_field(map, "server");
        let kind = str_field(map, "type")
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let port = map
            .get(serde_yaml::Value::String("port".into()))
            .and_then(|v| v.as_u64())
            .and_then(|p| u16::try_from(p).ok())
            .unwrap_or(0);

        let (Some(name), Some(server)) = (name, server) else {
            continue;
        };
        if name.is_empty() || server.is_empty() || kind.is_empty() {
            continue;
        }
        out.push(NodePreview {
            name,
            kind,
            server,
            port,
        });
    }
    out
}

fn str_field(map: &serde_yaml::Mapping, key: &str) -> Option<String> {
    map.get(serde_yaml::Value::String(key.into()))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}
