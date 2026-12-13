//! Which mihomo executable the desktop client runs.
//!
//! Two kernels can exist on a machine:
//!
//! * the **bundled** sidecar shipped inside the installer, and
//! * an **upgraded** kernel the user installed from Settings, stored in the
//!   per-user slot `<app data>/kernel-bin` (see `xboard_core::updater::mihomo`).
//!
//! The upgraded kernel wins only while it is strictly newer than the bundled
//! one, so installing a newer app release automatically retires an older
//! in-app upgrade. Privileged TUN kernels are separate root-owned copies; this
//! module also reports and refreshes those per platform.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};
use xboard_core::kernel::launcher::LauncherError;
use xboard_core::updater::mihomo::{self, InstalledKernel, KernelStore};

use crate::error::CommandError;
use crate::state::{resolve_mihomo_path, AppState};

/// Whether this platform can refresh its privileged TUN kernel in-app.
/// Windows runs the service's kernel from `Program Files`, which only the
/// installer replaces, so TUN there follows the bundled kernel.
pub const TUN_UPGRADE_SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "linux"));

pub fn store(app: &AppHandle) -> Result<KernelStore, CommandError> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CommandError::new("app_data_dir", e.to_string()))?
        .join("kernel-bin");
    Ok(KernelStore::new(dir))
}

/// Version of the bundled sidecar. Probed once per process: the bundled
/// file only changes when the app itself is replaced.
pub async fn bundled_version(app: &AppHandle) -> Option<String> {
    static BUNDLED: tokio::sync::OnceCell<Option<String>> = tokio::sync::OnceCell::const_new();
    BUNDLED
        .get_or_init(|| async {
            let path = resolve_mihomo_path(app).ok()?;
            mihomo::probe_version(&path).await.ok().flatten()
        })
        .await
        .clone()
}

#[derive(Debug, Clone)]
pub struct ActiveKernel {
    /// Executable used for unprivileged (system proxy) sessions.
    pub path: PathBuf,
    pub version: Option<String>,
    /// Set when `path` is an upgraded kernel from the user slot.
    pub upgraded: Option<InstalledKernel>,
    pub bundled_version: Option<String>,
}

pub async fn active(app: &AppHandle) -> Result<ActiveKernel, CommandError> {
    let bundled_path = resolve_mihomo_path(app)?;
    let bundled_version = bundled_version(app).await;
    if let Some((path, info)) = store(app)?.active().await {
        let newer = bundled_version
            .as_deref()
            .map_or(true, |bundled| mihomo::is_newer(&info.version, bundled));
        if newer {
            return Ok(ActiveKernel {
                path,
                version: Some(info.version.clone()),
                upgraded: Some(info),
                bundled_version,
            });
        }
    }
    Ok(ActiveKernel {
        path: bundled_path,
        version: bundled_version.clone(),
        upgraded: None,
        bundled_version,
    })
}

/// Point the kernel manager (and, on Linux, the TUN launcher) at the active
/// kernel. Called before every connect so an upgrade, rollback or app update
/// takes effect on the next session.
pub async fn apply_to_manager(
    state: &AppState,
    app: &AppHandle,
) -> Result<ActiveKernel, CommandError> {
    let active = active(app).await?;
    if let Some(manager) = state.kernel.get() {
        manager.set_binary_path(active.path.clone());
    }
    #[cfg(target_os = "linux")]
    crate::linux_launcher::select_upgraded_kernel(
        active
            .upgraded
            .as_ref()
            .map(|info| info.binary_sha256.clone()),
    );
    Ok(active)
}

// ─── Privileged (TUN) kernel ────────────────────────────────────────────

/// Root-owned kernel TUN sessions currently run, if TUN has been set up.
pub async fn tun_kernel_path(app: &AppHandle) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        let path = PathBuf::from(crate::helper_install::INSTALLED_KERNEL_PATH);
        tokio::fs::try_exists(&path)
            .await
            .unwrap_or(false)
            .then_some(path)
    }
    #[cfg(target_os = "linux")]
    {
        let bundled = resolve_mihomo_path(app).ok()?;
        tokio::task::spawn_blocking(move || crate::linux_launcher::ready_kernel(&bundled))
            .await
            .ok()
            .flatten()
    }
    #[cfg(target_os = "windows")]
    {
        // The service runs the installed sidecar itself.
        let registered = tokio::task::spawn_blocking(crate::svc_install::is_registered)
            .await
            .unwrap_or(false);
        if registered {
            resolve_mihomo_path(app).ok()
        } else {
            None
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = app;
        None
    }
}

