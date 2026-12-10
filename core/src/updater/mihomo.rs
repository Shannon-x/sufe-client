//! Online mihomo kernel upgrades for the desktop client.
//!
//! Source of truth is the official MetaCubeX/mihomo GitHub release. GitHub
//! publishes a SHA-256 `digest` for every release asset; the client refuses
//! any asset without one, verifies the downloaded archive against it, unpacks
//! the single executable, and runs `-v` on the result before it is used. This
//! is the same trust root the build pipeline used when it first pinned the
//! bundled kernel (see `ci/checksums/README.md`).
//!
//! Upgraded kernels live in a per-user slot (`<app data>/kernel-bin`). The
//! slot keeps the previous kernel so a failed upgrade can be undone, and the
//! bundled sidecar stays untouched so "restore bundled kernel" is always
//! possible. Privileged copies (macOS helper, Linux TUN kernel) are refreshed
//! by the desktop shell from the verified bytes; a user-writable slot is never
//! treated as a trust root for privileged installation.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, XboardError};

/// Latest stable release of the official kernel.
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/MetaCubeX/mihomo/releases/latest";

/// Archives above this size are refused before and during download. Current
/// desktop archives are 10–20 MiB.
pub const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
/// Upper bound for the unpacked executable (current builds are 30–45 MiB).
pub const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;

const USER_AGENT: &str = concat!("Sufe-Client/", env!("CARGO_PKG_VERSION"));

fn update_error(message: impl Into<String>) -> XboardError {
    XboardError::Kernel(message.into())
}

// ─── Versions ───────────────────────────────────────────────────────────

/// Parse `v1.19.30` / `1.19.30` / `v1.19.30-alpha` into a comparable triple.
/// Pre-release suffixes are ignored for ordering; the client only follows
/// the stable `releases/latest` channel.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let core = text.split(['-', '+', ' ']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// `true` only when both versions parse and `candidate` is strictly newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

/// `mihomo -v` prints e.g. `Mihomo Meta v1.19.30 darwin arm64 with go1.24.6 …`.
/// Pick the first whitespace token that looks like a version.
pub fn parse_mihomo_version(raw: &str) -> Option<String> {
    raw.lines()
        .next()?
        .split_whitespace()
        .find(|token| token.starts_with('v') && parse_version(token).is_some())
        .map(str::to_string)
}

// ─── Release metadata ───────────────────────────────────────────────────

/// One downloadable archive, already matched to this machine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lower-case hex SHA-256 of the archive, from GitHub's asset digest.
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelRelease {
    pub version: String,
    pub published_at: Option<String>,
    pub notes_url: Option<String>,
    pub asset: KernelAsset,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// Archive name the official release uses for this OS / CPU. Mirrors the
/// choice in `ci/scripts/install-mihomo-sidecar.sh`: the `compatible` builds
/// on x86-64 Windows/Linux so older CPUs keep working.
pub fn asset_name_for(version: &str, os: &str, arch: &str) -> Option<String> {
    let stem = match (os, arch) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-amd64",
        ("linux", "x86_64") => "linux-amd64-compatible",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "windows-amd64-compatible",
        ("windows", "aarch64") => "windows-arm64",
        _ => return None,
    };
    let extension = if os == "windows" { "zip" } else { "gz" };
    Some(format!("mihomo-{stem}-{version}.{extension}"))
}

/// Archive name for the machine this binary was built for.
pub fn current_asset_name(version: &str) -> Option<String> {
    asset_name_for(version, std::env::consts::OS, std::env::consts::ARCH)
}

