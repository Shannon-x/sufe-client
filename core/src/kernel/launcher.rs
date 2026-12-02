//! Privilege adapter and process owner for the kernel subprocess.
//!
//! TUN-first connectivity needs the kernel to bind a privileged tunnel
//! device (wintun on Windows, utun on macOS, /dev/net/tun on Linux).
//! Each platform reaches that privilege differently:
//!
//! - Windows: an out-of-process service (`xboard-svc`) running as
//!   LocalSystem; clients send commands over a named pipe.
//! - macOS: a LaunchDaemon (`xboard-helper`) installed via SMAppService;
//!   clients send commands over a Unix socket.
//! - Linux: deb/rpm install scripts grant `cap_net_admin` to the mihomo
//!   binary via `setcap`, so the launching process needs no extra rights.
//!
//! `KernelLauncher` is the trait the [`super::manager::KernelManager`] uses
//! to (1) **probe** whether the privileged path is currently usable and
//! (2) actually **spawn / stop** the kernel subprocess. The split lets the
//! manager fall back to `TunnelMode::SystemProxy` from `ensure_privileged()`
//! before paying the cost of writing a config and forking.
//!
//! After this refactor the launcher fully owns the mihomo `Child`:
//! [`super::mihomo::MihomoDriver`] is now an *attach-only* control client
//! that talks to mihomo's External Controller HTTP API but no longer
//! supervises a process. The Win / Mac stubs return `Unsupported` for
//! `spawn` until the `svc/` workspace crate ships; the manager's mode
//! probe path keeps users on SystemProxy until then.

use std::fmt::Debug;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use parking_lot::Mutex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

/// V2 services accept constrained inline snapshots and expose a restricted
/// gateway. Privileged executables, data and configuration are service-owned.
pub const PRIVILEGED_LAUNCH_ENABLED: bool = true;

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn enforce_privileged_launch_policy() -> Result<(), LauncherError> {
    if !PRIVILEGED_LAUNCH_ENABLED {
        return Err(LauncherError::NotPermitted(
            "此版本未开放特权 TUN 服务，请使用系统代理模式".into(),
        ));
    }
    Ok(())
}
/// Read through one file handle with a strict bound before crossing privilege.
#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn read_privileged_snapshot(path: &std::path::Path) -> Result<String, LauncherError> {
    use tokio::io::AsyncReadExt;
    let file = tokio::fs::File::open(path).await?;
    let limit = crate::profile::privileged::MAX_CONFIG_BYTES;
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() > limit {
        return Err(LauncherError::Other("TUN 配置超过 2 MiB 限制".into()));
    }
    String::from_utf8(bytes).map_err(|_| LauncherError::Other("TUN 配置不是有效 UTF-8".into()))
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn wait_for_ipc_service<F, Fut>(mut ping: F) -> Result<(), LauncherError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<super::ipc::Response, LauncherError>>,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        match ping().await {
            Ok(super::ipc::Response::Pong { helper_version })
                if super::ipc::compatible_service_version(&helper_version) =>
            {
                return Ok(())
            }
            Err(LauncherError::ServiceMissing(_)) if tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Ok(_) => {
                return Err(LauncherError::Ipc(
                    "辅助服务版本不兼容，请重新安装客户端".into(),
                ))
            }
            Err(error) => return Err(error),
        }
    }
}

use tokio::sync::broadcast;

/// Capacity for the launcher's failure broadcast channel. A handful of
/// subscribers is the realistic maximum (UI re-emitter + supervisor task);
/// 8 keeps memory tiny while leaving room for slow consumers.
const FAILURE_CHANNEL_CAPACITY: usize = 8;

/// One-shot signal from the launcher when something unexpected happens to
/// the kernel subprocess. Today the only producer is [`DirectLauncher`]
/// (which actually owns the [`Child`]); privileged launchers (svc/helper)
/// rely on the manager's heartbeat path to detect a dead kernel.
///
/// The wire-format is stable so the Tauri shell can forward it straight to
/// the JS side under `connection://kernel-failure`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KernelFailure {
    /// `Child::wait` returned: mihomo died on its own. Carries the OS exit
    /// status (None if the process was killed by an unhandled signal) plus
    /// the last few KiB of the kernel log file when available — useful for
    /// the UI's "View logs" affordance.
    Exited {
        exit_code: Option<i32>,
        log_tail: Option<String>,
    },
    /// The manager's `/version` heartbeat / traffic poller failed enough
    /// times in a row that we consider the kernel hung even if the process
    /// is still alive. Emitted *only* by the supervisor in
    /// [`super::manager::KernelManager`] — launchers don't drive it.
    Unresponsive { reason: String },
}

/// Outcome of [`KernelLauncher::ensure_privileged`] / [`KernelLauncher::spawn`].
/// The manager turns `NeedsConsent` / `ServiceMissing` / `NotPermitted` /
/// `Unsupported` into a transparent fallback to `TunnelMode::SystemProxy`;
/// everything else surfaces as an error to the UI.
#[derive(Debug)]
pub enum LauncherError {
    /// The platform asks the user to approve a system-level prompt that we
    /// cannot pre-empt (UAC, SMAppService dialog). The manager downgrades
    /// to SystemProxy until the user approves out-of-band.
    NeedsConsent(String),
    /// The backing privileged process (Windows service / macOS helper) is
    /// not installed. Same fallback as `NeedsConsent`.
    ServiceMissing(String),
    /// The OS reports we lack the required capability or right. On Linux
    /// this is the `setcap` path missing on the mihomo binary.
    NotPermitted(String),
    /// This launcher is not implemented on the current platform / build.
    Unsupported,
    /// IPC framing error talking to the privileged side (Win/Mac only).
    Ipc(String),
    /// mihomo started but didn't respond on the External Controller within
    /// the wait window. The manager treats this as a hard error rather than
    /// silently retrying — usually means a config bug.
    StartTimeout,
    Io(std::io::Error),
    Other(String),
}

impl std::fmt::Display for LauncherError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LauncherError::NeedsConsent(s) => write!(f, "user consent required: {s}"),
            LauncherError::ServiceMissing(s) => write!(f, "privileged service not installed: {s}"),
            LauncherError::NotPermitted(s) => write!(f, "operation not permitted: {s}"),
            LauncherError::Unsupported => write!(f, "launcher not supported on this platform"),
            LauncherError::Ipc(s) => write!(f, "ipc: {s}"),
            LauncherError::StartTimeout => write!(f, "kernel did not respond within timeout"),
            LauncherError::Io(e) => write!(f, "io: {e}"),
            LauncherError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for LauncherError {}

