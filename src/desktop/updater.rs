use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    process::Command,
    sync::Arc,
};

#[cfg(windows)]
use std::{env, os::windows::process::CommandExt, path::PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub(super) struct Update {
    pub version: String,
    digest: [u8; 32],
    size: u64,
}

pub(super) enum Status {
    Checking,
    Current,
    Available(Arc<Update>),
    Downloading,
    Ready,
    Error(String),
}

#[cfg(windows)]
#[path = "update_http.rs"]
mod http;
#[cfg(target_os = "macos")]
#[path = "updater_macos.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub(super) use macos::stage;

pub(super) const RELEASES_URL: &str = "https://github.com/Borderliner/sect-forge/releases/latest";
const MANIFEST_URL: &str =
    "https://github.com/Borderliner/sect-forge/releases/latest/download/sect-forge-update.json";
const API_URL: &str = "https://api.github.com/repos/Borderliner/sect-forge/releases/latest";

const REPOSITORY: &str = "Borderliner/sect-forge";
#[cfg(windows)]
const ASSET: &str = "sect-forge.exe";
#[cfg(target_os = "macos")]
const ASSET: &str = "Sect-Forge-macOS-arm64.zip";
#[cfg(windows)]
const FILE_MAGIC: &[u8; 2] = b"MZ";
#[cfg(target_os = "macos")]
const FILE_MAGIC: &[u8; 2] = b"PK";
const USER_AGENT: &str = concat!("SectForge/", env!("CARGO_PKG_VERSION"));
const DOWNLOAD_LIMIT: u64 = 256 * 1024 * 1024;
#[cfg(windows)]
const NO_WINDOW: u32 = 0x08000000;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn version(value: &str) -> Option<[u64; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        *number = part.parse().ok()?;
        if part != number.to_string() {
            return None;
        }
    }
    (parts.next().is_none()).then_some(numbers)
}

#[cfg(windows)]
fn system32() -> Result<PathBuf> {
    Ok(
        PathBuf::from(env::var_os("SystemRoot").context("Windows system folder is unavailable.")?)
            .join("System32"),
    )
}

#[cfg(windows)]
fn powershell() -> Result<Command> {
    let mut command = Command::new(system32()?.join("WindowsPowerShell/v1.0/powershell.exe"));
    command
        .creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command"]);
    Ok(command)
}

#[cfg(windows)]
fn get(url: &str, maximum: u64, timeout: u64, output: impl Write) -> Result<()> {
    // WinHTTP handles the user's Windows proxy settings. Keep curl for users who
    // explicitly set its proxy environment variables, including NO_PROXY.
    if ["HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"]
        .iter()
        .any(|key| env::var_os(key).is_some_and(|value| !value.is_empty()))
    {
        return get_with_curl(url, maximum, timeout, output);
    }
    http::get(url, maximum, timeout, output)
}

#[cfg(target_os = "macos")]
fn get(url: &str, maximum: u64, timeout: u64, output: impl Write) -> Result<()> {
    get_with_curl(url, maximum, timeout, output)
}

fn get_with_curl(url: &str, maximum: u64, timeout: u64, output: impl Write) -> Result<()> {
    let staging = tempfile::tempdir()?;
    let response_body = staging.path().join("response");
    #[cfg(windows)]
    let mut command = Command::new(system32()?.join("curl.exe"));
    #[cfg(windows)]
    command.creation_flags(NO_WINDOW);
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/curl");
    let response = command
        .args([
            "--disable",
            "--silent",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "8",
            "--max-time",
            &timeout.to_string(),
            "--user-agent",
            USER_AGENT,
            "--max-filesize",
            &maximum.to_string(),
            "--write-out",
            "%{http_code}",
            "--output",
        ])
        .arg(&response_body)
        .arg(url)
        .output()
        .context("Couldn’t start curl for the GitHub request.")?;
    match response.status.code() {
        Some(0) => (),
        Some(28) => anyhow::bail!("GitHub request timed out."),
        Some(63) => anyhow::bail!("GitHub response exceeds the update size limit."),
        _ => anyhow::bail!(
            "GitHub connection failed (curl {}). Check your proxy or connection.",
            response.status
        ),
    }
    let status = std::str::from_utf8(&response.stdout)?.parse()?;
    check_status(status)?;
    copy_limited(fs::File::open(response_body)?, output, maximum)
}

fn check_status(status: u32) -> Result<()> {
    match status {
        200 => Ok(()),
        407 => anyhow::bail!("The proxy requires authentication (HTTP 407)."),
        429 => anyhow::bail!("GitHub is rate limiting requests (HTTP 429). Try again later."),
        other => anyhow::bail!("GitHub returned HTTP {other}."),
    }
}

fn copy_limited(mut input: impl Read, mut output: impl Write, max_bytes: u64) -> Result<()> {
    io::copy(&mut input.by_ref().take(max_bytes), &mut output).context("Read GitHub response")?;
    ensure!(
        input.read(&mut [0])? == 0,
        "GitHub response exceeds the update size limit."
    );
    Ok(())
}

fn release_from(url: &str, maximum: u64, installed: &str) -> Result<Option<Update>> {
    let mut data = Vec::new();
    get(url, maximum, 20, &mut data)?;
    let release = serde_json::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("GitHub returned invalid update information."))?;
    available_update(release, installed)
}

pub(super) fn check() -> Result<Option<Update>> {
    check_for(env!("CARGO_PKG_VERSION"))
}

fn check_for(installed: &str) -> Result<Option<Update>> {
    release_from(MANIFEST_URL, 16 * 1024, installed).or_else(|manifest| {
        release_from(API_URL, 2 * 1024 * 1024, installed).map_err(|api| {
            if format!("{api:#}") == format!("{manifest:#}") {
                api
            } else {
                anyhow::anyhow!("{api:#} Release file: {manifest:#}")
            }
        })
    })
}

