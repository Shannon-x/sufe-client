//! System tray: quick connect, mode switches and node selection without
//! opening the window.
//!
//! The tray never decides anything. Every action is emitted as a `tray://*`
//! event and handled by the frontend connection store, so auth and
//! kernel-readiness checks live in one place. In the other direction the
//! frontend pushes a [`TraySnapshot`] whenever something the menu shows has
//! changed, and the menu is rebuilt from it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use xboard_core::kernel::{ConnectionState, OutboundMode, TunnelMode};

pub const TRAY_ID: &str = "xboard-main";
/// A native menu with hundreds of rows is unusable; past this many nodes the
/// menu ends with a shortcut to the full node page instead.
const MAX_TRAY_NODES: usize = 20;
const NODE_ID_PREFIX: &str = "tray-node-";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
enum TrayLocale {
    #[default]
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en-US")]
    English,
}

impl TrayLocale {
    fn text(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Chinese => zh,
            Self::English => en,
        }
    }
}

/// Everything the menu needs to know, as last reported by the frontend.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TraySnapshot {
    locale: TrayLocale,
    pub signed_in: bool,
    pub connected: bool,
    pub busy: bool,
    pub tunnel_mode: TunnelMode,
    pub outbound_mode: OutboundMode,
    /// Proxy group the node rows belong to.
    pub group: Option<String>,
    /// Selectable members of `group`, in display order.
    pub nodes: Vec<String>,
    /// Currently selected member of `group`.
    pub current: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct NodeChoice {
    group: String,
    name: String,
}

#[derive(Default)]
pub struct TrayState {
    snapshot: Mutex<TraySnapshot>,
    connection: Mutex<Option<ConnectionState>>,
}

/// One row of the node submenu.
#[derive(Debug, PartialEq, Eq)]
struct NodeRow {
    /// Index into `TraySnapshot::nodes`; encoded in the menu item id.
    index: usize,
    checked: bool,
}

/// Pick which nodes get a row. The selected node always gets one, even when
/// it sits past the cap, so the menu never hides the current choice.
fn node_rows(snapshot: &TraySnapshot) -> (Vec<NodeRow>, bool) {
    let current = snapshot
        .current
        .as_deref()
        .and_then(|name| snapshot.nodes.iter().position(|n| n == name));
    let mut indices: Vec<usize> = (0..snapshot.nodes.len().min(MAX_TRAY_NODES)).collect();
    if let Some(index) = current {
        if index >= MAX_TRAY_NODES {
            indices.pop();
            indices.insert(0, index);
        }
    }
    let rows = indices
        .into_iter()
        .map(|index| NodeRow {
            index,
            checked: current == Some(index),
        })
        .collect();
    (rows, snapshot.nodes.len() > MAX_TRAY_NODES)
}

fn tun_available() -> bool {
    cfg!(target_os = "linux") || xboard_core::kernel::launcher::PRIVILEGED_LAUNCH_ENABLED
}