impl From<std::io::Error> for LauncherError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// All inputs the privileged side needs to fork mihomo. Built by the
/// manager from its own `binary_path` / `work_dir` plus the patched YAML.
/// Kept platform-agnostic — Win svc / macOS helper deserialise this
/// straight off the wire.
#[derive(Debug, Clone)]
pub struct KernelSpawnSpec {
    /// Final transport selected by the connection manager for this launch.
    pub mode: super::manager::TunnelMode,
    /// Absolute path to the mihomo binary (sidecar in production, dev
    /// target dir in `tauri dev`).
    pub exec_path: PathBuf,
    /// Working directory passed to mihomo via `-d`. Will be created if
    /// missing. Stores `cache.db` and other runtime artefacts.
    pub work_dir: PathBuf,
    /// Path to the patched YAML config, passed to mihomo via `-f`.
    pub cfg_path: PathBuf,
    /// stdout/stderr destination. mihomo's structured logs go through the
    /// External Controller `/logs` endpoint; this captures any panics or
    /// startup-phase output that pre-dates the controller binding.
    pub log_path: PathBuf,
    /// Address of the External Controller, e.g. `127.0.0.1:9090`. The
    /// launcher uses it post-fork to wait for `/version` before declaring
    /// the kernel healthy.
    pub controller_addr: String,
    /// Bearer secret matching `secret:` in the YAML. Required to hit
    /// `/version` once the kernel is up.
    pub controller_secret: String,
    /// Borrowed host-owned TUN fd. The direct Unix child inherits this fd;
    /// its parent retains ownership until `TunDelegate.close_tun`.
    pub tun_fd: Option<i32>,
}

/// Opaque handle returned by [`KernelLauncher::spawn`]. The manager stores
/// it and hands it back to [`KernelLauncher::stop`] on disconnect. The
/// variant only matters to the launcher implementation; everything else
/// treats it as a black box.
#[derive(Debug)]
pub enum LaunchHandle {
    /// Direct spawn (Linux, or Windows/macOS dev mode). The launcher holds
    /// the actual `Child`; the handle just carries identity for logs.
    Local { pid: u32 },
    /// Privileged spawn (Win svc / Mac helper). The kernel runs in a
    /// different process tree; the handle carries the IPC endpoint we
    /// use to send `StopKernel`.
    Remote { ipc_path: String, pid: Option<u32> },
}

#[async_trait]
pub trait KernelLauncher: Send + Sync + Debug {
    /// Probe whether the privileged path is usable *right now* without
    /// actually spawning anything. Manager calls this before every connect
    /// attempt to decide TUN vs. SystemProxy.
    async fn ensure_privileged(&self) -> Result<(), LauncherError>;

    /// Spawn mihomo against the given spec. On success the launcher must
    /// have verified that the External Controller responds — the manager
    /// will hit it immediately after this returns.
    async fn spawn(&self, spec: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError>;

    /// Stop the previously-spawned kernel. Idempotent: calling on a
    /// detached handle is a no-op.
    async fn stop(&self, handle: LaunchHandle) -> Result<(), LauncherError>;

    /// Human-readable name for logs (`direct`, `svc-pipe`, `helper-socket`).
    fn name(&self) -> &'static str;

    /// Subscribe to crash / unresponsiveness events surfaced by this
    /// launcher. The default impl returns `None` for privileged launchers
    /// that don't own the kernel `Child` and therefore can't observe an
    /// exit cheaply; those rely on the manager's heartbeat path instead.
    fn failure_stream(&self) -> Option<broadcast::Receiver<KernelFailure>> {
        None
    }
}

/// Desktop TUN requires a service on macOS and Windows. System proxy runs
/// the bundled sidecar under the current user and needs no such service.
#[derive(Debug)]
pub struct DesktopServiceLauncher {
    service: Box<dyn KernelLauncher>,
    direct: DirectLauncher,
    local_active: std::sync::atomic::AtomicBool,
}

impl DesktopServiceLauncher {
    pub fn new(service: impl KernelLauncher + 'static) -> Self {
        Self {
            service: Box::new(service),
            direct: DirectLauncher::new(),
            local_active: false.into(),
        }
    }
}

#[async_trait]
impl KernelLauncher for DesktopServiceLauncher {
    async fn ensure_privileged(&self) -> Result<(), LauncherError> {
        self.service.ensure_privileged().await
    }

