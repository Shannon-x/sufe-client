//! Tauri shell entry. Keeps the desktop binary intentionally thin —
//! all business logic lives in the `xboard-core` crate. Commands here
//! are 1:1 wrappers that hand a `tauri::State<AppState>` to a
//! function from `commands/` and surface the result back to JS.

mod commands;
mod config;
mod error;
#[cfg(target_os = "macos")]
mod helper_install;
mod hotkeys;
mod kernel_slot;
#[cfg(target_os = "linux")]
mod linux_launcher;
mod persistence;
mod state;
#[cfg(target_os = "windows")]
mod svc_install;
mod tray;
mod window_layout;

pub use error::CommandError;
pub use state::AppState;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{Emitter, Manager, RunEvent, WindowEvent};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use xboard_core::storage::KeyringStore;
use xboard_core::storage::SecureStore;

use crate::commands::session::SECURE_SERVICE;
use crate::persistence::Persistence;

/// Argument the OS login item passes so a start-at-login launch can be told
/// apart from the user opening the app themselves.
const AUTOSTART_ARG: &str = "--autostart";

/// Entry point invoked by `main.rs` (and, on mobile, by the platform shim).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    let app_state = AppState::default();

    // True only when the user actually wants to terminate the process — set
    // by the tray "Quit" item and by `RunEvent::ExitRequested` (Cmd+Q on
    // macOS, host shutdown on Windows). Used by `WindowEvent::CloseRequested`
    // to decide between "hide to tray" and "let the close go through".
    let quit_requested = Arc::new(AtomicBool::new(false));
    let qr_for_close = quit_requested.clone();
    let qr_for_run = quit_requested.clone();
    let qr_for_setup = quit_requested.clone();

    let mut builder = tauri::Builder::default();

    // Must be the first plugin: a second launch hands over to the running
    // copy and exits before anything else (kernel, tray, proxy) is touched.
    // Two copies would otherwise fight over the system proxy and TUN device.
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app);
        }));
    }

    builder = builder
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_process::init());

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        builder = builder
            .plugin(tauri_plugin_deep_link::init())
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec![AUTOSTART_ARG]),
            ))
            .plugin(hotkeys::plugin());
    }

    let app = builder
        .manage(app_state)
        .manage(hotkeys::HotkeyState::default())
        .manage(window_layout::WindowLayoutState::default())
        .setup(move |app| {
            // Backend URL is fixed at build time (see `config.rs`). Wire up
            // the HttpClient eagerly so the frontend can call any auth/user
            // command without first asking the user for a host.
            if let Some(state) = app.try_state::<AppState>() {
                match config::create_client() {
                    Ok(client) => *state.client.write() = Some(client),
                    Err(e) => tracing::error!(error = %e, "failed to init HttpClient"),
                }

                // Preferences (subscribe_token, last login email, last
                // checkLogin timestamp) — failure here just means hydrate
                // returns None and the user re-logs in.
                match Persistence::load(app.handle()) {
                    Ok(p) => {
                        let _ = state.persistence.set(Arc::new(p));
                    }
                    Err(e) => {
                        tracing::error!(error = ?e, "failed to load preferences store");
                    }
                }

                // OS keychain handle. The trait object lets a future
                // Linux-no-dbus / Android backend slot in here.
                #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
                {
                    let secure: Arc<dyn SecureStore> = Arc::new(KeyringStore::new(SECURE_SERVICE));
                    let _ = state.secure.set(secure);
                }
            }
            // Broadcast kernel state changes to the frontend. The receiver
            // is created lazily — we (cheaply) poll the AppState for an
            // initialized kernel; subscribing once it appears costs O(1).
            spawn_state_forwarder(app.handle().clone());
            // Sibling forwarder for kernel-health events
            // (`connection://kernel-failure` / `connection://kernel-healthy`).
            spawn_health_forwarder(app.handle().clone());
            // Stream kernel logs to the frontend Logs page as `connection://log`.
            spawn_log_forwarder(app.handle().clone());

            // Saved global shortcuts (none by default).
            hotkeys::restore(app.handle());

            // System tray with quick connect / disconnect / mode / node
            // controls. Tray actions emit `tray://*` events that the frontend
            // store handles, so all the auth / kernel-readiness logic lives in
            // one place (the Pinia connection store) instead of being
            // duplicated here.
            tray::install(app.handle(), qr_for_setup.clone())?;

            // The window is created hidden (see tauri.conf.json) at the
            // compact sign-in size. Someone who is still signed in goes
            // straight to the workspace, so give them the workspace size
            // before the window appears instead of growing it in front of
            // them. A saved session is only a hint — if it turns out to be
            // stale the frontend reports the sign-in layout a moment later.
            let persistence = app
                .try_state::<AppState>()
                .and_then(|state| state.snapshot_persistence());
            let opening = if persistence.as_ref().is_some_and(|p| p.session().is_some()) {
                window_layout::WindowLayout::Workspace
            } else {
                window_layout::WindowLayout::SignIn
            };
            if let Some(window) = app.get_webview_window("main") {
                if let Err(e) = window_layout::apply(&window, opening) {
                    tracing::warn!(error = %e, "could not size the main window");
                }
            }

            // Show it now unless the OS started us at login and the user
            // asked for a quiet start, in which case the app waits in the
            // tray.
            let launched_at_login = std::env::args().any(|arg| arg == AUTOSTART_ARG);
            let silent_start = persistence.is_some_and(|p| p.desktop().silent_start);
            if !(launched_at_login && silent_start) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(move |window, event| match event {
            // Intercept user-initiated close on the main window: hide to
            // tray instead of tearing the app down. The `quit_requested`
            // flag is the escape hatch — set by the tray Quit item or by
            // `RunEvent::ExitRequested` — and lets the close fall through
            // so the kernel cleanup branch below can run.
            WindowEvent::CloseRequested { api, .. }
                if window.label() == "main" && !qr_for_close.load(Ordering::SeqCst) =>
            {
                api.prevent_close();
                let _ = window.hide();
                // Frontend uses this to show a one-shot toast explaining
                // that the app is now in the tray (gated on its own
                // localStorage flag so users only see it once).
                let _ = window.app_handle().emit("xboard://hidden-to-tray", ());
            }
            // Cleanly tear down the kernel when the main window is being
            // destroyed. Otherwise mihomo lingers and TUN routes / system
            // proxy stay applied — exactly the failure mode users hate.
            WindowEvent::Destroyed if window.label() == "main" => {
                cleanup_kernel(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::meta::app_version,
            commands::meta::core_version,
            commands::auth::login,
            commands::auth::register,
            commands::auth::send_email_verify,
            commands::auth::forget_password,
            commands::auth::logout,
            commands::session::hydrate_session,
            commands::session::check_login,
            commands::guest::fetch_site_config,
            commands::guest::fetch_client_config,
            commands::guest::gift_card_check,
            commands::guest::gift_card_redeem,
            commands::guest::gift_card_history,
            commands::guest::fetch_invites,
            commands::guest::create_invite,
            commands::custom_rules::fetch_custom_rules,
            commands::custom_rules::save_custom_rules,
            commands::support::support_request,
            commands::user::current_user,
            commands::user::current_subscribe,
            commands::connection::connect,
            commands::connection::disconnect,
            commands::connection::connection_state,
            commands::connection::set_tunnel_mode,
            commands::connection::set_outbound_mode,
            commands::connection::outbound_mode,
            commands::network::network_settings,
            commands::network::save_network_settings,
            commands::network::exit_location,
            commands::network::check_services,
            commands::connection::proxies,
            commands::connection::select_proxy,
            commands::connection::latency_test,
            commands::connection::node_geo_test,
            commands::connection::resolve_node_geo_batch,
            commands::connection::current_traffic,
            commands::connection::connections,
            commands::connection::close_connection,
            commands::connection::close_all_connections,
            commands::connection::rules,
            commands::connection::reconnect,
            commands::connection::set_proxy_guard_enabled,
            commands::connection::proxy_guard_enabled,
            commands::nodes::preview_subscribe_nodes,
            commands::nodes::offline_latency_test,
            commands::nodes::preview_subscribe_groups,
            commands::kernel::kernel_health,
            commands::kernel::kernel_version,
            commands::kernel::tail_kernel_log,
            commands::kernel_update::kernel_update_check,
            commands::kernel_update::kernel_update_apply,
            commands::kernel_update::kernel_update_restore,
            commands::helper::helper_status,
            commands::helper::helper_install,
            commands::helper::helper_uninstall,
            commands::notice::fetch_notices,
            commands::billing::fetch_plans,
            commands::billing::fetch_orders,
            commands::billing::fetch_order,
            commands::billing::open_payment_window,
            commands::billing::fetch_payment_methods,
            commands::billing::save_order,
            commands::billing::checkout_order,
            commands::billing::check_order,
            commands::billing::check_coupon,
            commands::billing::cancel_order,
            commands::ticket::fetch_tickets,
            commands::ticket::fetch_ticket,
            commands::ticket::reply_ticket,
            commands::ticket::close_ticket,
            commands::ticket::save_ticket,
            commands::desktop::launch_settings,
            commands::desktop::set_autostart,
            commands::desktop::set_silent_start,
            commands::desktop::hotkeys,
            commands::desktop::set_hotkey,
            commands::desktop::update_tray,
            commands::desktop::set_window_layout,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    // Switch from `.run(context)` to `.build(context)` + manual loop so we
    // can latch `quit_requested` on `ExitRequested`. Without this, Cmd+Q on
    // macOS / shutdown on Windows would be silently swallowed by our
    // close-to-tray handler.
    app.run(move |app, event| {
        if let RunEvent::ExitRequested { .. } = event {
            qr_for_run.store(true, Ordering::SeqCst);
            cleanup_kernel(app);
        }
    });
}

/// Every exit entry point restores the proxy before the event loop ends.
fn cleanup_kernel(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    state.connection_generation.fetch_add(1, Ordering::SeqCst);
    let Some(manager) = state.kernel.get().cloned() else {
        return;
    };
    tauri::async_runtime::block_on(async move {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), manager.disconnect()).await;
    });
}

/// Bring the main window to the foreground. Used by both the tray menu
/// "Show" action and left-clicking the tray icon. Idempotent — calling on
/// an already-visible window just refocuses it.
pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Global-shortcut behaviour: hide the window when it is in front, bring it
/// forward otherwise (hidden, minimized or behind another window).
pub(crate) fn toggle_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let in_front = window.is_visible().unwrap_or(false)
        && !window.is_minimized().unwrap_or(false)
        && window.is_focused().unwrap_or(false);
    if in_front {
        let _ = window.hide();
    } else {
        show_main_window(app);
    }
}

/// Background task: once the user triggers their first connect, the
/// `KernelManager` is initialized; we then subscribe to its broadcast
/// channel and re-emit each state to the JS side as
/// `xboard://connection-state`.
fn spawn_state_forwarder(app: tauri::AppHandle) {
    use futures::StreamExt;
    use std::time::Duration;
    use tauri::Emitter;

    tauri::async_runtime::spawn(async move {
        // Poll until the kernel is built — no busy spin: 250 ms cadence
        // is well below the user-perceptible threshold for state updates.
        let manager = loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Some(state) = app.try_state::<AppState>() {
                if let Some(km) = state.kernel.get().cloned() {
                    break km;
                }
            }
        };

        // Replay the *current* state once so listeners that hooked up
        // before the manager existed get a well-defined initial value, and
        // seed the tray tooltip.
        let initial = manager.state();
        let _ = app.emit("xboard://connection-state", initial.clone());
        tray::set_connection_state(&app, &initial);

        let mut stream = manager.subscribe_state();
        while let Some(next) = stream.next().await {
            let _ = app.emit("xboard://connection-state", next.clone());
            tray::set_connection_state(&app, &next);
        }
    });
}

/// Background task: same shape as [`spawn_state_forwarder`] but pumping
/// the kernel-health channel into two distinct frontend events so the UI
/// can wire them independently. `Exited` / `Unresponsive` both land on
/// `connection://kernel-failure` (the UI dispatches on `kind`), and
/// `Healthy` lands on `connection://kernel-healthy` so a banner can clear.
fn spawn_health_forwarder(app: tauri::AppHandle) {
    use futures::StreamExt;
    use std::time::Duration;
    use tauri::Emitter;
    use xboard_core::kernel::KernelHealthEvent;

    tauri::async_runtime::spawn(async move {
        let manager = loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Some(state) = app.try_state::<AppState>() {
                if let Some(km) = state.kernel.get().cloned() {
                    break km;
                }
            }
        };
        let mut stream = manager.subscribe_health();
        while let Some(evt) = stream.next().await {
            match evt {
                KernelHealthEvent::Healthy => {
                    let _ = app.emit("connection://kernel-healthy", serde_json::json!({}));
                }
                other @ (KernelHealthEvent::Exited { .. }
                | KernelHealthEvent::Unresponsive { .. }) => {
                    let _ = app.emit("connection://kernel-failure", other);
                }
            }
        }
    });
}

/// Background task: pump the kernel's live log stream to the frontend Logs
/// page as `connection://log`. The driver's broadcast channel exists for the
/// manager's whole lifetime, so a single early subscription captures logs
/// across every connect/disconnect cycle.
fn spawn_log_forwarder(app: tauri::AppHandle) {
    use futures::StreamExt;
    use std::time::Duration;
    use tauri::Emitter;

    tauri::async_runtime::spawn(async move {
        let manager = loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Some(state) = app.try_state::<AppState>() {
                if let Some(km) = state.kernel.get().cloned() {
                    break km;
                }
            }
        };
        let mut stream = manager.live_logs();
        while let Some(line) = stream.next().await {
            let _ = app.emit("connection://log", line);
        }
    });
}

fn init_tracing() {
    use tracing_subscriber::{fmt, EnvFilter};
    let filter = EnvFilter::try_from_env("XBOARD_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,xboard_core=debug,xboard_desktop_lib=debug"));
    let _ = fmt().with_env_filter(filter).with_target(false).try_init();
}