fn build_menu(app: &AppHandle, snapshot: &TraySnapshot) -> tauri::Result<Menu<Wry>> {
    let locale = snapshot.locale;
    let idle = !snapshot.busy;
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(
        app,
        "tray-connect",
        locale.text("连接", "Connect"),
        idle && !snapshot.connected && snapshot.signed_in,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "tray-disconnect",
        locale.text("断开", "Disconnect"),
        snapshot.connected || snapshot.busy,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let outbound = Submenu::with_id(
        app,
        "tray-outbound",
        locale.text("出站模式", "Outbound mode"),
        idle,
    )?;
    for (id, label, mode) in [
        (
            "tray-outbound-rule",
            locale.text("规则（按规则分流）", "Rule-based routing"),
            OutboundMode::Rule,
        ),
        (
            "tray-outbound-global",
            locale.text("全局（全部走代理）", "Global (proxy all traffic)"),
            OutboundMode::Global,
        ),
        (
            "tray-outbound-direct",
            locale.text("直连（全部不走代理）", "Direct (bypass proxy)"),
            OutboundMode::Direct,
        ),
    ] {
        outbound.append(&CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            snapshot.outbound_mode == mode,
            None::<&str>,
        )?)?;
    }
    menu.append(&outbound)?;

    let tunnel = Submenu::with_id(
        app,
        "tray-tunnel",
        locale.text("连接方式", "Connection method"),
        idle,
    )?;
    tunnel.append(&CheckMenuItem::with_id(
        app,
        "tray-mode-tun",
        locale.text("TUN 模式", "TUN mode"),
        tun_available(),
        snapshot.tunnel_mode == TunnelMode::Tun,
        None::<&str>,
    )?)?;
    tunnel.append(&CheckMenuItem::with_id(
        app,
        "tray-mode-sysproxy",
        locale.text("系统代理模式", "System proxy"),
        true,
        snapshot.tunnel_mode == TunnelMode::SystemProxy,
        None::<&str>,
    )?)?;
    menu.append(&tunnel)?;

    // Nodes can only be switched on a running kernel, so the submenu appears
    // once connected.
    if snapshot.connected && snapshot.group.is_some() && !snapshot.nodes.is_empty() {
        let nodes = Submenu::with_id(
            app,
            "tray-nodes",
            locale.text("切换节点", "Switch node"),
            idle,
        )?;
        let (rows, truncated) = node_rows(snapshot);
        for row in rows {
            nodes.append(&CheckMenuItem::with_id(
                app,
                format!("{NODE_ID_PREFIX}{}", row.index),
                &snapshot.nodes[row.index],
                true,
                row.checked,
                None::<&str>,
            )?)?;
        }
        if truncated {
            nodes.append(&PredefinedMenuItem::separator(app)?)?;
            nodes.append(&MenuItem::with_id(
                app,
                "tray-nodes-more",
                match locale {
                    TrayLocale::Chinese => format!("全部 {} 个节点…", snapshot.nodes.len()),
                    TrayLocale::English => format!("All {} nodes…", snapshot.nodes.len()),
                },
                true,
                None::<&str>,
            )?)?;
        }
        menu.append(&nodes)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "tray-logs",
        locale.text("实时日志", "Live logs"),
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "tray-show",
        locale.text("显示主窗口", "Show main window"),
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "tray-quit",
        locale.text("退出 Sufe", "Quit Sufe"),
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

/// Create the tray icon. Called once from `setup`.
pub fn install(app: &AppHandle, quit_requested: Arc<AtomicBool>) -> tauri::Result<()> {
    app.manage(TrayState::default());
    let menu = build_menu(app, &TraySnapshot::default())?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(
            app.default_window_icon()
                .cloned()
                .expect("default window icon should be configured"),
        )
        .tooltip("Sufe — 未连接")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            handle_menu_event(app, event.id().as_ref(), &quit_requested)
        })
        .on_tray_icon_event(|tray, event| {
            // Left-click brings the window forward; right-click is reserved
            // for the platform's native menu (handled by Tauri).
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str, quit_requested: &AtomicBool) {
    match id {
        "tray-connect" => {
            let _ = app.emit("tray://connect", ());
        }
        "tray-disconnect" => {
            let _ = app.emit("tray://disconnect", ());
        }
        "tray-mode-tun" => {
            let _ = app.emit("tray://set-mode", "tun");
        }
        "tray-mode-sysproxy" => {
            let _ = app.emit("tray://set-mode", "system_proxy");
        }
        "tray-outbound-rule" => {
            let _ = app.emit("tray://set-outbound", OutboundMode::Rule);
        }
        "tray-outbound-global" => {
            let _ = app.emit("tray://set-outbound", OutboundMode::Global);
        }
        "tray-outbound-direct" => {
            let _ = app.emit("tray://set-outbound", OutboundMode::Direct);
        }
        "tray-nodes-more" => {
            crate::show_main_window(app);
            let _ = app.emit("tray://open-nodes", ());
        }
        "tray-logs" => {
            crate::show_main_window(app);
            let _ = app.emit("tray://open-logs", ());
        }
        "tray-show" => crate::show_main_window(app),
        "tray-quit" => {
            quit_requested.store(true, Ordering::SeqCst);
            app.exit(0);
        }
        other => {
            let Some(index) = other
                .strip_prefix(NODE_ID_PREFIX)
                .and_then(|raw| raw.parse::<usize>().ok())
            else {
                return;
            };
            let choice = {
                let state = app.state::<TrayState>();
                let snapshot = state.snapshot.lock();
                match (&snapshot.group, snapshot.nodes.get(index)) {
                    (Some(group), Some(name)) => Some(NodeChoice {
                        group: group.clone(),
                        name: name.clone(),
                    }),
                    _ => None,
                }
            };
            if let Some(choice) = choice {
                let _ = app.emit("tray://select-node", choice);
            }
        }
    }
    // A native check item flips itself when clicked, before the action has
    // actually succeeded. Redraw from the last confirmed snapshot; the
    // frontend pushes a fresh one once the action settles.
    redraw(app);
}

fn redraw(app: &AppHandle) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let snapshot = state.snapshot.lock().clone();
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match build_menu(app, &snapshot) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(e) => tracing::warn!("rebuild tray menu: {e}"),
    }
    refresh_tooltip(app);
}

/// Replace the menu contents with a new frontend snapshot.
pub fn apply_snapshot(app: &AppHandle, snapshot: TraySnapshot) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    {
        let mut current = state.snapshot.lock();
        if *current == snapshot {
            return;
        }
        *current = snapshot;
    }
    redraw(app);
}

/// Record the kernel's connection state for the tooltip.
pub fn set_connection_state(app: &AppHandle, connection: &ConnectionState) {
    if let Some(state) = app.try_state::<TrayState>() {
        *state.connection.lock() = Some(connection.clone());
    }
    refresh_tooltip(app);
}

