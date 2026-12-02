//! Global keyboard shortcuts that work while the window is hidden.
//!
//! Two actions can be bound: toggle the connection and show/hide the window.
//! Nothing is bound by default, so the app never takes a key combination the
//! user did not choose. Bindings are stored in the preferences file and
//! registered again on every start.

use std::collections::HashMap;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::error::CommandError;
use crate::state::AppState;

pub const TOGGLE_CONNECTION: &str = "toggle_connection";
pub const TOGGLE_WINDOW: &str = "toggle_window";
pub const ACTIONS: &[&str] = &[TOGGLE_CONNECTION, TOGGLE_WINDOW];

/// Shortcuts that are registered with the OS right now, by action id.
#[derive(Default)]
pub struct HotkeyState {
    active: Mutex<HashMap<String, Shortcut>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeyBinding {
    pub action: String,
    /// Canonical accelerator (`control+alt+KeyS`), or `None` when unbound.
    pub accelerator: Option<String>,
    /// False when a saved shortcut could not be registered on this start,
    /// typically because another application owns it.
    pub active: bool,
}

/// Parse a shortcut and reject combinations that would swallow ordinary
/// typing: a bare key, or a key with only Shift.
pub fn parse(accelerator: &str) -> Result<Shortcut, CommandError> {
    let shortcut: Shortcut = accelerator
        .trim()
        .parse()
        .map_err(|_| CommandError::new("hotkey_invalid", "无法识别这个快捷键，请重新录入"))?;
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    if !shortcut.mods.intersects(strong) {
        return Err(CommandError::new(
            "hotkey_invalid",
            "快捷键需要包含 Ctrl、Alt 或 Cmd/Win 键",
        ));
    }
    Ok(shortcut)
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let action = app.try_state::<HotkeyState>().and_then(|state| {
                state
                    .active
                    .lock()
                    .iter()
                    .find(|(_, bound)| bound.id() == shortcut.id())
                    .map(|(action, _)| action.clone())
            });
            match action.as_deref() {
                // Same path as the tray: the frontend store owns the
                // connect/disconnect decision.
                Some(TOGGLE_CONNECTION) => {
                    let _ = app.emit("tray://toggle-connection", ());
                }
                Some(TOGGLE_WINDOW) => crate::toggle_main_window(app),
                _ => {}
            }
        })
        .build()
}

/// Register every saved shortcut. A shortcut another application already
/// owns is skipped (and reported as inactive) rather than failing startup.
pub fn restore(app: &AppHandle) {
    let Some(persistence) = app
        .try_state::<AppState>()
        .and_then(|state| state.snapshot_persistence())
    else {
        return;
    };
    let Some(state) = app.try_state::<HotkeyState>() else {
        return;
    };
    for (action, accelerator) in persistence.desktop().hotkeys {
        if !ACTIONS.contains(&action.as_str()) {
            continue;
        }
        let Ok(shortcut) = parse(&accelerator) else {
            continue;
        };
        match app.global_shortcut().register(shortcut) {
            Ok(()) => {
                state.active.lock().insert(action, shortcut);
            }
            Err(e) => tracing::warn!(%action, %accelerator, "global shortcut unavailable: {e}"),
        }
    }
}

pub fn list(app: &AppHandle) -> Vec<HotkeyBinding> {
    let saved = app
        .try_state::<AppState>()
        .and_then(|state| state.snapshot_persistence())
        .map(|p| p.desktop().hotkeys)
        .unwrap_or_default();
    let active = app.try_state::<HotkeyState>();
    ACTIONS
        .iter()
        .map(|action| HotkeyBinding {
            action: (*action).to_string(),
            accelerator: saved.get(*action).cloned(),
            active: active
                .as_ref()
                .is_some_and(|state| state.active.lock().contains_key(*action)),
        })
        .collect()
}

/// Bind `action` to `accelerator`, or clear it with `None`. The previous
/// binding stays in place if the new one cannot be registered.
pub fn bind(app: &AppHandle, action: &str, accelerator: Option<&str>) -> Result<(), CommandError> {
    if !ACTIONS.contains(&action) {
        return Err(CommandError::new("hotkey_invalid", "未知的快捷键操作"));
    }
    let persistence = app
        .state::<AppState>()
        .snapshot_persistence()
        .ok_or_else(|| CommandError::new("persistence", "偏好存储尚未就绪，请稍后重试"))?;
    let state = app.state::<HotkeyState>();
    let shortcuts = app.global_shortcut();
    let mut prefs = persistence.desktop();
    let previous = state.active.lock().get(action).copied();

    match accelerator.map(str::trim).filter(|raw| !raw.is_empty()) {
        None => {
            if let Some(old) = previous {
                let _ = shortcuts.unregister(old);
            }
            state.active.lock().remove(action);
            prefs.hotkeys.remove(action);
        }
        Some(raw) => {
            let shortcut = parse(raw)?;
            let taken_by_other_action = state
                .active
                .lock()
                .iter()
                .any(|(other, bound)| other != action && bound.id() == shortcut.id());
            if taken_by_other_action {
                return Err(CommandError::new(
                    "hotkey_conflict",
                    "这个快捷键已用于另一个操作",
                ));
            }
            if previous.map(|old| old.id()) != Some(shortcut.id()) {
                shortcuts.register(shortcut).map_err(|e| {
                    tracing::info!("register global shortcut: {e}");
                    CommandError::new(
                        "hotkey_unavailable",
                        "这个快捷键已被系统或其他应用占用，请换一个",
                    )
                })?;
                if let Some(old) = previous {
                    let _ = shortcuts.unregister(old);
                }
                state.active.lock().insert(action.to_string(), shortcut);
            }
            prefs
                .hotkeys
                .insert(action.to_string(), shortcut.into_string());
        }
    }
    persistence.save_desktop(&prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_combinations_with_a_strong_modifier() {
        for raw in [
            "Ctrl+Alt+KeyS",
            "control+shift+F9",
            "Alt+Digit1",
            "Super+KeyK",
        ] {
            assert!(parse(raw).is_ok(), "{raw} should be accepted");
        }
    }

    #[test]
    fn rejects_bare_keys_shift_only_and_garbage() {
        for raw in [
            "KeyS",
            "Shift+KeyS",
            "F5",
            "",
            "Ctrl+",
            "Ctrl+NotAKey",
            "Ctrl+KeyA+KeyB",
        ] {
            let err = parse(raw).expect_err(raw);
            assert_eq!(err.kind, "hotkey_invalid");
        }
    }

    #[test]
    fn canonical_form_survives_a_save_and_reload() {
        let first = parse("Ctrl+Alt+KeyS").unwrap();
        let stored = first.into_string();
        let reloaded = parse(&stored).unwrap();
        assert_eq!(first.id(), reloaded.id());
    }
}
