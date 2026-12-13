//! Desktop-shell preferences: start at login, start hidden, global
//! shortcuts, the tray menu contents and the window size.

use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;

use crate::error::{CommandError, CommandResult};
use crate::hotkeys::{self, HotkeyBinding};
use crate::state::AppState;
use crate::tray::{self, TraySnapshot};
use crate::window_layout::{self, WindowLayout};

#[derive(Debug, Clone, Serialize)]
pub struct LaunchSettings {
    /// False when the OS registration could not even be read (unsupported
    /// packaging, locked-down system). The UI then explains instead of
    /// offering a switch that cannot work.
    pub supported: bool,
    /// Registered with the OS to start when the user signs in.
    pub autostart: bool,
    /// A login-time start stays in the tray instead of opening the window.
    pub silent_start: bool,
}

fn snapshot(app: &AppHandle, state: &AppState) -> LaunchSettings {
    let registration = app.autolaunch().is_enabled();
    LaunchSettings {
        supported: registration.is_ok(),
        autostart: registration.unwrap_or(false),
        silent_start: state
            .snapshot_persistence()
            .map(|p| p.desktop().silent_start)
            .unwrap_or(false),
    }
}

#[tauri::command]
pub fn launch_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<LaunchSettings> {
    Ok(snapshot(&app, &state))
}

#[tauri::command]
pub fn set_autostart(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> CommandResult<LaunchSettings> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    // Disabling something that was never registered is reported as an error
    // by some platforms; the read-back below is the source of truth.
    if let Err(e) = result {
        tracing::info!(enabled, "autostart registration: {e}");
    }
    let settings = snapshot(&app, &state);
    if settings.autostart != enabled {
        return Err(CommandError::new(
            "autostart_failed",
            if enabled {
                "无法设置开机自启，请检查系统是否允许此应用自启动"
            } else {
                "无法取消开机自启，请在系统的启动项设置中手动关闭"
            },
        ));
    }
    Ok(settings)
}

#[tauri::command]
pub fn set_silent_start(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> CommandResult<LaunchSettings> {
    let persistence = state
        .snapshot_persistence()
        .ok_or_else(|| CommandError::new("persistence", "偏好存储尚未就绪，请稍后重试"))?;
    let mut prefs = persistence.desktop();
    prefs.silent_start = enabled;
    persistence.save_desktop(&prefs)?;
    Ok(snapshot(&app, &state))
}

#[tauri::command]
pub fn hotkeys(app: AppHandle) -> CommandResult<Vec<HotkeyBinding>> {
    Ok(hotkeys::list(&app))
}

/// Bind or clear (`accelerator: null`) one global shortcut and return the
/// full, updated list.
#[tauri::command]
pub fn set_hotkey(
    app: AppHandle,
    action: String,
    accelerator: Option<String>,
) -> CommandResult<Vec<HotkeyBinding>> {
    hotkeys::bind(&app, &action, accelerator.as_deref())?;
    Ok(hotkeys::list(&app))
}

/// The frontend calls this whenever something the tray menu displays has
/// changed (sign-in, connection, modes, node list or selection).
#[tauri::command]
pub fn update_tray(app: AppHandle, snapshot: TraySnapshot) -> CommandResult<()> {
    tray::apply_snapshot(&app, snapshot);
    Ok(())
}

/// The frontend calls this when it moves between the sign-in screens and
/// the workspace, so the window takes the size that suits each. Reporting
/// the layout that is already applied is a no-op.
#[tauri::command]
pub fn set_window_layout(window: WebviewWindow, layout: WindowLayout) -> CommandResult<()> {
    // Only the main window has two faces; a payment window keeps its size.
    if window.label() != "main" {
        return Ok(());
    }
    window_layout::apply(&window, layout)
        .map_err(|e| CommandError::new("window_layout_failed", e.to_string()))
}
