//! In-app mihomo kernel upgrade: check, upgrade, restore.
//!
//! The heavy lifting (release lookup, digest verification, unpacking, the
//! per-user kernel slot) lives in `xboard_core::updater::mihomo`. This file
//! orchestrates it around a live connection:
//!
//! 1. look up the latest official release (through the local proxy while
//!    connected, so networks that cannot reach GitHub directly still work);
//! 2. download, verify against the release's SHA-256, unpack, and run the
//!    new kernel's `-v` self-test — all before anything is replaced;
//! 3. disconnect, refresh the privileged TUN kernel where the platform
//!    supports it, swap the user kernel, reconnect;
//! 4. if the reconnect fails, put the previous kernel(s) back and reconnect
//!    with those.

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use xboard_core::kernel::launcher::LauncherError;
use xboard_core::kernel::{ConnectionState, KernelManager};
use xboard_core::updater::mihomo::{self, InstalledKernel, KernelRelease};

use crate::error::{CommandError, CommandResult};
use crate::kernel_slot::{self, ActiveKernel, TUN_UPGRADE_SUPPORTED};
use crate::state::AppState;

const PROGRESS_EVENT: &str = "kernel-update://progress";

/// Only one check / upgrade / restore at a time.
static OPERATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn busy() -> CommandError {
    CommandError::new("kernel_update_busy", "内核升级正在进行，请稍候")
}

#[derive(Serialize, Clone)]
struct Progress {
    /// `checking` | `downloading` | `verifying` | `testing` | `authorizing`
    /// | `switching` | `reconnecting` | `rolling_back`
    stage: &'static str,
    downloaded: u64,
    total: u64,
}

fn emit(app: &AppHandle, stage: &'static str) {
    let _ = app.emit(
        PROGRESS_EVENT,
        Progress {
            stage,
            downloaded: 0,
            total: 0,
        },
    );
}

#[derive(Serialize, Clone)]
pub struct KernelUpdateInfo {
    /// Kernel used for system-proxy sessions.
    pub current: Option<String>,
    pub latest: String,
    /// The user kernel or the TUN kernel (or both) is behind `latest`.
    pub update_available: bool,
    /// Version of the privileged TUN kernel, when TUN has been set up.
    pub tun_current: Option<String>,
    /// The TUN kernel is behind `latest` and this platform can refresh it.
    pub tun_needs_update: bool,
    pub published_at: Option<String>,
    pub notes_url: Option<String>,
    pub size: u64,
}

#[derive(Serialize, Clone)]
pub struct KernelUpdateOutcome {
    pub version: String,
    /// The connection was restarted on the new kernel.
    pub reconnected: bool,
    /// `Some(true)` when the TUN kernel was refreshed too; `None` when it
    /// did not need it or the platform updates it with the installer.
    pub tun_updated: Option<bool>,
}

struct Plan {
    release: KernelRelease,
    active: ActiveKernel,
    tun_current: Option<String>,
    user_needs: bool,
    tun_needs: bool,
}

fn behind(current: Option<&str>, latest: &str) -> bool {
    current.map_or(true, |current| mihomo::is_newer(latest, current))
}

/// HTTP clients for GitHub. While connected, the primary client goes through
/// the kernel's local mixed port so networks that cannot reach GitHub
/// directly still work; `direct` is then the fallback for the version lookup
/// (exit nodes are shared, so GitHub's per-IP API quota can be used up there).
struct GithubClients {
    primary: reqwest::Client,
    direct: Option<reqwest::Client>,
}

fn github_clients(state: &AppState) -> CommandResult<GithubClients> {
    let proxy = state
        .kernel
        .get()
        .and_then(|manager| match manager.state() {
            ConnectionState::Connected { mixed_port, .. } => {
                Some(format!("http://127.0.0.1:{mixed_port}"))
            }
            _ => None,
        });
    Ok(GithubClients {
        primary: mihomo::http_client(proxy.as_deref())?,
        direct: match proxy {
            Some(_) => Some(mihomo::http_client(None)?),
            None => None,
        },
    })
}

async fn plan(state: &AppState, app: &AppHandle, clients: &GithubClients) -> CommandResult<Plan> {
    let release = match mihomo::fetch_latest(&clients.primary).await {
        Ok(release) => release,
        Err(error) => match &clients.direct {
            // Report the first failure if the direct attempt fails too.
            Some(direct) => mihomo::fetch_latest(direct).await.map_err(|_| error)?,
            None => return Err(error.into()),
        },
    };
    let active = kernel_slot::apply_to_manager(state, app).await?;
    let tun_installed = kernel_slot::tun_kernel_path(app).await.is_some();
    let tun_current = kernel_slot::tun_kernel_version(app).await;
    let user_needs = behind(active.version.as_deref(), &release.version);
    let tun_needs =
        TUN_UPGRADE_SUPPORTED && tun_installed && behind(tun_current.as_deref(), &release.version);
    Ok(Plan {
        release,
        active,
        tun_current,
        user_needs,
        tun_needs,
    })
}