/// Version of the TUN kernel, or `None` when TUN has not been set up (or the
/// kernel cannot report one).
pub async fn tun_kernel_version(app: &AppHandle) -> Option<String> {
    let path = tun_kernel_path(app).await?;
    if resolve_mihomo_path(app).ok().as_deref() == Some(path.as_path()) {
        return bundled_version(app).await;
    }
    mihomo::probe_version(&path).await.ok().flatten()
}

/// After a (re)install the LaunchDaemon needs a moment to bind its socket.
/// Wait for it here: a TUN connect that finds the helper unreachable would
/// reinstall it with the bundled kernel and silently undo an upgrade.
#[cfg(target_os = "macos")]
async fn wait_for_helper() -> Result<(), LauncherError> {
    for _ in 0..50 {
        if crate::commands::helper::ping_helper().await {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    Err(LauncherError::ServiceMissing(
        "辅助服务已更新，但暂时没有响应，请稍后重试连接".into(),
    ))
}

/// What an upgrade must put back if the new kernel turns out not to work.
#[derive(Debug, Default)]
pub struct TunRollback {
    /// macOS: bytes of the kernel the helper ran before the upgrade.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    previous: Option<Vec<u8>>,
}

/// Capture rollback material before [`install_tun_kernel`] replaces anything.
pub async fn prepare_tun_rollback() -> TunRollback {
    #[cfg(target_os = "macos")]
    {
        let previous = tokio::task::spawn_blocking(crate::helper_install::read_installed_kernel)
            .await
            .ok()
            .flatten();
        TunRollback { previous }
    }
    #[cfg(not(target_os = "macos"))]
    {
        TunRollback::default()
    }
}

/// Install a verified kernel as the TUN kernel. Prompts for administrator
/// authorization. `sha256` must be the digest of bytes verified in memory.
pub async fn install_tun_kernel(
    app: &AppHandle,
    binary: &Path,
    sha256: &str,
) -> Result<(), LauncherError> {
    #[cfg(target_os = "macos")]
    {
        crate::helper_install::install_with_kernel(app, binary.to_path_buf(), sha256.to_string())
            .await?;
        wait_for_helper().await
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        crate::linux_launcher::install_upgraded_kernel(binary, sha256).await
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (app, binary, sha256);
        Err(LauncherError::Other("此系统的 TUN 内核随安装包更新".into()))
    }
}

/// Undo [`install_tun_kernel`]. On Linux the pinned kernel was never touched,
/// so deselecting the upgrade (done by `apply_to_manager`) is enough. On
/// macOS the previous kernel is reinstalled, which prompts again.
pub async fn rollback_tun_kernel(
    app: &AppHandle,
    rollback: TunRollback,
    scratch: &Path,
) -> Result<(), LauncherError> {
    #[cfg(target_os = "macos")]
    {
        let Some(previous) = rollback.previous else {
            return restore_bundled_tun_kernel(app).await;
        };
        let hash = mihomo::sha256_hex(&previous);
        tokio::fs::write(scratch, &previous).await?;
        let result =
            crate::helper_install::install_with_kernel(app, scratch.to_path_buf(), hash).await;
        let _ = tokio::fs::remove_file(scratch).await;
        result?;
        wait_for_helper().await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, rollback, scratch);
        Ok(())
    }
}

/// Put the bundled (build-pinned) kernel back as the TUN kernel. A no-op
/// when TUN was never set up or already runs the pinned kernel.
pub async fn restore_bundled_tun_kernel(app: &AppHandle) -> Result<(), LauncherError> {
    #[cfg(target_os = "macos")]
    {
        let installed =
            tokio::fs::try_exists(Path::new(crate::helper_install::INSTALLED_KERNEL_PATH))
                .await
                .unwrap_or(false);
        let pinned = tokio::task::spawn_blocking(crate::helper_install::installed_kernel_is_pinned)
            .await
            .unwrap_or(false);
        if !installed || pinned {
            return Ok(());
        }
        crate::helper_install::build_installer(app)
            .install()
            .await?;
        wait_for_helper().await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(())
    }
}