fn parse_digest(digest: Option<&str>) -> Option<String> {
    let hex = digest?.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// Turn a GitHub release payload into the asset for `asset_name_of(version)`.
/// Fails closed: drafts, pre-releases, missing assets, missing digests and
/// non-GitHub download hosts are all rejected.
pub fn select_release(
    json: &[u8],
    asset_name_of: impl Fn(&str) -> Option<String>,
) -> Result<KernelRelease> {
    let release: GithubRelease = serde_json::from_slice(json)
        .map_err(|e| update_error(format!("内核版本信息格式无法识别：{e}")))?;
    if release.draft || release.prerelease {
        return Err(update_error("最新发布不是正式版，已跳过"));
    }
    if parse_version(&release.tag_name).is_none() {
        return Err(update_error(format!(
            "无法识别的内核版本号：{}",
            release.tag_name
        )));
    }
    let wanted = asset_name_of(&release.tag_name)
        .ok_or_else(|| update_error("当前系统或处理器架构暂不支持在线升级内核"))?;
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == wanted)
        .ok_or_else(|| {
            update_error(format!(
                "{} 版本没有适用于本机的安装文件（{wanted}）",
                release.tag_name
            ))
        })?;
    let sha256 = parse_digest(asset.digest.as_deref()).ok_or_else(|| {
        update_error("官方发布没有提供这个文件的 SHA-256 校验值，为安全起见不安装")
    })?;
    let url = url::Url::parse(&asset.browser_download_url)
        .map_err(|_| update_error("内核下载地址无效"))?;
    if url.scheme() != "https" || url.host_str() != Some("github.com") {
        return Err(update_error("内核下载地址不是官方 GitHub 地址，已拒绝"));
    }
    if asset.size > MAX_ARCHIVE_BYTES {
        return Err(update_error("内核安装文件大小异常，已拒绝"));
    }
    Ok(KernelRelease {
        version: release.tag_name,
        published_at: release.published_at,
        notes_url: release.html_url,
        asset: KernelAsset {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
            size: asset.size,
            sha256,
        },
    })
}

/// HTTP client for GitHub. `proxy` is the local mixed port while connected,
/// so users whose network cannot reach GitHub directly can still upgrade.
pub fn http_client(proxy: Option<&str>) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(5));
    builder = match proxy {
        Some(proxy) => builder.proxy(reqwest::Proxy::all(proxy)?),
        None => builder.no_proxy(),
    };
    Ok(builder.build()?)
}

fn network_error(error: reqwest::Error) -> XboardError {
    update_error(format!(
        "无法连接 GitHub（{error}）。如果所在网络无法直接访问 GitHub，请先连接代理再检查更新"
    ))
}

/// Ask GitHub for the latest stable kernel and pick this machine's asset.
pub async fn fetch_latest(client: &reqwest::Client) -> Result<KernelRelease> {
    let response = client
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(network_error)?;
    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err(update_error(
            "GitHub 暂时限制了查询次数，请稍后再试（通常一小时内恢复）",
        ));
    }
    if !status.is_success() {
        return Err(update_error(format!("查询内核版本失败（HTTP {status}）")));
    }
    let body = response.bytes().await.map_err(network_error)?;
    if body.len() > 4 * 1024 * 1024 {
        return Err(update_error("内核版本信息过大，已拒绝"));
    }
    select_release(&body, current_asset_name)
}

/// Download the archive with a size cap and verify its SHA-256 against the
/// release digest. `progress(downloaded, total)` is called as bytes arrive.
pub async fn download_verified(
    client: &reqwest::Client,
    asset: &KernelAsset,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>> {
    let mut response = client
        .get(&asset.url)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .map_err(network_error)?;
    if !response.status().is_success() {
        return Err(update_error(format!(
            "下载内核失败（HTTP {}）",
            response.status()
        )));
    }
    let total = response
        .content_length()
        .filter(|length| *length > 0)
        .unwrap_or(asset.size);
    if total > MAX_ARCHIVE_BYTES {
        return Err(update_error("内核安装文件大小异常，已拒绝"));
    }
    let mut bytes = Vec::with_capacity(total as usize);
    let mut hasher = Sha256::new();
    progress(0, total);
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if bytes.len() as u64 + chunk.len() as u64 > MAX_ARCHIVE_BYTES {
            return Err(update_error("内核安装文件大小异常，已拒绝"));
        }
        hasher.update(&chunk);
        bytes.extend_from_slice(&chunk);
        progress(bytes.len() as u64, total);
    }
    verify_digest(&hex::encode(hasher.finalize()), &asset.sha256)?;
    Ok(bytes)
}

fn verify_digest(actual: &str, expected: &str) -> Result<()> {
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(XboardError::ChecksumMismatch {
            expected: expected.to_string(),
            actual: actual.to_string(),
        })
    }
}