    async fn spawn(&self, spec: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError> {
        let local = spec.mode == super::manager::TunnelMode::SystemProxy;
        let handle = if local {
            self.direct.spawn(spec).await?
        } else {
            self.service.spawn(spec).await?
        };
        self.local_active
            .store(local, std::sync::atomic::Ordering::Release);
        Ok(handle)
    }

    async fn stop(&self, handle: LaunchHandle) -> Result<(), LauncherError> {
        match handle {
            LaunchHandle::Local { .. } => self.direct.stop(handle).await,
            LaunchHandle::Remote { .. } => self.service.stop(handle).await,
        }
    }

    fn failure_stream(&self) -> Option<broadcast::Receiver<KernelFailure>> {
        if self.local_active.load(std::sync::atomic::Ordering::Acquire) {
            self.direct.failure_stream()
        } else {
            self.service.failure_stream()
        }
    }

    fn name(&self) -> &'static str {
        "desktop-service-or-local"
    }
}

/// Phase-1 launcher: spawn the kernel directly from this process. Works
/// on Linux when the deb/rpm postinst granted `cap_net_admin` to mihomo,
/// and during desktop development on macOS/Windows when the user runs
/// the app from an already-elevated terminal or accepts that the kernel
/// will fall back to SystemProxy mode (no TUN device needed).
#[derive(Debug)]
pub struct DirectLauncher {
    /// Pre-handoff slot for the freshly-spawned mihomo `Child`. After
    /// `spawn()` confirms the External Controller is up, the `Child` is
    /// taken out of here and handed to the exit watcher task — from that
    /// point on, the watcher owns the process handle, and `stop()`
    /// communicates with the watcher via [`Self::stop_signal`].
    /// Always `None` once a spawn has settled.
    child: Mutex<Option<Child>>,
    /// Path to the kernel binary, used by the Linux capability probe in
    /// `ensure_privileged`. Optional because non-Linux hosts don't need it
    /// and tests construct the launcher without one. Set via
    /// [`DirectLauncher::with_binary_hint`].
    binary_hint: Option<PathBuf>,
    /// Fan-out channel for [`KernelFailure::Exited`] events. The watcher
    /// task spawned in `spawn` sends here when `child.wait()` returns; the
    /// manager subscribes via `failure_stream()`. Held permanently so
    /// subscribers added between spawn cycles keep working.
    failures: broadcast::Sender<KernelFailure>,
    /// Path of the log file we wrote for the *current* spawn. Read on
    /// unexpected exit to attach a tail to the `KernelFailure::Exited`
    /// event. `None` between spawns / on platforms that route through a
    /// privileged launcher.
    last_log_path: Mutex<Option<PathBuf>>,
    /// Set to `true` by [`DirectLauncher::stop`] just before we tell the
    /// watcher to kill the child. The watcher reads it and suppresses the
    /// `Exited` broadcast so we don't fire spurious "kernel died" toasts
    /// on every disconnect.
    expecting_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// One-shot-per-spawn notifier the watcher selects on. `stop()`
    /// notifies, the watcher reacts by `kill()` + `wait()`. Held in a
    /// Mutex<Option<_>> because a brand-new Notify is installed for each
    /// spawn so a previous lifetime's pending notify can't leak into the
    /// next one.
    stop_signal: Mutex<Option<std::sync::Arc<tokio::sync::Notify>>>,
}

impl Default for DirectLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl DirectLauncher {
    pub fn new() -> Self {
        let (failures, _) = broadcast::channel(FAILURE_CHANNEL_CAPACITY);
        Self {
            child: Mutex::new(None),
            binary_hint: None,
            failures,
            last_log_path: Mutex::new(None),
            expecting_stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            stop_signal: Mutex::new(None),
        }
    }

    /// Tell the launcher where the kernel binary lives so the Linux
    /// `ensure_privileged` step can read its file capabilities and report
    /// `NotPermitted("setcap missing")` instead of letting the spawn
    /// silently fail with EPERM after we already started writing config.
    /// No-op on non-Linux hosts.
    pub fn with_binary_hint(mut self, binary_path: PathBuf) -> Self {
        self.binary_hint = Some(binary_path);
        self
    }
}

#[async_trait]
impl KernelLauncher for DirectLauncher {
    async fn ensure_privileged(&self) -> Result<(), LauncherError> {
        // Linux deb/rpm postinst grants `cap_net_admin` to the mihomo binary
        // so a normal-user spawn opens `/dev/net/tun` fine. macOS / Windows
        // don't have an equivalent yet — until `xboard-helper` /
        // `xboard-svc` ship, advertise NotPermitted so the manager falls
        // back to SystemProxy (which doesn't need elevation).
        #[cfg(target_os = "linux")]
        {
            // If the caller didn't tell us where the binary lives we can't
            // probe; assume the postinst ran and let `spawn` surface any
            // late EPERM. This preserves the legacy behaviour for tests
            // and anything that constructs DirectLauncher without a hint.
            let Some(path) = self.binary_hint.as_ref() else {
                return Ok(());
            };
            if !path.exists() {
                // The "kernel binary missing" diagnostic belongs to the
                // KernelHealth probe; here we just decline to gate.
                return Ok(());
            }
            if linux_caps::has_file_capability(path) {
                Ok(())
            } else {
                Err(LauncherError::NotPermitted(format!(
                    "setcap missing on {} — install the deb/rpm package or run \
                     `sudo setcap cap_net_admin,cap_net_bind_service+ep {}` to enable TUN mode",
                    path.display(),
                    path.display(),
                )))
            }
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            Err(LauncherError::NotPermitted(
                "TUN 模式需要 xboard-helper / xboard-svc 特权进程，当前版本尚未提供".into(),
            ))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            Ok(())
        }
    }