#[tauri::command]
pub async fn kernel_update_check(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<KernelUpdateInfo> {
    let _operation = OPERATION.try_lock().map_err(|_| busy())?;
    let clients = github_clients(&state)?;
    let plan = plan(&state, &app, &clients).await?;
    Ok(KernelUpdateInfo {
        current: plan.active.version,
        latest: plan.release.version,
        update_available: plan.user_needs || plan.tun_needs,
        tun_current: plan.tun_current,
        tun_needs_update: plan.tun_needs,
        published_at: plan.release.published_at,
        notes_url: plan.release.notes_url,
        size: plan.release.asset.size,
    })
}

fn launcher_error(error: LauncherError) -> CommandError {
    match error {
        LauncherError::NeedsConsent(_) => {
            CommandError::new("kernel_update_cancelled", "已取消管理员授权，内核没有变化")
        }
        other => CommandError::new(
            "kernel_update_privileged",
            format!("更新 TUN 内核失败：{other}"),
        ),
    }
}

/// Mirror of the `reconnect` command, minus the lock (the caller holds it).
async fn reconnect(state: &State<'_, AppState>, manager: &KernelManager) -> CommandResult<()> {
    // A stale feature snapshot is fine here; a failed refresh must not be
    // mistaken for a kernel that cannot connect.
    let _ = super::guest::refresh_client_config(state).await;
    manager.set_custom_rules_enabled(super::guest::client_config_snapshot().features.custom_rules);
    manager.reconnect().await?;
    Ok(())
}

#[tauri::command]
pub async fn kernel_update_apply(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<KernelUpdateOutcome> {
    let _operation = OPERATION.try_lock().map_err(|_| busy())?;

    emit(&app, "checking");
    let clients = github_clients(&state)?;
    let Plan {
        release,
        user_needs,
        tun_needs,
        ..
    } = plan(&state, &app, &clients).await?;
    let client = clients.primary;
    if !user_needs && !tun_needs {
        return Err(CommandError::new(
            "kernel_up_to_date",
            format!("内核已是最新版本 {}", release.version),
        ));
    }

    // Everything up to the swap happens beside the running kernel.
    let progress_app = app.clone();
    let mut last_step = u64::MAX;
    let archive = mihomo::download_verified(&client, &release.asset, move |downloaded, total| {
        // Throttle to ~1 % steps so the webview is not flooded.
        let step = (downloaded * 100).checked_div(total).unwrap_or(0);
        if step != last_step {
            last_step = step;
            let _ = progress_app.emit(
                PROGRESS_EVENT,
                Progress {
                    stage: "downloading",
                    downloaded,
                    total,
                },
            );
        }
    })
    .await?;

    emit(&app, "verifying");
    let asset_name = release.asset.name.clone();
    let binary = tokio::task::spawn_blocking(move || mihomo::extract_binary(&asset_name, &archive))
        .await
        .map_err(|e| CommandError::new("kernel_update", e.to_string()))??;
    let binary_sha256 = mihomo::sha256_hex(&binary);

    emit(&app, "testing");
    let store = kernel_slot::store(&app)?;
    let staged = store.stage(&binary).await?;
    drop(binary);
    match mihomo::probe_version(&staged).await {
        Ok(Some(version)) if version == release.version => {}
        Ok(found) => {
            store.discard_staged().await;
            return Err(CommandError::new(
                "kernel_update_selftest",
                format!(
                    "新内核自检版本不符（期望 {}，实际 {}），已放弃升级",
                    release.version,
                    found.as_deref().unwrap_or("未知")
                ),
            ));
        }
        Err(error) => {
            store.discard_staged().await;
            return Err(CommandError::new(
                "kernel_update_selftest",
                format!("新内核无法在本机运行，已放弃升级：{error}"),
            ));
        }
    }

    // From here on the connection is ours.
    let Ok(_connection) = state.connection_lock.try_lock() else {
        store.discard_staged().await;
        return Err(CommandError::new(
            "connection_busy",
            "连接状态正在更新，请稍后重试",
        ));
    };
    let manager = state.kernel.get().cloned();
    let was_connected = match manager.as_ref().map(|manager| manager.state()) {
        Some(ConnectionState::Connected { .. }) => true,
        Some(ConnectionState::Connecting { .. }) => {
            store.discard_staged().await;
            return Err(CommandError::new(
                "connection_busy",
                "正在连接中，请连接完成后再升级内核",
            ));
        }
        _ => false,
    };

    emit(&app, "switching");
    if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
        if let Err(error) = manager.disconnect().await {
            store.discard_staged().await;
            return Err(error.into());
        }
    }

    let mut tun_rollback = None;
    if tun_needs {
        emit(&app, "authorizing");
        let rollback = kernel_slot::prepare_tun_rollback().await;
        if let Err(error) = kernel_slot::install_tun_kernel(&app, &staged, &binary_sha256).await {
            store.discard_staged().await;
            if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
                emit(&app, "reconnecting");
                let _ = reconnect(&state, manager).await;
            }
            return Err(launcher_error(error));
        }
        tun_rollback = Some(rollback);
        emit(&app, "switching");
    }

    if user_needs {
        let info = InstalledKernel {
            version: release.version.clone(),
            asset: release.asset.name.clone(),
            archive_sha256: release.asset.sha256.clone(),
            binary_sha256: binary_sha256.clone(),
            installed_at: mihomo::now(),
        };
        if let Err(error) = store.activate(info).await {
            store.discard_staged().await;
            let scratch = store.dir().join("mihomo.rollback");
            if let Some(rollback) = tun_rollback.take() {
                let _ = kernel_slot::rollback_tun_kernel(&app, rollback, &scratch).await;
            }
            if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
                let _ = reconnect(&state, manager).await;
            }
            return Err(CommandError::new(
                "kernel_update",
                format!("替换内核文件失败：{error}"),
            ));
        }
    } else {
        store.discard_staged().await;
    }
    kernel_slot::apply_to_manager(&state, &app).await?;

    let mut reconnected = false;
    if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
        emit(&app, "reconnecting");
        if let Err(error) = reconnect(&state, manager).await {
            // The new kernel could not carry the connection: undo everything.
            emit(&app, "rolling_back");
            let _ = manager.disconnect().await;
            if user_needs {
                let _ = store.rollback().await;
            }
            let mut tun_restored = true;
            if let Some(rollback) = tun_rollback.take() {
                let scratch = store.dir().join("mihomo.rollback");
                tun_restored = kernel_slot::rollback_tun_kernel(&app, rollback, &scratch)
                    .await
                    .is_ok();
            }
            let _ = kernel_slot::apply_to_manager(&state, &app).await;
            let restored = reconnect(&state, manager).await.is_ok();
            let mut message = format!(
                "新内核 {} 无法建立连接，已换回原来的内核。原因：{}",
                release.version, error.message
            );
            if !tun_restored {
                message.push_str("。TUN 内核未能自动换回，请在设置中点击“恢复随包内核”");
            }
            if !restored {
                message.push_str("。换回后重新连接仍然失败，请手动点击连接");
            }
            return Err(CommandError::new("kernel_update_rolled_back", message));
        }
        reconnected = true;
    }

    Ok(KernelUpdateOutcome {
        version: release.version,
        reconnected,
        tun_updated: tun_needs.then_some(true),
    })
}