/// Timestamp for [`InstalledKernel::installed_at`], so shells need not
/// depend on `chrono` themselves.
pub fn now() -> DateTime<Utc> {
    Utc::now()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

// ─── Unpacking ──────────────────────────────────────────────────────────

/// Unpack the single executable from an official `.gz` / `.zip` archive.
pub fn extract_binary(asset_name: &str, archive: &[u8]) -> Result<Vec<u8>> {
    let binary = if asset_name.ends_with(".gz") {
        read_bounded(flate2::read::GzDecoder::new(archive))?
    } else if asset_name.ends_with(".zip") {
        extract_single_zip_entry(archive)?
    } else {
        return Err(update_error("不支持的内核安装文件格式"));
    };
    if binary.is_empty() {
        return Err(update_error("内核安装文件是空的"));
    }
    Ok(binary)
}

fn read_bounded(reader: impl Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    reader
        .take(MAX_BINARY_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|e| update_error(format!("解压内核失败：{e}")))?;
    if out.len() as u64 > MAX_BINARY_BYTES {
        return Err(update_error("解压后的内核大小异常，已拒绝"));
    }
    Ok(out)
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}
fn le32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// Minimal reader for the official Windows archive: exactly one `.exe`
/// entry, stored or deflated, CRC-checked. Reads sizes from the central
/// directory so data-descriptor archives work too.
fn extract_single_zip_entry(zip: &[u8]) -> Result<Vec<u8>> {
    let bad = || update_error("内核压缩包格式无效");
    // End of central directory: 22 bytes + up to 64 KiB comment.
    let search_start = zip.len().saturating_sub(22 + 65_535);
    let eocd = (search_start..zip.len().saturating_sub(21))
        .rev()
        .find(|&at| le32(zip, at) == Some(0x0605_4b50))
        .ok_or_else(bad)?;
    let entries = le16(zip, eocd + 10).ok_or_else(bad)?;
    let directory = le32(zip, eocd + 16).ok_or_else(bad)? as usize;
    let mut cursor = directory;
    let mut found = None;
    for _ in 0..entries {
        if le32(zip, cursor) != Some(0x0201_4b50) {
            return Err(bad());
        }
        let flags = le16(zip, cursor + 8).ok_or_else(bad)?;
        let method = le16(zip, cursor + 10).ok_or_else(bad)?;
        let crc = le32(zip, cursor + 16).ok_or_else(bad)?;
        let compressed = le32(zip, cursor + 20).ok_or_else(bad)? as usize;
        let uncompressed = le32(zip, cursor + 24).ok_or_else(bad)? as u64;
        let name_len = le16(zip, cursor + 28).ok_or_else(bad)? as usize;
        let extra_len = le16(zip, cursor + 30).ok_or_else(bad)? as usize;
        let comment_len = le16(zip, cursor + 32).ok_or_else(bad)? as usize;
        let local = le32(zip, cursor + 42).ok_or_else(bad)? as usize;
        let name = zip
            .get(cursor + 46..cursor + 46 + name_len)
            .ok_or_else(bad)?;
        let name = String::from_utf8_lossy(name);
        if !name.ends_with('/') && name.to_ascii_lowercase().ends_with(".exe") {
            if found.is_some() {
                return Err(update_error("内核压缩包里有多个程序文件，已拒绝"));
            }
            if flags & 0x1 != 0 {
                return Err(update_error("内核压缩包被加密，已拒绝"));
            }
            found = Some((method, crc, compressed, uncompressed, local));
        }
        cursor += 46 + name_len + extra_len + comment_len;
    }
    let (method, crc, compressed, uncompressed, local) =
        found.ok_or_else(|| update_error("内核压缩包里没有找到程序文件"))?;
    if uncompressed > MAX_BINARY_BYTES {
        return Err(update_error("解压后的内核大小异常，已拒绝"));
    }
    if le32(zip, local) != Some(0x0403_4b50) {
        return Err(bad());
    }
    let local_name = le16(zip, local + 26).ok_or_else(bad)? as usize;
    let local_extra = le16(zip, local + 28).ok_or_else(bad)? as usize;
    let start = local + 30 + local_name + local_extra;
    let data = zip.get(start..start + compressed).ok_or_else(bad)?;
    let out = match method {
        0 => data.to_vec(),
        8 => read_bounded(flate2::read::DeflateDecoder::new(data))?,
        _ => return Err(update_error("内核压缩包使用了不支持的压缩方式")),
    };
    let mut check = flate2::Crc::new();
    check.update(&out);
    if out.len() as u64 != uncompressed || check.sum() != crc {
        return Err(update_error("内核压缩包内容校验失败"));
    }
    Ok(out)
}

// ─── Running a candidate ────────────────────────────────────────────────

/// OS error for "this executable is momentarily held by someone else".
#[cfg(unix)]
const BUSY_FILE_ERROR: i32 = 26; // ETXTBSY
#[cfg(not(unix))]
const BUSY_FILE_ERROR: i32 = 32; // ERROR_SHARING_VIOLATION

/// Run `<binary> -v` and return the parsed version (or `None` if the output
/// was unrecognised). Errors when the file cannot run at all.
pub async fn probe_version(binary: &Path) -> Result<Option<String>> {
    let mut command = tokio::process::Command::new(binary);
    command
        .arg("-v")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut attempt = 0;
    let output = loop {
        let result = tokio::time::timeout(Duration::from_secs(10), command.output())
            .await
            .map_err(|_| update_error("内核自检超时"))?;
        match result {
            // Unix ETXTBSY: another thread forked while the freshly written
            // file was still open; the descriptor closes on exec. Windows
            // sharing violation: a scanner still holds the new file. Retry.
            Err(error) if error.raw_os_error() == Some(BUSY_FILE_ERROR) && attempt < 5 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(error) => return Err(update_error(format!("内核无法运行：{error}"))),
            Ok(output) => break output,
        }
    };
    if !output.status.success() {
        return Err(update_error(format!(
            "内核自检失败（退出码 {:?}）",
            output.status.code()
        )));
    }
    Ok(parse_mihomo_version(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

// ─── Per-user kernel slot ───────────────────────────────────────────────

/// Metadata for one kernel in the user slot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledKernel {
    pub version: String,
    pub asset: String,
    pub archive_sha256: String,
    pub binary_sha256: String,
    pub installed_at: DateTime<Utc>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SlotState {
    active: Option<InstalledKernel>,
    previous: Option<InstalledKernel>,
}

/// Upgraded kernels on disk:
///
/// ```text
/// <dir>/mihomo[.exe]       active upgraded kernel
/// <dir>/mihomo.prev[.exe]  kernel it replaced (only while `previous` is set)
/// <dir>/state.json         metadata for both
/// ```
///
/// When `active` is absent the bundled sidecar is used.
#[derive(Debug, Clone)]
pub struct KernelStore {
    dir: PathBuf,
}

impl KernelStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, stem: &str) -> PathBuf {
        self.dir
            .join(format!("{stem}{}", std::env::consts::EXE_SUFFIX))
    }

    pub fn binary_path(&self) -> PathBuf {
        self.file("mihomo")
    }
    fn previous_path(&self) -> PathBuf {
        self.file("mihomo.prev")
    }
    fn staging_path(&self) -> PathBuf {
        self.file("mihomo.staging")
    }
    fn state_path(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    async fn load(&self) -> SlotState {
        match tokio::fs::read(self.state_path()).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => SlotState::default(),
        }
    }

    async fn save(&self, state: &SlotState) -> Result<()> {
        let temp = self.dir.join("state.json.tmp");
        tokio::fs::write(&temp, serde_json::to_vec_pretty(state)?).await?;
        tokio::fs::rename(&temp, self.state_path()).await?;
        Ok(())
    }

    /// Rename that tolerates a file briefly held open right after it was
    /// written or executed (antivirus scans on Windows).
    async fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
        let mut attempt = 0;
        loop {
            match tokio::fs::rename(from, to).await {
                Err(error)
                    if attempt < 10
                        && (error.kind() == std::io::ErrorKind::PermissionDenied
                            || error.raw_os_error() == Some(BUSY_FILE_ERROR)) =>
                {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                result => return result,
            }
        }
    }

    /// The active upgraded kernel, if present and its bytes still match the
    /// recorded hash. A corrupted or hand-edited slot reads as "none" so the
    /// caller falls back to the bundled kernel.
    pub async fn active(&self) -> Option<(PathBuf, InstalledKernel)> {
        let info = self.load().await.active?;
        let path = self.binary_path();
        let expected = info.binary_sha256.clone();
        let check = path.clone();
        let matches = tokio::task::spawn_blocking(move || {
            std::fs::read(&check)
                .map(|bytes| sha256_hex(&bytes).eq_ignore_ascii_case(&expected))
                .unwrap_or(false)
        })
        .await
        .unwrap_or(false);
        matches.then_some((path, info))
    }

    /// Metadata of the kernel a rollback would restore (`None` = bundled).
    pub async fn previous(&self) -> Option<InstalledKernel> {
        self.load().await.previous
    }

    /// Write a verified binary next to the slot, executable, ready for
    /// [`KernelStore::activate`]. Returns its path for self-tests.
    pub async fn stage(&self, binary: &[u8]) -> Result<PathBuf> {
        tokio::fs::create_dir_all(&self.dir).await?;
        let staging = self.staging_path();
        let _ = tokio::fs::remove_file(&staging).await;
        tokio::fs::write(&staging, binary).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755)).await?;
        }
        Ok(staging)
    }

    pub async fn discard_staged(&self) {
        let _ = tokio::fs::remove_file(self.staging_path()).await;
    }

    /// Promote the staged binary. The kernel it replaces (upgraded or
    /// "bundled", i.e. none) becomes the rollback target. The running
    /// kernel must be stopped first on Windows.
    pub async fn activate(&self, info: InstalledKernel) -> Result<()> {
        let mut state = self.load().await;
        let staging = self.staging_path();
        if !tokio::fs::try_exists(&staging).await.unwrap_or(false) {
            return Err(update_error("没有待安装的内核"));
        }
        let active = self.binary_path();
        let previous = self.previous_path();
        let _ = tokio::fs::remove_file(&previous).await;
        let had_active =
            state.active.is_some() && tokio::fs::try_exists(&active).await.unwrap_or(false);
        if had_active {
            Self::rename(&active, &previous).await?;
        } else {
            let _ = tokio::fs::remove_file(&active).await;
        }
        if let Err(error) = Self::rename(&staging, &active).await {
            if had_active {
                let _ = Self::rename(&previous, &active).await;
            }
            return Err(error.into());
        }
        state.previous = if had_active {
            state.active.take()
        } else {
            None
        };
        state.active = Some(info);
        self.save(&state).await
    }

    /// Undo the last [`KernelStore::activate`]: restore the previous upgraded
    /// kernel, or clear the slot when the previous one was the bundled kernel.
    /// Returns the kernel that is now active (`None` = bundled).
    pub async fn rollback(&self) -> Result<Option<InstalledKernel>> {
        let mut state = self.load().await;
        let active = self.binary_path();
        let previous = self.previous_path();
        match state.previous.take() {
            Some(info) if tokio::fs::try_exists(&previous).await.unwrap_or(false) => {
                let _ = tokio::fs::remove_file(&active).await;
                Self::rename(&previous, &active).await?;
                state.active = Some(info);
            }
            _ => {
                let _ = tokio::fs::remove_file(&active).await;
                let _ = tokio::fs::remove_file(&previous).await;
                state.active = None;
            }
        }
        self.save(&state).await?;
        Ok(state.active)
    }

    /// Remove every upgraded kernel; the bundled sidecar takes over.
    pub async fn reset(&self) -> Result<()> {
        for path in [
            self.binary_path(),
            self.previous_path(),
            self.staging_path(),
        ] {
            let _ = tokio::fs::remove_file(path).await;
        }
        if tokio::fs::try_exists(&self.dir).await.unwrap_or(false) {
            self.save(&SlotState::default()).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v1.19.30"), Some((1, 19, 30)));
        assert_eq!(parse_version("1.19"), Some((1, 19, 0)));
        assert_eq!(parse_version("v1.19.30-alpha"), Some((1, 19, 30)));
        assert_eq!(parse_version("alpha"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert!(is_newer("v1.19.31", "v1.19.30"));
        assert!(is_newer("v1.20.0", "v1.19.99"));
        assert!(!is_newer("v1.19.30", "v1.19.30"));
        assert!(!is_newer("v1.19.9", "v1.19.30"));
        assert!(!is_newer("garbage", "v1.19.30"));
    }

    #[test]
    fn mihomo_version_line_is_parsed() {
        assert_eq!(
            parse_mihomo_version(
                "Mihomo Meta v1.19.30 darwin arm64 with go1.24.6 Sat Aug 16 2025\nUse tags: with_gvisor"
            ),
            Some("v1.19.30".into())
        );
        assert_eq!(parse_mihomo_version("version unknown"), None);
    }

    #[test]
    fn asset_names_match_official_release_files() {
        assert_eq!(
            asset_name_for("v1.19.30", "macos", "aarch64").as_deref(),
            Some("mihomo-darwin-arm64-v1.19.30.gz")
        );
        assert_eq!(
            asset_name_for("v1.19.30", "macos", "x86_64").as_deref(),
            Some("mihomo-darwin-amd64-v1.19.30.gz")
        );
        assert_eq!(
            asset_name_for("v1.19.30", "linux", "x86_64").as_deref(),
            Some("mihomo-linux-amd64-compatible-v1.19.30.gz")
        );
        assert_eq!(
            asset_name_for("v1.19.30", "windows", "x86_64").as_deref(),
            Some("mihomo-windows-amd64-compatible-v1.19.30.zip")
        );
        assert_eq!(asset_name_for("v1.19.30", "android", "aarch64"), None);
    }

    fn release_json(digest: Option<&str>, url: &str, prerelease: bool) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "tag_name": "v1.19.31",
            "draft": false,
            "prerelease": prerelease,
            "published_at": "2026-12-01T00:00:00Z",
            "html_url": "https://github.com/MetaCubeX/mihomo/releases/tag/v1.19.31",
            "assets": [
                {"name": "mihomo-linux-amd64-compatible-v1.19.31.gz", "size": 100,
                 "browser_download_url": url, "digest": digest},
                {"name": "mihomo-darwin-arm64-v1.19.31.gz", "size": 100,
                 "browser_download_url": "https://github.com/x", "digest": null}
            ]
        }))
        .unwrap()
    }

    fn linux(version: &str) -> Option<String> {
        asset_name_for(version, "linux", "x86_64")
    }

    #[test]
    fn release_selection_requires_digest_and_official_host() {
        let good_url = "https://github.com/MetaCubeX/mihomo/releases/download/v1.19.31/mihomo-linux-amd64-compatible-v1.19.31.gz";
        let digest = format!("sha256:{}", "AB".repeat(32));
        let release = select_release(&release_json(Some(&digest), good_url, false), linux).unwrap();
        assert_eq!(release.version, "v1.19.31");
        assert_eq!(release.asset.sha256, "ab".repeat(32));
        assert_eq!(release.asset.url, good_url);

        assert!(select_release(&release_json(None, good_url, false), linux).is_err());
        assert!(select_release(&release_json(Some("sha512:00"), good_url, false), linux).is_err());
        assert!(select_release(
            &release_json(Some(&digest), "https://evil.example/m.gz", false),
            linux
        )
        .is_err());
        assert!(select_release(&release_json(Some(&digest), good_url, true), linux).is_err());
        // Asset exists but without digest.
        assert!(
            select_release(&release_json(Some(&digest), good_url, false), |v| {
                asset_name_for(v, "macos", "aarch64")
            })
            .is_err()
        );
        // No asset for this machine at all.
        assert!(
            select_release(&release_json(Some(&digest), good_url, false), |v| {
                asset_name_for(v, "windows", "x86_64")
            })
            .is_err()
        );
    }

    #[test]
    fn digest_mismatch_is_rejected() {
        let bytes = b"kernel";
        assert!(verify_digest(&sha256_hex(bytes), &sha256_hex(bytes).to_uppercase()).is_ok());
        assert!(matches!(
            verify_digest(&sha256_hex(bytes), &sha256_hex(b"other")),
            Err(XboardError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn gzip_archives_unpack() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(b"\x7fELF fake kernel").unwrap();
        let archive = encoder.finish().unwrap();
        assert_eq!(
            extract_binary("mihomo-linux-amd64-v1.gz", &archive).unwrap(),
            b"\x7fELF fake kernel"
        );
        assert!(extract_binary("mihomo-linux-amd64-v1.gz", b"not gzip").is_err());
        assert!(extract_binary("mihomo.tar", &archive).is_err());
    }

    /// Build a one-entry zip by hand (deflated, with data descriptor flag)
    /// to exercise the central-directory reader.
    fn zip_with(name: &str, content: &[u8], method: u16) -> Vec<u8> {
        let data = if method == 8 {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(content).unwrap();
            encoder.finish().unwrap()
        } else {
            content.to_vec()
        };
        let mut crc = flate2::Crc::new();
        crc.update(content);
        let crc = crc.sum();
        let mut zip = Vec::new();
        let local_offset = zip.len() as u32;
        zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0008u16.to_le_bytes()); // data descriptor
        zip.extend_from_slice(&method.to_le_bytes());
        zip.extend_from_slice(&[0; 4]); // time/date
        zip.extend_from_slice(&[0; 12]); // crc + sizes deferred
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(&data);
        zip.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
        zip.extend_from_slice(&crc.to_le_bytes());
        zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(content.len() as u32).to_le_bytes());
        let directory = zip.len() as u32;
        zip.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0x0008u16.to_le_bytes());
        zip.extend_from_slice(&method.to_le_bytes());
        zip.extend_from_slice(&[0; 4]);
        zip.extend_from_slice(&crc.to_le_bytes());
        zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(content.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&[0; 12]); // extra, comment, disk, attrs
        zip.extend_from_slice(&local_offset.to_le_bytes());
        zip.extend_from_slice(name.as_bytes());
        let directory_len = zip.len() as u32 - directory;
        zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        zip.extend_from_slice(&[0; 4]);
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&directory_len.to_le_bytes());
        zip.extend_from_slice(&directory.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn zip_archives_unpack_and_are_crc_checked() {
        let content = b"MZ fake windows kernel".repeat(100);
        for method in [0u16, 8] {
            let zip = zip_with("mihomo-windows-amd64-compatible.exe", &content, method);
            assert_eq!(extract_binary("k.zip", &zip).unwrap(), content);
        }
        let mut corrupt = zip_with("mihomo.exe", &content, 0);
        corrupt[60] ^= 0xff;
        assert!(extract_binary("k.zip", &corrupt).is_err());
        assert!(extract_binary("k.zip", &zip_with("readme.txt", b"x", 0)).is_err());
        assert!(extract_binary("k.zip", b"PK nonsense").is_err());
    }

    /// One-shot HTTP server on localhost that answers every request with
    /// `body`, so the download path runs against a real socket.
    async fn serve(body: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let body = body.clone();
                tokio::spawn(async move {
                    let mut request = [0u8; 2048];
                    let _ = socket.read(&mut request).await;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{address}/kernel.gz")
    }

    #[tokio::test]
    async fn download_is_verified_against_the_release_digest() {
        let body = b"official archive bytes".repeat(4096);
        let url = serve(body.clone()).await;
        let client = http_client(None).unwrap();
        let mut asset = KernelAsset {
            name: "kernel.gz".into(),
            url,
            size: body.len() as u64,
            sha256: sha256_hex(&body),
        };
        let mut seen = Vec::new();
        let bytes = download_verified(&client, &asset, |done, total| seen.push((done, total)))
            .await
            .unwrap();
        assert_eq!(bytes, body);
        assert_eq!(seen.first(), Some(&(0, body.len() as u64)));
        assert_eq!(seen.last(), Some(&(body.len() as u64, body.len() as u64)));

        // Same bytes, different published digest: the download is refused.
        asset.sha256 = sha256_hex(b"something else");
        assert!(matches!(
            download_verified(&client, &asset, |_, _| {}).await,
            Err(XboardError::ChecksumMismatch { .. })
        ));
    }

    /// Live check against the real release host, using the digest pinned in
    /// `ci/checksums/v1.19.30.sha256`. Needs network access:
    /// `cargo test -p xboard-core --lib live_official_archive -- --ignored`.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[tokio::test]
    #[ignore = "downloads the official v1.19.30 archive from GitHub"]
    async fn live_official_archive_downloads_unpacks_and_runs() {
        let name = current_asset_name("v1.19.30").unwrap();
        let asset = KernelAsset {
            url: format!("https://github.com/MetaCubeX/mihomo/releases/download/v1.19.30/{name}"),
            name,
            size: 0,
            sha256: "db214c7a2517e63c150d123178d16d102e03a241ccdae4e5e07ffbe9cf56c6f9".into(),
        };
        // Honour the environment's proxy and extra CA bundle here (CI and
        // sandboxed runners); the app itself never does.
        let mut builder = reqwest::Client::builder().user_agent(USER_AGENT);
        if let Some(pem) = std::env::var_os("SSL_CERT_FILE").and_then(|p| std::fs::read(p).ok()) {
            for certificate in reqwest::Certificate::from_pem_bundle(&pem).unwrap_or_default() {
                builder = builder.add_root_certificate(certificate);
            }
        }
        let client = builder.build().unwrap();
        let archive = download_verified(&client, &asset, |_, _| {}).await.unwrap();
        let binary = extract_binary(&asset.name, &archive).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = KernelStore::new(dir.path());
        let staged = store.stage(&binary).await.unwrap();
        assert_eq!(
            probe_version(&staged).await.unwrap().as_deref(),
            Some("v1.19.30")
        );
    }

    fn info(version: &str, binary: &[u8]) -> InstalledKernel {
        InstalledKernel {
            version: version.into(),
            asset: format!("mihomo-{version}.gz"),
            archive_sha256: "00".repeat(32),
            binary_sha256: sha256_hex(binary),
            installed_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn slot_activates_rolls_back_and_resets() {
        let dir = tempfile::tempdir().unwrap();
        let store = KernelStore::new(dir.path().join("kernel-bin"));
        assert!(store.active().await.is_none());

        // First upgrade: rollback target is the bundled kernel.
        store.stage(b"kernel one").await.unwrap();
        store
            .activate(info("v1.19.31", b"kernel one"))
            .await
            .unwrap();
        let (path, active) = store.active().await.unwrap();
        assert_eq!(active.version, "v1.19.31");
        assert_eq!(std::fs::read(&path).unwrap(), b"kernel one");
        assert!(store.previous().await.is_none());

        // Second upgrade keeps the first as the rollback target.
        store.stage(b"kernel two").await.unwrap();
        store
            .activate(info("v1.19.32", b"kernel two"))
            .await
            .unwrap();
        assert_eq!(store.active().await.unwrap().1.version, "v1.19.32");
        assert_eq!(store.previous().await.unwrap().version, "v1.19.31");

        let restored = store.rollback().await.unwrap();
        assert_eq!(restored.unwrap().version, "v1.19.31");
        let (path, _) = store.active().await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"kernel one");

        // Rolling back past the first upgrade returns to the bundled kernel.
        assert!(store.rollback().await.unwrap().is_none());
        assert!(store.active().await.is_none());

        store.stage(b"kernel three").await.unwrap();
        store
            .activate(info("v1.19.33", b"kernel three"))
            .await
            .unwrap();
        store.reset().await.unwrap();
        assert!(store.active().await.is_none());
        assert!(store.previous().await.is_none());
    }

    #[tokio::test]
    async fn tampered_slot_falls_back_to_bundled() {
        let dir = tempfile::tempdir().unwrap();
        let store = KernelStore::new(dir.path());
        store.stage(b"genuine").await.unwrap();
        store.activate(info("v1.19.31", b"genuine")).await.unwrap();
        std::fs::write(store.binary_path(), b"tampered").unwrap();
        assert!(store.active().await.is_none());
    }

    #[tokio::test]
    async fn activate_without_staged_binary_fails() {
        let dir = tempfile::tempdir().unwrap();
        let store = KernelStore::new(dir.path());
        assert!(store.activate(info("v1.19.31", b"x")).await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probe_reads_version_from_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let store = KernelStore::new(dir.path());
        let script = b"#!/bin/sh\necho 'Mihomo Meta v1.19.31 linux amd64 with go1.24'\n";
        let staged = store.stage(script).await.unwrap();
        assert_eq!(
            probe_version(&staged).await.unwrap().as_deref(),
            Some("v1.19.31")
        );
        let failing = store.stage(b"#!/bin/sh\nexit 3\n").await.unwrap();
        assert!(probe_version(&failing).await.is_err());
    }
}
