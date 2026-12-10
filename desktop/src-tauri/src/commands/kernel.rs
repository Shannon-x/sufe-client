//! Kernel diagnostics: pre-flight presence checks and `mihomo.log` tail.
//!
//! These commands are read-only and side-effect-free — they never spawn
//! mihomo or mutate `KernelManager`. The Home page calls `kernel_health`
//! once on mount so it can show a "missing component" banner before the
//! user discovers the problem on Connect; `tail_kernel_log` powers the
//! "View logs" panel that surfaces in the connection-error state.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_shell::ShellExt;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// Default tail size for `tail_kernel_log`. 64 KiB keeps the IPC payload
/// small while still being enough to see a few minutes of mihomo output.
const DEFAULT_LOG_TAIL_BYTES: u64 = 64 * 1024;

#[derive(Serialize, Clone)]
pub struct KernelHealth {
    /// Whether the current release can safely start a privileged desktop TUN.
    pub tun_supported: bool,
    /// True when the bundled `mihomo` sidecar exists on disk. False here
    /// is a critical install error (corrupted bundle / antivirus removed).
    pub mihomo_present: bool,
    pub mihomo_path: String,
    /// Whether the platform-specific privileged path is ready for TUN.
    ///   * macOS: `Some(true)` once the LaunchDaemon helper is installed.
    ///   * Linux: `Some(true)` once the deb/rpm postinst has granted
    ///     `cap_net_admin` to mihomo via setcap. `Some(false)` on AppImage
    ///     installs (no postinst hook) — the UI uses this to nudge the
    ///     user toward deb/rpm.
    ///   * Windows: `Some(true)` once `xboard-svc` is registered with the
    ///     SCM. `Some(false)` means first-connect will trigger the UAC
    ///     install flow.
    pub helper_present: Option<bool>,
    pub helper_path: Option<String>,
    /// Where mihomo will write `config.yaml` + `mihomo.log`. Useful for
    /// the "View logs" / "Open data dir" affordances.
    pub work_dir: String,
}