/// Drop every in-app upgrade and return to the kernel shipped with the app.
#[tauri::command]
pub async fn kernel_update_restore(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<()> {
    let _operation = OPERATION.try_lock().map_err(|_| busy())?;
    let _connection = state
        .connection_lock
        .try_lock()
        .map_err(|_| CommandError::new("connection_busy", "连接状态正在更新，请稍后重试"))?;
    let manager = state.kernel.get().cloned();
    let was_connected = match manager.as_ref().map(|manager| manager.state()) {
        Some(ConnectionState::Connected { .. }) => true,
        Some(ConnectionState::Connecting { .. }) => {
            return Err(CommandError::new(
                "connection_busy",
                "正在连接中，请连接完成后再操作",
            ));
        }
        _ => false,
    };

    emit(&app, "switching");
    if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
        manager.disconnect().await?;
    }
    // Privileged first: if the user declines the prompt nothing has changed.
    emit(&app, "authorizing");
    if let Err(error) = kernel_slot::restore_bundled_tun_kernel(&app).await {
        if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
            let _ = reconnect(&state, manager).await;
        }
        return Err(launcher_error(error));
    }
    emit(&app, "switching");
    kernel_slot::store(&app)?.reset().await?;
    kernel_slot::apply_to_manager(&state, &app).await?;
    if let (true, Some(manager)) = (was_connected, manager.as_ref()) {
        emit(&app, "reconnecting");
        reconnect(&state, manager).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_current_version_counts_as_behind() {
        assert!(behind(None, "v1.19.31"));
        assert!(behind(Some("v1.19.30"), "v1.19.31"));
        assert!(!behind(Some("v1.19.31"), "v1.19.31"));
        assert!(!behind(Some("v1.20.0"), "v1.19.31"));
    }

    #[test]
    fn declined_authorization_is_reported_as_cancelled() {
        assert_eq!(
            launcher_error(LauncherError::NeedsConsent("x".into())).kind,
            "kernel_update_cancelled"
        );
        assert_eq!(
            launcher_error(LauncherError::Other("x".into())).kind,
            "kernel_update_privileged"
        );
    }
}