    async fn spawn(&self, spec: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError> {
        if !spec.exec_path.exists() {
            return Err(LauncherError::Other(format!(
                "kernel binary missing: {}",
                spec.exec_path.display()
            )));
        }

        // Bail out early if we still hold a live child — caller forgot to
        // stop the previous run.
        if self.child.lock().is_some() {
            return Err(LauncherError::Other(
                "another kernel is already running under this launcher".into(),
            ));
        }

        tokio::fs::create_dir_all(&spec.work_dir).await?;
        if let Some(parent) = spec.log_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let log_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&spec.log_path)?;
        let log_clone = log_file.try_clone()?;

        let mut cmd = Command::new(&spec.exec_path);
        cmd.arg("-d")
            .arg(&spec.work_dir)
            .arg("-f")
            .arg(&spec.cfg_path)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_clone))
            .kill_on_drop(true);

        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        #[cfg(unix)]
        if let Some(fd) = spec.tun_fd {
            if fd < 3 {
                return Err(LauncherError::Other("invalid host TUN descriptor".into()));
            }
            // Android's ParcelFileDescriptor has FD_CLOEXEC set. Clear it
            // only in the forked child, never in the multithreaded parent
            // where unrelated subprocesses could otherwise inherit the VPN.
            // SAFETY: the closure performs only async-signal-safe fcntl calls.
            unsafe {
                cmd.pre_exec(move || {
                    let flags = libc::fcntl(fd, libc::F_GETFD);
                    if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }

        let child = cmd.spawn()?;
        let pid = child.id().unwrap_or(0);
        *self.child.lock() = Some(child);
        *self.last_log_path.lock() = Some(spec.log_path.clone());
        // Reset the stop-suppression flag for the *new* lifetime; if a
        // previous disconnect raced the spawn we don't want to swallow the
        // first real crash.
        self.expecting_stop
            .store(false, std::sync::atomic::Ordering::SeqCst);

        match wait_for_controller(&spec.controller_addr, &spec.controller_secret).await {
            Ok(()) => {
                // Hand off the live `Child` to a watcher task. The watcher
                // owns the handle from here on so it can `wait()` to
                // completion. `stop()` talks to it via the per-spawn
                // `Notify`; suppression of the "crashed" event is gated
                // on `expecting_stop`.
                let taken = self.child.lock().take();
                if let Some(child) = taken {
                    let notify = std::sync::Arc::new(tokio::sync::Notify::new());
                    *self.stop_signal.lock() = Some(notify.clone());
                    self.spawn_exit_watcher(child, spec.log_path.clone(), notify);
                }
                Ok(LaunchHandle::Local { pid })
            }
            Err(e) => {
                let taken = self.child.lock().take();
                if let Some(mut c) = taken {
                    let _ = c.kill().await;
                    let _ = c.wait().await;
                }
                *self.last_log_path.lock() = None;
                Err(e)
            }
        }
    }

    async fn stop(&self, _handle: LaunchHandle) -> Result<(), LauncherError> {
        // Tell the watcher this is an intentional shutdown so it stays
        // quiet when `child.wait()` returns. We set the flag *before*
        // notifying so the watcher's branch race-free observes it.
        self.expecting_stop
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let notify = self.stop_signal.lock().take();
        if let Some(notify) = notify {
            // Wake the watcher; it owns the child and will kill+wait.
            notify.notify_one();
        } else {
            // No watcher (e.g. spawn rolled back) — fall back to the
            // legacy path of killing whatever the pre-handoff slot
            // happens to hold. Almost always None.
            let taken = self.child.lock().take();
            if let Some(mut c) = taken {
                let _ = c.kill().await;
                let _ = c.wait().await;
            }
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "direct"
    }

    fn failure_stream(&self) -> Option<broadcast::Receiver<KernelFailure>> {
        Some(self.failures.subscribe())
    }
}

impl DirectLauncher {
    /// Move `child` into a tokio task and wait for it. The watcher races
    /// `child.wait()` against `stop_signal.notified()`:
    ///   * `child.wait()` wins → mihomo died on its own. Broadcast a
    ///     `KernelFailure::Exited` (unless `expecting_stop` is set, which
    ///     means `stop()` notified us a moment before the child died
    ///     anyway).
    ///   * `stop_signal` wins → user / manager asked us to shut down. Kill
    ///     and wait the child, stay silent on the broadcast channel.
    fn spawn_exit_watcher(
        &self,
        mut child: Child,
        log_path: PathBuf,
        stop_signal: std::sync::Arc<tokio::sync::Notify>,
    ) {
        let tx = self.failures.clone();
        let flag = self.expecting_stop.clone();
        tokio::spawn(async move {
            let stop_fut = stop_signal.notified();
            tokio::pin!(stop_fut);
            tokio::select! {
                status = child.wait() => {
                    if flag.load(std::sync::atomic::Ordering::SeqCst) {
                        // stop() got there nanoseconds before the child
                        // happened to exit (rare). Stay silent and reset
                        // the flag for the next spawn cycle.
                        flag.store(false, std::sync::atomic::Ordering::SeqCst);
                        return;
                    }
                    let exit_code = status.ok().and_then(|s| s.code());
                    let log_tail = tail_log_file(&log_path).await;
                    let _ = tx.send(KernelFailure::Exited { exit_code, log_tail });
                }
                _ = &mut stop_fut => {
                    // Intentional shutdown: kill, wait, stay silent.
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
    }
}

/// Read the trailing ~8 KiB of a (UTF-8-ish) log file and return it as a
/// String. Used to attach context to a `KernelFailure::Exited` event so
/// the UI can render "View logs" without a separate roundtrip.
async fn tail_log_file(path: &std::path::Path) -> Option<String> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    const MAX: u64 = 8 * 1024;
    let meta = tokio::fs::metadata(path).await.ok()?;
    let len = meta.len();
    let start = len.saturating_sub(MAX);
    let mut file = tokio::fs::File::open(path).await.ok()?;
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start)).await.ok()?;
    }
    let mut buf = Vec::with_capacity((len - start).min(MAX) as usize);
    file.read_to_end(&mut buf).await.ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    if start > 0 {
        if let Some(idx) = text.find('\n') {
            return Some(text[idx + 1..].to_string());
        }
    }
    Some(text)
}

/// Poll the External Controller's `/version` endpoint until it responds OK
/// or the 5 s budget elapses. The `secret` is required because the patched
/// YAML always sets one (manager generates a fresh hex secret per session).
async fn wait_for_controller(addr: &str, secret: &str) -> Result<(), LauncherError> {
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(500))
        .build()
        .map_err(|e| LauncherError::Other(format!("reqwest client: {e}")))?;
    let url = format!("http://{addr}/version");
    let auth = format!("Bearer {secret}");

    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match client.get(&url).header("Authorization", &auth).send().await {
            Ok(r) if r.status().is_success() => return Ok(()),
            // Anything else (connection refused, 401, 500) → keep polling.
            _ => continue,
        }
    }
    Err(LauncherError::StartTimeout)
}

/// Windows named-pipe launcher: connects to `xboard-svc` over the named
/// pipe at [`super::ipc::SVC_PIPE_PATH`], asks it to spawn mihomo as
/// LocalSystem so the kernel can create a wintun adapter. The service is
/// installed (once) on first connect via an elevated `xboard-svc.exe install`
/// invocation that the Tauri shell drives — see
/// `desktop/src-tauri/src/svc_install.rs`.
///
/// The shape mirrors `HelperSocketLauncher` on macOS deliberately: the IPC
/// frames are the same `Frame` / `Request` / `Response` enums, only the
/// transport differs (named pipe vs Unix socket). Wins / losses are
/// translated into the same `LauncherError` variants so the
/// `KernelManager`'s SystemProxy-fallback logic doesn't need to special-case
/// the platform.
#[cfg(target_os = "windows")]
#[derive(Debug)]
pub struct SvcPipeLauncher {
    pipe_path: String,
    next_id: parking_lot::Mutex<u64>,
    /// Optional callback invoked when the service is missing. Returns `Ok`
    /// once `xboard-svc` has been installed and is reachable.
    installer: Option<std::sync::Arc<dyn SvcInstaller>>,
}

#[cfg(target_os = "windows")]
impl Default for SvcPipeLauncher {
    fn default() -> Self {
        Self::new()
    }
}

/// Strategy plug for installing `xboard-svc` on first run. Tauri injects a
/// concrete impl that knows how to invoke `runas` (UAC) on the bundled
/// `xboard-svc.exe`. Same semantics as macOS `HelperInstaller`.
#[cfg(target_os = "windows")]
#[async_trait]
pub trait SvcInstaller: Send + Sync + Debug {
    async fn install(&self) -> Result<(), LauncherError>;
    async fn uninstall(&self) -> Result<(), LauncherError> {
        Err(LauncherError::Unsupported)
    }
}

#[cfg(target_os = "windows")]
impl SvcPipeLauncher {
    pub fn new() -> Self {
        Self {
            pipe_path: super::ipc::SVC_PIPE_PATH.to_string(),
            next_id: parking_lot::Mutex::new(1),
            installer: None,
        }
    }