fn outbound_label(mode: OutboundMode, locale: TrayLocale) -> &'static str {
    match mode {
        OutboundMode::Rule => locale.text("规则", "Rule"),
        OutboundMode::Global => locale.text("全局", "Global"),
        OutboundMode::Direct => locale.text("直连", "Direct"),
    }
}

fn tooltip_text(connection: Option<&ConnectionState>, snapshot: &TraySnapshot) -> String {
    let locale = snapshot.locale;
    let status = match connection {
        None | Some(ConnectionState::Disconnected) => {
            locale.text("未连接", "Disconnected").to_string()
        }
        Some(ConnectionState::Connecting { .. }) => {
            locale.text("连接中…", "Connecting…").to_string()
        }
        Some(ConnectionState::Connected { mode, .. }) => {
            let transport = match mode {
                TunnelMode::Tun => "TUN",
                TunnelMode::SystemProxy => locale.text("系统代理", "System proxy"),
            };
            let mut text = format!(
                "{} · {transport} · {}",
                locale.text("已连接", "Connected"),
                outbound_label(snapshot.outbound_mode, locale)
            );
            if snapshot.outbound_mode != OutboundMode::Direct {
                if let Some(node) = snapshot.current.as_deref().filter(|n| !n.is_empty()) {
                    text.push_str(" · ");
                    text.push_str(node);
                }
            }
            text
        }
        Some(ConnectionState::Error { .. }) => {
            locale.text("连接错误", "Connection error").to_string()
        }
    };
    format!("Sufe — {status}")
}

fn refresh_tooltip(app: &AppHandle) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let text = {
        let connection = state.connection.lock();
        let snapshot = state.snapshot.lock();
        tooltip_text(connection.as_ref(), &snapshot)
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(&text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(count: usize, current: Option<usize>) -> TraySnapshot {
        let nodes: Vec<String> = (0..count).map(|i| format!("node-{i}")).collect();
        TraySnapshot {
            connected: true,
            group: Some("节点选择".into()),
            current: current.map(|i| nodes[i].clone()),
            nodes,
            ..Default::default()
        }
    }

    #[test]
    fn short_lists_are_shown_in_full_with_the_current_node_checked() {
        let (rows, truncated) = node_rows(&snapshot(3, Some(1)));
        assert!(!truncated);
        assert_eq!(
            rows.iter()
                .map(|r| (r.index, r.checked))
                .collect::<Vec<_>>(),
            vec![(0, false), (1, true), (2, false)]
        );
    }

    #[test]
    fn long_lists_are_capped_and_keep_the_current_node_visible() {
        let (rows, truncated) = node_rows(&snapshot(60, Some(45)));
        assert!(truncated);
        assert_eq!(rows.len(), MAX_TRAY_NODES);
        assert_eq!(
            rows[0],
            NodeRow {
                index: 45,
                checked: true
            }
        );
        assert_eq!(rows.iter().filter(|r| r.checked).count(), 1);
        let (rows, _) = node_rows(&snapshot(60, Some(2)));
        assert_eq!(rows.len(), MAX_TRAY_NODES);
        assert!(rows[2].checked);
    }

    #[test]
    fn unknown_current_node_checks_nothing() {
        let mut snap = snapshot(3, None);
        snap.current = Some("gone".into());
        let (rows, _) = node_rows(&snap);
        assert!(rows.iter().all(|r| !r.checked));
    }

    #[test]
    fn tooltip_names_transport_outbound_mode_and_node() {
        let mut snap = snapshot(3, Some(0));
        let connected = ConnectionState::Connected {
            since: Default::default(),
            mode: TunnelMode::SystemProxy,
            mixed_port: 7890,
        };
        assert_eq!(
            tooltip_text(Some(&connected), &snap),
            "Sufe — 已连接 · 系统代理 · 规则 · node-0"
        );
        snap.outbound_mode = OutboundMode::Direct;
        assert_eq!(
            tooltip_text(Some(&connected), &snap),
            "Sufe — 已连接 · 系统代理 · 直连"
        );
        assert_eq!(tooltip_text(None, &snap), "Sufe — 未连接");
        snap.locale = TrayLocale::English;
        assert_eq!(
            tooltip_text(Some(&connected), &snap),
            "Sufe — Connected · System proxy · Direct"
        );
        assert_eq!(tooltip_text(None, &snap), "Sufe — Disconnected");
    }

    #[test]
    fn snapshot_accepts_the_frontend_payload_shape() {
        let snap: TraySnapshot = serde_json::from_value(serde_json::json!({
            "signed_in": true,
            "connected": true,
            "busy": false,
            "tunnel_mode": "system_proxy",
            "outbound_mode": "global",
            "group": "节点选择",
            "nodes": ["a", "b"],
            "current": "b"
        }))
        .unwrap();
        assert_eq!(snap.tunnel_mode, TunnelMode::SystemProxy);
        assert_eq!(snap.outbound_mode, OutboundMode::Global);
        assert_eq!(snap.nodes.len(), 2);
    }
}