#[tauri::command]
pub async fn kernel_health(
    _state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<KernelHealth> {
    let mihomo_path = resolve_mihomo_path(&app)?;
    let mihomo_present = tokio::fs::try_exists(&mihomo_path).await.unwrap_or(false);

    let work_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CommandError::new("app_data_dir", e.to_string()))?
        .join("kernel");

    #[cfg(target_os = "macos")]
    let (helper_present, helper_path) = {
        let path = PathBuf::from(crate::helper_install::INSTALLED_HELPER_PATH);
        let present = tokio::fs::try_exists(&path).await.unwrap_or(false);
        (Some(present), Some(path.display().to_string()))
    };
    // Linux: use the same ownership/hash/capability checks as the launcher.
    // AppImage can acquire a protected copy through first-connect polkit auth.
    #[cfg(target_os = "linux")]
    let (helper_present, helper_path) = {
        let bundled = mihomo_path.clone();
        let ready =
            tokio::task::spawn_blocking(move || crate::linux_launcher::ready_kernel(&bundled))
                .await
                .unwrap_or(None);
        (
            Some(ready.is_some()),
            Some(
                ready
                    .unwrap_or_else(|| PathBuf::from(crate::linux_launcher::MANAGED_KERNEL))
                    .display()
                    .to_string(),
            ),
        )
    };
    // Windows: SCM lookup. `is_registered` is sync, so push it off the
    // tauri thread; failure to query is treated as "not present" so the UI
    // surfaces the install nudge — the worst case is one redundant UAC
    // prompt, which is harmless because `xboard-svc.exe install` is
    // idempotent.
    #[cfg(target_os = "windows")]
    let (helper_present, helper_path) = {
        let present = tokio::task::spawn_blocking(crate::svc_install::is_registered)
            .await
            .unwrap_or(false);
        (
            Some(present),
            Some(r"\\.\pipe\xboard-client-svc".to_string()),
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let (helper_present, helper_path) = (None::<bool>, None::<String>);

    Ok(KernelHealth {
        tun_supported: cfg!(target_os = "linux")
            || xboard_core::kernel::launcher::PRIVILEGED_LAUNCH_ENABLED,
        mihomo_present,
        mihomo_path: mihomo_path.display().to_string(),
        helper_present,
        helper_path,
        work_dir: work_dir.display().to_string(),
    })
}

#[tauri::command]
pub async fn tail_kernel_log(app: AppHandle, max_bytes: Option<u64>) -> CommandResult<String> {
    let log_path = app
        .path()
        .app_data_dir()
        .map_err(|e| CommandError::new("app_data_dir", e.to_string()))?
        .join("kernel")
        .join("mihomo.log");

    if !tokio::fs::try_exists(&log_path).await.unwrap_or(false) {
        return Ok(String::new());
    }

    let max = max_bytes.unwrap_or(DEFAULT_LOG_TAIL_BYTES).max(1);
    let metadata = tokio::fs::metadata(&log_path)
        .await
        .map_err(|e| CommandError::new("io", format!("stat mihomo.log: {e}")))?;
    let len = metadata.len();
    let start = len.saturating_sub(max);

    let mut file = tokio::fs::File::open(&log_path)
        .await
        .map_err(|e| CommandError::new("io", format!("open mihomo.log: {e}")))?;
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(|e| CommandError::new("io", format!("seek mihomo.log: {e}")))?;
    let mut buf = Vec::with_capacity((len - start).min(max) as usize);
    file.read_to_end(&mut buf)
        .await
        .map_err(|e| CommandError::new("io", format!("read mihomo.log: {e}")))?;

    let text = String::from_utf8_lossy(&buf).into_owned();
    // We sliced mid-file — the first line is almost certainly truncated;
    // drop it so the UI shows clean lines.
    if start > 0 {
        if let Some(idx) = text.find('\n') {
            return Ok(text[idx + 1..].to_string());
        }
    }
    Ok(text)
}

/// What `kernel_version` returns to the UI.
#[derive(Serialize, Clone)]
pub struct KernelVersion {
    /// Version of the kernel used for system-proxy sessions, e.g.
    /// `"v1.19.30"`; `null` if `mihomo -v` could not be parsed.
    pub version: Option<String>,
    /// Kept for older UI code: the version again, or an empty string.
    pub raw: String,
    /// Executable that `version` describes.
    pub mihomo_path: String,
    /// `"bundled"` (shipped with the app) or `"upgraded"` (installed from
    /// Settings into the per-user kernel slot).
    pub source: &'static str,
    /// Version shipped inside this app release.
    pub bundled_version: Option<String>,
    /// Version of the privileged TUN kernel; `null` until TUN is set up.
    pub tun_version: Option<String>,
    /// Whether this platform can refresh its TUN kernel in-app. When false
    /// (Windows) the TUN kernel follows the installer.
    pub tun_upgrade_supported: bool,
}

/// Report which kernel is in use. Reflects in-app upgrades: the active
/// kernel is the upgraded one while it is newer than the bundled sidecar.
#[tauri::command]
pub async fn kernel_version(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<KernelVersion> {
    let active = crate::kernel_slot::apply_to_manager(&state, &app).await?;
    if !tokio::fs::try_exists(&active.path).await.unwrap_or(false) {
        return Err(CommandError::new(
            "mihomo_missing",
            format!("kernel binary missing: {}", active.path.display()),
        ));
    }
    let tun_version = crate::kernel_slot::tun_kernel_version(&app).await;
    Ok(KernelVersion {
        raw: active.version.clone().unwrap_or_default(),
        version: active.version,
        mihomo_path: active.path.display().to_string(),
        source: if active.upgraded.is_some() {
            "upgraded"
        } else {
            "bundled"
        },
        bundled_version: active.bundled_version,
        tun_version,
        tun_upgrade_supported: crate::kernel_slot::TUN_UPGRADE_SUPPORTED,
    })
}

/// Mirror of `state::resolve_mihomo_path`. Duplicated rather than exported
/// so `state.rs` keeps its launcher plumbing private.
fn resolve_mihomo_path(app: &AppHandle) -> Result<PathBuf, CommandError> {
    let cmd = app
        .shell()
        .sidecar("mihomo")
        .map_err(|e| CommandError::new("sidecar", format!("locate mihomo sidecar: {e}")))?;
    let std_cmd: std::process::Command = cmd.into();
    Ok(PathBuf::from(std_cmd.get_program()))
}
