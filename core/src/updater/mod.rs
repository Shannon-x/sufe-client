//! Kernel and application self-updater.
//!
//! * [`mihomo`] — what the desktop client ships today: upgrade the kernel
//!   from the official MetaCubeX release, verified against the SHA-256
//!   GitHub publishes for each asset, with rollback.
//! * [`kernel`] / [`app`] — manifest shapes for a self-hosted CDN with
//!   ed25519-signed manifests. Not wired to any UI.

pub mod app;
pub mod kernel;
/// In-app upgrade of the desktop mihomo kernel from official releases.
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub mod mihomo;

pub use kernel::{KernelAsset, KernelManifest, KernelManifestPayload, KernelUpdater};