    pub fn with_installer(mut self, installer: std::sync::Arc<dyn SvcInstaller>) -> Self {
        self.installer = Some(installer);
        self
    }

    fn next_request_id(&self) -> u64 {
        let mut g = self.next_id.lock();
        let id = *g;
        *g = id.wrapping_add(1);
        id
    }

    /// Open a fresh client connection, send one request, read one response.
    /// `ClientOptions::open` returns immediately on success; we retry briefly
    /// on `ERROR_PIPE_BUSY` to handle the race between the service finishing
    /// one client and being ready for the next.
    async fn call(&self, req: super::ipc::Request) -> Result<super::ipc::Response, LauncherError> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut client = loop {
            match super::windows_pipe::open_service_pipe(&self.pipe_path) {
                Ok(c) => break c,
                Err(e) => {
                    let raw = e.raw_os_error();
                    // ERROR_PIPE_BUSY (231): another client beat us; the docs
                    // recommend WaitNamedPipe but a short async sleep + retry
                    // is just as good for our scale.
                    if raw == Some(231) {
                        if tokio::time::Instant::now() >= deadline {
                            return Err(LauncherError::Ipc("service pipe remained busy".into()));
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        continue;
                    }
                    // ERROR_FILE_NOT_FOUND (2): service isn't installed or
                    // hasn't created its first instance yet. Map to
                    // ServiceMissing so the manager + first-run installer
                    // path can take over.
                    if raw == Some(2) {
                        return Err(LauncherError::ServiceMissing(format!(
                            "xboard-svc pipe {} not reachable: {}",
                            self.pipe_path, e
                        )));
                    }
                    return match e.kind() {
                        std::io::ErrorKind::PermissionDenied => Err(LauncherError::NotPermitted(
                            format!("pipe {} access denied: {}", self.pipe_path, e),
                        )),
                        _ => Err(LauncherError::Io(e)),
                    };
                }
            }
        };

        let id = self.next_request_id();
        let frame = super::ipc::Frame::request(id, req);
        let mut line = serde_json::to_string(&frame)
            .map_err(|e| LauncherError::Ipc(format!("encode: {e}")))?;
        line.push('\n');
        client
            .write_all(line.as_bytes())
            .await
            .map_err(|e| LauncherError::Ipc(format!("write: {e}")))?;
        client
            .flush()
            .await
            .map_err(|e| LauncherError::Ipc(format!("flush: {e}")))?;

        // We can't shutdown_write on a duplex named pipe (no half-close), so
        // rely on a single-line response framing and a read timeout.
        let (read, _write) = tokio::io::split(client);
        let mut reader = BufReader::new(read);
        let mut buf = String::new();
        let read_n = tokio::time::timeout(Duration::from_secs(60), reader.read_line(&mut buf))
            .await
            .map_err(|_| LauncherError::Ipc("response timeout".into()))?
            .map_err(|e| LauncherError::Ipc(format!("read: {e}")))?;
        if read_n == 0 {
            return Err(LauncherError::Ipc("svc closed without response".into()));
        }
        let resp_frame: super::ipc::Frame = serde_json::from_str(buf.trim_end())
            .map_err(|e| LauncherError::Ipc(format!("decode: {e}")))?;
        if resp_frame.id != id && resp_frame.id != 0 {
            // id == 0 is reserved for the SID-rejection error frame the
            // service emits before reading a request, so we accept it.
            return Err(LauncherError::Ipc(format!(
                "id mismatch: sent {id}, got {}",
                resp_frame.id
            )));
        }
        resp_frame
            .into_response()
            .ok_or_else(|| LauncherError::Ipc("expected response, got request".into()))
    }
}

#[cfg(target_os = "windows")]
#[async_trait]
impl KernelLauncher for SvcPipeLauncher {
    async fn ensure_privileged(&self) -> Result<(), LauncherError> {
        enforce_privileged_launch_policy()?;
        match self.call(super::ipc::Request::Ping).await {
            Ok(super::ipc::Response::Pong { helper_version })
                if super::ipc::compatible_service_version(&helper_version) =>
            {
                Ok(())
            }
            Ok(super::ipc::Response::Pong { .. }) => {
                let installer = self.installer.as_ref().ok_or_else(|| {
                    LauncherError::ServiceMissing("请更新辅助服务以启用 TUN".into())
                })?;
                installer.install().await?;
                wait_for_ipc_service(|| self.call(super::ipc::Request::Ping)).await
            }
            Ok(other) => Err(LauncherError::Ipc(format!(
                "unexpected ping response: {other:?}"
            ))),
            Err(LauncherError::ServiceMissing(_)) => {
                if let Some(installer) = &self.installer {
                    installer.install().await?;
                    wait_for_ipc_service(|| self.call(super::ipc::Request::Ping)).await
                } else {
                    Err(LauncherError::ServiceMissing(
                        "xboard-svc not installed".into(),
                    ))
                }
            }
            Err(e) => Err(e),
        }
    }