fn available_update(release: Release, installed: &str) -> Result<Option<Update>> {
    let tag = release
        .tag_name
        .strip_prefix('v')
        .context("The GitHub release has an unexpected version.")?;
    let newest = version(tag).context("The GitHub release has an unexpected version.")?;
    let installed = version(installed).context("The app has an unexpected version.")?;
    if newest <= installed {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == ASSET)
        .with_context(|| format!("The latest release has no {ASSET}."))?;
    ensure!(
        (1..=DOWNLOAD_LIMIT).contains(&asset.size),
        "The update has an unexpected size."
    );
    let mut digest = [0; 32];
    let checksum = asset
        .digest
        .as_deref()
        .and_then(|value| value.strip_prefix("sha256:"))
        .context("The latest release has no SHA-256 checksum.")?;
    hex::decode_to_slice(checksum, &mut digest).context("Invalid SHA-256 checksum")?;
    Ok(Some(Update {
        version: tag.into(),
        digest,
        size: asset.size,
    }))
}

#[cfg(windows)]
pub(super) fn stage(update: &Update) -> Result<()> {
    let current = env::current_exe()?;
    let directory = current
        .parent()
        .context("The executable folder is unavailable.")?;
    let staging = tempfile::Builder::new()
        .prefix(".sectforge-update-")
        .tempdir_in(directory)
        .context("Can’t write an update to the Sect Forge folder")?;
    let download = staging.path().join(ASSET);
    download_verified(update, &download)?;
    start_installer(&current, &download, std::process::id())?;
    let _ = staging.keep();
    Ok(())
}

#[cfg(windows)]
fn start_installer(current: &Path, download: &Path, pid: u32) -> Result<std::process::Child> {
    powershell()?
        .arg(include_str!("apply_update.ps1"))
        .env("SECTFORGE_UPDATE_OLD", current)
        .env("SECTFORGE_UPDATE_NEW", download)
        .env("SECTFORGE_UPDATE_PID", pid.to_string())
        .spawn()
        .context("Start the update installer")
}

fn download_verified(update: &Update, download: &Path) -> Result<()> {
    let url = format!(
        "https://github.com/{REPOSITORY}/releases/download/v{}/{ASSET}",
        update.version
    );
    get(&url, update.size, 120, fs::File::create(download)?)?;
    verify_download(update, download)
}

fn verify_download(update: &Update, download: &Path) -> Result<()> {
    let mut file = fs::File::open(download)?;
    ensure!(
        file.metadata()?.len() == update.size,
        "The update download is incomplete."
    );
    let mut header = [0; 2];
    file.read_exact(&mut header)?;
    ensure!(
        &header == FILE_MAGIC,
        "The update does not match the expected file type."
    );
    let mut digest = Sha256::new();
    digest.update(header);
    io::copy(&mut file, &mut digest)?;
    ensure!(
        <[u8; 32]>::from(digest.finalize()) == update.digest,
        "The update failed SHA-256 verification."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_metadata_requires_a_newer_canonical_tag_and_a_checksum() -> Result<()> {
        let parse = |tag, digest| Release {
            tag_name: tag,
            assets: vec![Asset {
                name: ASSET.into(),
                size: 10,
                digest,
            }],
        };
        let checksum = format!("sha256:{}", "ff".repeat(32));
        let update = available_update(parse("v0.31.10".into(), Some(checksum)), "0.31.9")?
            .context("Expected newer update")?;
        assert_eq!(update.version, "0.31.10");
        assert_eq!(update.digest, [255; 32]);
        assert!(available_update(parse("v0.31.0".into(), None), "0.31.1")?.is_none());
        assert!(available_update(parse("v0.31.10".into(), None), "0.31.9").is_err());
        assert!(available_update(parse("v0.31.+10".into(), None), "0.31.9").is_err());
        Ok(())
    }

    #[test]
    fn downloads_are_bounded_and_verified() -> Result<()> {
        assert!(copy_limited(b"abcd".as_slice(), io::sink(), 3).is_err());
        let mut bytes = Vec::new();
        let valid = [FILE_MAGIC.as_slice(), b"abcd"].concat();
        copy_limited(valid.as_slice(), &mut bytes, 6)?;
        let file = tempfile::NamedTempFile::new()?;
        fs::write(file.path(), &bytes)?;
        let update = Update {
            version: "0.31.1".into(),
            size: 6,
            digest: Sha256::digest(&bytes).into(),
        };
        verify_download(&update, file.path())?;
        bytes[5] = b'e';
        fs::write(file.path(), &bytes)?;
        assert!(verify_download(&update, file.path()).is_err());
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "downloads the latest public Windows release and replaces a disposable copy"]
    fn public_release_download_and_install() -> Result<()> {
        let update = check_for("0.0.0")?.context("No public release")?;
        let directory = tempfile::Builder::new().prefix("Sect Forge & ").tempdir()?;
        let staging = directory.path().join("staging");
        fs::create_dir(&staging)?;
        let current = directory.path().join("portable.exe");
        fs::write(&current, b"old copy")?;
        let download = staging.join(ASSET);
        download_verified(&update, &download)?;
        let mut installer = start_installer(&current, &download, 0)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while installer.try_wait()?.is_none() {
            if std::time::Instant::now() >= deadline {
                installer.kill()?;
                installer.wait()?;
                anyhow::bail!("Update installer timed out in a temporary folder.");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        verify_download(&update, &current)?;
        assert!(!staging.exists());
        Ok(())
    }
}
