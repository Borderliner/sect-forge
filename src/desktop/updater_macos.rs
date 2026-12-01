//! macOS updates. Upstream releases only ship a Windows executable, so a Mac build
//! updates itself from source: it merges the newest release tag into the local clone it
//! was built from, rebuilds with `macos/build-app.sh`, and reinstalls the app bundle.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
};

use anyhow::{Context, Result, bail, ensure};

#[derive(Clone)]
pub(super) struct Update {
    pub version: String,
}

pub(super) enum Status {
    Checking,
    Current,
    Available(Arc<Update>),
    Downloading,
    Ready,
    Error(String),
}

pub(super) const RELEASES_URL: &str = "https://github.com/Borderliner/sect-forge/releases/latest";
const REMOTE: &str = "https://github.com/Borderliner/sect-forge";

/// The clone this app was built from.
fn source() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Apps opened from Finder get a minimal PATH, so name the usual tool locations.
fn search_path() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    format!(
        "/opt/homebrew/opt/rustup/bin:{home}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    )
}

fn run(program: &str, args: &[&str]) -> Result<Output> {
    Command::new(program)
        .args(args)
        .current_dir(source())
        .env("PATH", search_path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .with_context(|| format!("Couldn’t run {program}."))
}

fn git(args: &[&str]) -> Result<String> {
    let output = run("git", args)?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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

/// The newest `vX.Y.Z` tag in `git ls-remote --tags` output.
fn newest_tag(listing: &str) -> Option<([u64; 3], String)> {
    listing
        .lines()
        .filter_map(|line| line.split('\t').nth(1)?.strip_prefix("refs/tags/v"))
        .filter_map(|tag| Some((version(tag)?, tag.to_owned())))
        .max()
}

pub(super) fn check() -> Result<Option<Update>> {
    check_for(env!("CARGO_PKG_VERSION"))
}

fn check_for(installed: &str) -> Result<Option<Update>> {
    ensure!(
        source().join(".git").exists(),
        "Sect Forge’s source folder {} is missing.",
        source().display()
    );
    let listing = git(&["ls-remote", "--tags", "--refs", REMOTE])
        .context("Couldn’t reach GitHub. Check your connection.")?;
    let (newest, tag) = newest_tag(&listing).context("GitHub lists no Sect Forge releases.")?;
    let installed = version(installed).context("The app has an unexpected version.")?;
    Ok((newest > installed).then_some(Update { version: tag }))
}

/// Merges the release into the source clone, rebuilds, and reinstalls the app.
pub(super) fn stage(update: &Update) -> Result<()> {
    let tag = format!("v{}", update.version);
    ensure!(
        git(&["status", "--porcelain"])?.trim().is_empty(),
        "{} has uncommitted changes. Commit or stash them, then try again.",
        source().display()
    );
    let previous = git(&["rev-parse", "HEAD"])?.trim().to_owned();
    git(&[
        "fetch",
        "--quiet",
        REMOTE,
        &format!("refs/tags/{tag}:refs/tags/{tag}"),
    ])
    .context("Couldn’t download the update from GitHub.")?;
    if let Err(error) = git(&["merge", "--no-edit", "--quiet", &tag]) {
        let _ = git(&["merge", "--abort"]);
        bail!(
            "The {tag} release conflicts with the macOS changes in {}. Merge it by hand. ({error:#})",
            source().display()
        );
    }
    let build = run("/bin/sh", &["macos/build-app.sh"])?;
    if !build.status.success() {
        // The tree was clean before the merge, so returning to it loses nothing.
        let _ = git(&["reset", "--hard", "--quiet", &previous]);
        let log = String::from_utf8_lossy(&build.stderr);
        let tail: Vec<_> = log.lines().rev().take(6).collect();
        bail!(
            "Building {tag} failed, so the installed app is unchanged:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    Ok(())
}

/// The installed app bundle, when running from one.
fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_owned())
}

/// Reopens the app once this process has exited.
pub(super) fn relaunch() -> Result<()> {
    let bundle = bundle().context("Sect Forge isn’t running from an app bundle.")?;
    Command::new("/bin/sh")
        .args([
            "-c",
            r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; open "$2""#,
            "relaunch",
            &std::process::id().to_string(),
        ])
        .arg(&bundle)
        .spawn()
        .context("Couldn’t restart Sect Forge.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_newest_canonical_release_tag() {
        let listing = "a\trefs/tags/v0.9.0\nb\trefs/tags/v0.35.1\nc\trefs/tags/v0.35.10\n\
                       d\trefs/tags/v0.36.0-beta\ne\trefs/tags/latest\n";
        assert_eq!(
            newest_tag(listing),
            Some(([0, 35, 10], "0.35.10".to_owned()))
        );
        assert_eq!(newest_tag(""), None);
    }

    #[test]
    #[ignore = "contacts GitHub"]
    fn finds_public_releases() -> Result<()> {
        assert!(check_for("0.0.0")?.is_some());
        assert!(check_for("999.0.0")?.is_none());
        Ok(())
    }
}