    async fn spawn(&self, spec: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError> {
        enforce_privileged_launch_policy()?;
        let resp = self
            .call(super::ipc::Request::StartKernelV2 {
                config_yaml: read_privileged_snapshot(&spec.cfg_path).await?,
            })
            .await?;
        match resp {
            super::ipc::Response::Started { pid } => {
                wait_for_controller(&spec.controller_addr, &spec.controller_secret).await?;
                Ok(LaunchHandle::Remote {
                    ipc_path: self.pipe_path.clone(),
                    pid: Some(pid),
                })
            }
            super::ipc::Response::Error { message } => Err(LauncherError::Other(format!(
                "svc rejected start: {message}"
            ))),
            other => Err(LauncherError::Ipc(format!(
                "unexpected start response: {other:?}"
            ))),
        }
    }

    async fn stop(&self, _handle: LaunchHandle) -> Result<(), LauncherError> {
        match self.call(super::ipc::Request::StopKernel).await {
            Ok(super::ipc::Response::Stopped) => Ok(()),
            Ok(super::ipc::Response::Error { message }) => Err(LauncherError::Other(format!(
                "svc rejected stop: {message}"
            ))),
            Ok(other) => Err(LauncherError::Ipc(format!(
                "unexpected stop response: {other:?}"
            ))),
            Err(LauncherError::ServiceMissing(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn name(&self) -> &'static str {
        "svc-pipe"
    }
}

/// macOS LaunchDaemon launcher: connects to the `xboard-helper` Unix socket,
/// asks it to fork mihomo with root privileges so the kernel can create a
/// `utun*` device. The helper is installed once via an `osascript` admin
/// prompt on first connect — no SMAppService dependency, mirroring the
/// install pattern used by clash-verge-rev.
#[cfg(target_os = "macos")]
#[derive(Debug)]
pub struct HelperSocketLauncher {
    socket_path: std::path::PathBuf,
    next_id: parking_lot::Mutex<u64>,
    /// Optional callback invoked when the helper is missing. Returns the
    /// path to the helper binary + plist that should be installed. If
    /// `None`, `ensure_privileged` returns `ServiceMissing` and the manager
    /// falls back to SystemProxy.
    installer: Option<std::sync::Arc<dyn HelperInstaller>>,
}

/// Strategy plug for installing the helper. The Tauri shell injects a
/// concrete impl that knows where the bundled helper / plist live.
#[cfg(target_os = "macos")]
#[async_trait]
pub trait HelperInstaller: Send + Sync + Debug {
    /// Run the privileged install. Returns Ok(()) once the LaunchDaemon
    /// is loaded and accepting connections, NeedsConsent if the user
    /// dismissed the auth dialog, or another LauncherError on plumbing
    /// failures.
    async fn install(&self) -> Result<(), LauncherError>;

    /// Bootout the LaunchDaemon and remove its on-disk artefacts. Same
    /// `NeedsConsent` semantics as `install`. Used by the user-facing
    /// "卸载辅助服务" entry. Default impl returns `Unsupported` so
    /// non-macOS strategies (none today) don't have to provide one.
    async fn uninstall(&self) -> Result<(), LauncherError> {
        Err(LauncherError::Unsupported)
    }
}

#[cfg(target_os = "macos")]
impl Default for HelperSocketLauncher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
impl HelperSocketLauncher {
    pub fn new() -> Self {
        Self {
            socket_path: std::path::PathBuf::from(super::ipc::HELPER_SOCKET_PATH),
            next_id: parking_lot::Mutex::new(1),
            installer: None,
        }
    }

    pub fn with_installer(mut self, installer: std::sync::Arc<dyn HelperInstaller>) -> Self {
        self.installer = Some(installer);
        self
    }

    fn next_request_id(&self) -> u64 {
        let mut g = self.next_id.lock();
        let id = *g;
        *g = id.wrapping_add(1);
        id
    }

    /// Open a fresh connection, send one request, read one response. Each
    /// call gets its own socket — connections are short-lived so we don't
    /// have to manage reconnect / heartbeat state.
    async fn call(&self, req: super::ipc::Request) -> Result<super::ipc::Response, LauncherError> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let stream = UnixStream::connect(&self.socket_path)
            .await
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
                    LauncherError::ServiceMissing(format!(
                        "helper socket {} not reachable: {}",
                        self.socket_path.display(),
                        e
                    ))
                }
                std::io::ErrorKind::PermissionDenied => LauncherError::NotPermitted(format!(
                    "helper socket {} access denied: {}",
                    self.socket_path.display(),
                    e
                )),
                _ => LauncherError::Io(e),
            })?;
        if stream.peer_cred().map_err(LauncherError::Io)?.uid() != 0 {
            return Err(LauncherError::NotPermitted(
                "辅助服务身份验证失败，请重新安装".into(),
            ));
        }
        let (read_half, mut write_half) = stream.into_split();
        let id = self.next_request_id();
        let frame = super::ipc::Frame::request(id, req);
        let mut line = serde_json::to_string(&frame)
            .map_err(|e| LauncherError::Ipc(format!("encode: {e}")))?;
        line.push('\n');
        write_half
            .write_all(line.as_bytes())
            .await
            .map_err(|e| LauncherError::Ipc(format!("write: {e}")))?;
        write_half
            .shutdown()
            .await
            .map_err(|e| LauncherError::Ipc(format!("shutdown: {e}")))?;

        let mut reader = BufReader::new(read_half);
        let mut buf = String::new();
        let read = tokio::time::timeout(Duration::from_secs(60), reader.read_line(&mut buf))
            .await
            .map_err(|_| LauncherError::Ipc("response timeout".into()))?
            .map_err(|e| LauncherError::Ipc(format!("read: {e}")))?;
        if read == 0 {
            return Err(LauncherError::Ipc("helper closed without response".into()));
        }
        let resp_frame: super::ipc::Frame = serde_json::from_str(buf.trim_end())
            .map_err(|e| LauncherError::Ipc(format!("decode: {e}")))?;
        if resp_frame.id != id {
            return Err(LauncherError::Ipc(format!(
                "id mismatch: sent {id}, got {}",
                resp_frame.id
            )));
        }
        resp_frame
            .into_response()
            .ok_or_else(|| LauncherError::Ipc("expected response, got request".into()))
    }
}

#[cfg(target_os = "macos")]
#[async_trait]
impl KernelLauncher for HelperSocketLauncher {
    async fn ensure_privileged(&self) -> Result<(), LauncherError> {
        enforce_privileged_launch_policy()?;
        match self.call(super::ipc::Request::Ping).await {
            Ok(super::ipc::Response::Pong { helper_version })
                if super::ipc::compatible_service_version(&helper_version) =>
            {
                Ok(())
            }
            Ok(super::ipc::Response::Pong { .. }) => {
                let installer = self.installer.as_ref().ok_or_else(|| {
                    LauncherError::ServiceMissing("请更新辅助服务以启用 TUN".into())
                })?;
                installer.install().await?;
                wait_for_ipc_service(|| self.call(super::ipc::Request::Ping)).await
            }
            Ok(other) => Err(LauncherError::Ipc(format!(
                "unexpected ping response: {other:?}"
            ))),
            Err(LauncherError::ServiceMissing(_)) => {
                // First-run path: try to install the helper if a strategy
                // was registered, then re-probe once. If still missing, the
                // manager downgrades to SystemProxy.
                if let Some(installer) = &self.installer {
                    installer.install().await?;
                    wait_for_ipc_service(|| self.call(super::ipc::Request::Ping)).await
                } else {
                    Err(LauncherError::ServiceMissing(
                        "xboard-helper not installed".into(),
                    ))
                }
            }
            Err(e) => Err(e),
        }
    }

    async fn spawn(&self, spec: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError> {
        enforce_privileged_launch_policy()?;
        let resp = self
            .call(super::ipc::Request::StartKernelV2 {
                config_yaml: read_privileged_snapshot(&spec.cfg_path).await?,
            })
            .await?;
        match resp {
            super::ipc::Response::Started { pid } => {
                wait_for_controller(&spec.controller_addr, &spec.controller_secret).await?;
                Ok(LaunchHandle::Remote {
                    ipc_path: self.socket_path.display().to_string(),
                    pid: Some(pid),
                })
            }
            super::ipc::Response::Error { message } => Err(LauncherError::Other(format!(
                "helper rejected start: {message}"
            ))),
            other => Err(LauncherError::Ipc(format!(
                "unexpected start response: {other:?}"
            ))),
        }
    }

    async fn stop(&self, _handle: LaunchHandle) -> Result<(), LauncherError> {
        match self.call(super::ipc::Request::StopKernel).await {
            Ok(super::ipc::Response::Stopped) => Ok(()),
            Ok(super::ipc::Response::Error { message }) => Err(LauncherError::Other(format!(
                "helper rejected stop: {message}"
            ))),
            Ok(other) => Err(LauncherError::Ipc(format!(
                "unexpected stop response: {other:?}"
            ))),
            // Helper socket gone or restarted between connect and stop —
            // treat as already-stopped rather than surfacing a hard error.
            Err(LauncherError::ServiceMissing(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn name(&self) -> &'static str {
        "helper-socket"
    }
}

/// Linux file-capability probe. Used by [`DirectLauncher::ensure_privileged`]
/// to decide whether `cap_net_admin` is set on the bundled mihomo binary;
/// when it isn't we surface `NotPermitted("setcap missing")` so the manager
/// can fall back to system-proxy mode without first writing a config and
/// crashing on EPERM at spawn-time.
#[cfg(target_os = "linux")]
pub mod linux_caps {
    use std::ffi::CString;
    use std::path::Path;

    /// Require effective CAP_NET_ADMIN in the file's permitted set. Merely
    /// having an xattr (e.g. only CAP_NET_BIND_SERVICE) does not enable TUN.
    ///
    /// Failure modes that map to `false`:
    ///   * file doesn't exist (ENOENT)
    ///   * filesystem doesn't support xattrs (ENOTSUP — e.g. AppImage tmpfs mount)
    ///   * EACCES on `security.*` (rare; would imply kernel hardening that
    ///     also blocks the spawn itself).
    pub fn has_file_capability(path: &Path) -> bool {
        let Ok(cpath) = CString::new(path.as_os_str().as_encoded_bytes()) else {
            return false;
        };
        let Ok(attr) = CString::new("security.capability") else {
            return false;
        };
        let mut bytes = [0u8; 24];
        // SAFETY: buffer is writable for the supplied size. Linux capability
        // xattrs have fixed v1/v2/v3 sizes of 12/20/24 bytes respectively.
        let rc = unsafe {
            libc_getxattr(
                cpath.as_ptr(),
                attr.as_ptr(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
            )
        };
        rc > 0 && (rc as usize) <= bytes.len() && grants_net_admin(&bytes[..rc as usize])
    }

    fn grants_net_admin(bytes: &[u8]) -> bool {
        if bytes.len() < 12 {
            return false;
        }
        let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let expected_size = match magic & 0xff00_0000 {
            0x0100_0000 => 12,
            0x0200_0000 => 20,
            0x0300_0000 => 24,
            _ => return false,
        };
        if bytes.len() != expected_size || magic & 1 == 0 {
            return false;
        }
        // A namespaced capability for another root uid does not grant host TUN.
        if expected_size == 24 && u32::from_le_bytes(bytes[20..24].try_into().unwrap()) != 0 {
            return false;
        }
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) & (1 << 12) != 0
    }

    extern "C" {
        #[link_name = "getxattr"]
        fn libc_getxattr(
            path: *const std::os::raw::c_char,
            name: *const std::os::raw::c_char,
            value: *mut std::ffi::c_void,
            size: usize,
        ) -> isize;
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn missing_file_has_no_capability() {
            // ENOENT path — the probe must report false rather than panic.
            assert!(!has_file_capability(Path::new("/nonexistent/xboard-test")));
        }

        #[test]
        fn capability_blob_requires_effective_net_admin() {
            for (revision, length) in [(1u32, 12), (2, 20), (3, 24)] {
                let mut data = vec![0u8; length];
                data[..4].copy_from_slice(&((revision << 24) | 1).to_le_bytes());
                data[4..8].copy_from_slice(&(1u32 << 12).to_le_bytes());
                assert!(grants_net_admin(&data));
                data[4..8].copy_from_slice(&(1u32 << 10).to_le_bytes());
                assert!(!grants_net_admin(&data));
                data[4..8].copy_from_slice(&(1u32 << 12).to_le_bytes());
                data[0] = 0;
                assert!(!grants_net_admin(&data));
            }
            assert!(!grants_net_admin(&[]));
            assert!(!grants_net_admin(&[0; 24]));
            let mut namespaced = vec![0u8; 24];
            namespaced[..4].copy_from_slice(&0x0300_0001u32.to_le_bytes());
            namespaced[4..8].copy_from_slice(&(1u32 << 12).to_le_bytes());
            namespaced[20..24].copy_from_slice(&1000u32.to_le_bytes());
            assert!(!grants_net_admin(&namespaced));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio::process::Command as TokioCommand;

    #[derive(Debug)]
    struct MissingService;
    #[async_trait]
    impl KernelLauncher for MissingService {
        async fn ensure_privileged(&self) -> Result<(), LauncherError> {
            Err(LauncherError::Unsupported)
        }
        async fn spawn(&self, _: KernelSpawnSpec) -> Result<LaunchHandle, LauncherError> {
            Err(LauncherError::Unsupported)
        }
        async fn stop(&self, _: LaunchHandle) -> Result<(), LauncherError> {
            Err(LauncherError::Unsupported)
        }
        fn name(&self) -> &'static str {
            "missing-service"
        }
    }

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    #[ignore = "requires SUFE_TEST_MIHOMO pointing to the bundled binary"]
    async fn real_system_proxy_launch_does_not_require_tun_service() {
        use crate::kernel::{KernelConfig, KernelDriver, MihomoDriver, TunnelMode};
        use crate::profile::{
            inject::patch_mihomo_with_settings,
            network::{LogLevel, NetworkSettings},
        };

        let launcher = DesktopServiceLauncher::new(MissingService);
        let home = tempfile::tempdir().unwrap();
        let controller = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mixed = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = controller.local_addr().unwrap().to_string();
        let port = mixed.local_addr().unwrap().port();
        let secret = uuid::Uuid::new_v4().simple().to_string();
        let path = home.path().join("config.yaml");
        let settings = NetworkSettings {
            mixed_port: Some(port),
            ipv6: false,
            log_level: LogLevel::Warning,
            ..Default::default()
        };
        let yaml = patch_mihomo_with_settings(
            "rules: ['DOMAIN,localhost,DIRECT', 'MATCH,DIRECT']\ndns: {enable: false}",
            &addr,
            &secret,
            port,
            TunnelMode::SystemProxy.into(),
            None,
            &settings,
        )
        .unwrap();
        std::fs::write(&path, yaml).unwrap();
        let mut spec = KernelSpawnSpec {
            mode: TunnelMode::Tun,
            exec_path: std::env::var_os("SUFE_TEST_MIHOMO")
                .expect("SUFE_TEST_MIHOMO")
                .into(),
            work_dir: home.path().to_path_buf(),
            cfg_path: path,
            log_path: home.path().join("kernel.log"),
            controller_addr: addr.clone(),
            controller_secret: secret.clone(),
            tun_fd: None,
        };
        assert!(matches!(
            launcher.spawn(spec.clone()).await,
            Err(LauncherError::Unsupported)
        ));
        spec.mode = TunnelMode::SystemProxy;
        drop((controller, mixed));
        let handle = launcher.spawn(spec).await.unwrap();
        assert!(matches!(handle, LaunchHandle::Local { .. }));
        let driver = MihomoDriver::new();
        driver
            .start(&KernelConfig::Mihomo {
                controller_addr: addr,
                controller_secret: secret,
            })
            .await
            .unwrap();
        driver.wait_for_mixed_port(port).await.unwrap();
        driver.stop().await.unwrap();
        launcher.stop(handle).await.unwrap();
    }

    /// Build a launcher with the given `expecting_stop` flag and return
    /// a fresh failure-channel receiver. Tests then drive `spawn_exit_watcher`
    /// against a short-lived child process (`sleep`) without going through
    /// the full kernel-spawn flow.
    fn direct_launcher_with_flag(
        flag: Arc<AtomicBool>,
    ) -> (DirectLauncher, broadcast::Receiver<KernelFailure>) {
        let l = DirectLauncher {
            child: Mutex::new(None),
            binary_hint: None,
            failures: broadcast::channel(FAILURE_CHANNEL_CAPACITY).0,
            last_log_path: Mutex::new(None),
            expecting_stop: flag,
            stop_signal: Mutex::new(None),
        };
        let rx = l.failures.subscribe();
        (l, rx)
    }

    #[tokio::test]
    async fn watcher_broadcasts_exit_when_unexpected() {
        let flag = Arc::new(AtomicBool::new(false));
        let (launcher, mut rx) = direct_launcher_with_flag(flag);
        // `true` exits immediately with status 0 — the watcher's
        // `child.wait()` arm fires before `stop_signal.notified()` ever
        // wakes, so we expect a `KernelFailure::Exited` broadcast.
        #[cfg(windows)]
        let mut command = {
            let mut command = TokioCommand::new("cmd.exe");
            command.args(["/D", "/C", "exit", "0"]);
            command
        };
        #[cfg(not(windows))]
        let mut command = TokioCommand::new("true");
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn successful child");
        let signal = std::sync::Arc::new(tokio::sync::Notify::new());
        launcher.spawn_exit_watcher(child, PathBuf::from("/nonexistent.log"), signal);
        let evt = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("watcher should fire within 2s")
            .expect("broadcast channel open");
        match evt {
            KernelFailure::Exited { exit_code, .. } => assert_eq!(exit_code, Some(0)),
            other => panic!("expected Exited, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn watcher_kills_and_stays_silent_on_stop_signal() {
        let flag = Arc::new(AtomicBool::new(false));
        let (launcher, mut rx) = direct_launcher_with_flag(flag.clone());
        // Long-lived child: `sleep 5` would last well past the test's
        // timeout. The watcher must `kill` it when the stop signal fires
        // and emit nothing on the broadcast channel.
        #[cfg(windows)]
        let mut command = {
            let mut command = TokioCommand::new("powershell.exe");
            command.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 5",
            ]);
            command
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut command = TokioCommand::new("sleep");
            command.arg("5");
            command
        };
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn sleeping child");
        let signal = std::sync::Arc::new(tokio::sync::Notify::new());
        // Set expecting_stop, fire the notify, then verify silence.
        flag.store(true, Ordering::SeqCst);
        launcher.spawn_exit_watcher(child, PathBuf::from("/nonexistent.log"), signal.clone());
        signal.notify_one();
        let outcome = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await;
        assert!(
            outcome.is_err(),
            "watcher should stay silent on stop_signal; got {outcome:?}"
        );
        // Flag should have been reset for the next spawn cycle.
        assert!(
            !flag.load(Ordering::SeqCst),
            "flag must reset after intentional stop"
        );
    }
}
