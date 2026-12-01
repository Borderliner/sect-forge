//! The mods enabled in the game's launcher, applied to the game data the way the game
//! applies them, so Sect Forge sees the same skills, abilities, traits, items and text.
//!
//! Database tables follow the game's rules: every table file from the base game and the
//! enabled mods is read in file-name order and the first copy of a row wins, while a file
//! with the same name in a higher-priority mod replaces the lower one outright. Text uses
//! the same rules. Art, maps and campaign starts are left alone.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use rpfm_lib::files::{Container, RFileDecoded, pack::Pack};
use serde::Deserialize;

use super::{Row, add, add_loc, add_rows_like, decoded, localization, open_pack};

/// A note inside the merged game data listing the mod packs already applied to it.
pub(crate) const MERGED: &str = "sectforge/merged_mods.txt";
/// Trait and equipment definitions; mods may replace the whole file.
const CEO_DATA: &str = super::ceo::CEO_DATA;

#[derive(Deserialize)]
struct LauncherMod {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    order: i64,
    #[serde(default)]
    packfile: String,
}

/// The launcher's mod lists beside a game install: in the Wine or CrossOver prefix that
/// holds the game, or in the Windows user's roaming app data.
fn launcher_files(game: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(drive) = game
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))
    {
        for user in std::fs::read_dir(drive.join("users")).into_iter().flatten().flatten() {
            folders.push(user.path().join("AppData/Roaming/The Creative Assembly/Launcher"));
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        folders.push(PathBuf::from(roaming).join("The Creative Assembly/Launcher"));
    }
    let mut files: Vec<PathBuf> = folders
        .into_iter()
        .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("moddata.dat"))
        })
        .collect();
    files.sort();
    files
}

/// Enabled mod packs in launcher order: the first has the highest priority.
pub fn enabled_mods(game: &Path) -> Vec<PathBuf> {
    let Some(file) = launcher_files(game).pop() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read(&file) else {
        return Vec::new();
    };
    let Ok(mut mods) = serde_json::from_slice::<Vec<LauncherMod>>(&text) else {
        return Vec::new();
    };
    mods.retain(|entry| entry.active && !entry.packfile.is_empty());
    mods.sort_by_key(|entry| entry.order);
    let mut seen = BTreeSet::new();
    mods.into_iter()
        .map(|entry| super::resolve_pack_path(Path::new(&entry.packfile)))
        .filter(|path| path.is_file() && seen.insert(path.clone()))
        .collect()
}

/// Whether `overlay` is one of the mods already merged into `base`, so it is not applied
/// a second time on top.
pub(crate) fn already_merged(base: &Pack, overlay: &Pack) -> bool {
    let Ok(bytes) = super::raw(base, MERGED) else {
        return false;
    };
    let overlay = Path::new(overlay.disk_file_path());
    String::from_utf8_lossy(&bytes)
        .lines()
        .any(|merged| same_pack(Path::new(merged), overlay))
}

fn same_pack(a: &Path, b: &Path) -> bool {
    let tail = |path: &Path| {
        let mut parts = path.components().rev().take(2).collect::<Vec<_>>();
        parts.reverse();
        parts
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };
    a == b || tail(a) == tail(b)
}

/// One source of a file: its pack's priority (lower wins; the base game is last) and pack.
struct Source<'a> {
    priority: usize,
    pack: &'a Pack,
}

/// Applies the enabled mods to the merged base game. Returns the mods applied.
pub(super) fn apply(
    base: &mut Pack,
    local_en: &Path,
    mods: &[PathBuf],
    report: &dyn Fn(String),
) -> Result<Vec<PathBuf>> {
    let mut packs = Vec::new();
    let mut applied = Vec::new();
    for (index, path) in mods.iter().enumerate() {
        let name = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        report(format!("Reading mods ({}/{}): {name}", index + 1, mods.len()));
        match open_pack(path) {
            Ok(pack) => {
                packs.push(pack);
                applied.push(path.clone());
            }
            Err(error) => eprintln!("Skip mod {}: {error:#}", path.display()),
        }
    }
    if packs.is_empty() {
        return Ok(applied);
    }
    report(format!("Applying {} mods to the game data", packs.len()));
    apply_tables(base, &packs)?;
    report("Applying mod text".into());
    apply_text(base, local_en, &packs)?;
    // A mod may replace the trait and equipment definitions; the first mod holding it wins.
    if let Some(pack) = packs.iter().find(|pack| pack.file(CEO_DATA, false).is_some()) {
        let bytes = super::raw(pack, CEO_DATA)?;
        add(base, CEO_DATA, &bytes)?;
    }
    let list = applied
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    add(base, MERGED, list.as_bytes())?;
    Ok(applied)
}

/// The winning copy of each file under `prefix`, by name: a higher-priority pack's file
/// replaces a lower one with the same name.
fn winners<'a>(
    base: &'a Pack,
    mods: &'a [Pack],
    prefix: &str,
    keep: impl Fn(&str) -> bool,
) -> BTreeMap<String, Source<'a>> {
    let mut files = BTreeMap::new();
    let sources = mods
        .iter()
        .enumerate()
        .chain(std::iter::once((mods.len(), base)));
    for (priority, pack) in sources {
        for path in pack.files().keys() {
            if path.starts_with(prefix) && keep(path) {
                files
                    .entry(path.clone())
                    .or_insert(Source { priority, pack });
            }
        }
    }
    files
}

fn apply_tables(base: &mut Pack, mods: &[Pack]) -> Result<()> {
    let tables: BTreeSet<String> = mods
        .iter()
        .flat_map(|pack| pack.files().keys())
        .filter_map(|path| {
            let rest = path.strip_prefix("db/")?;
            let (table, _) = rest.split_once('/')?;
            Some(table.trim_end_matches("_tables").to_owned())
        })
        .collect();
    let mut resolved = Vec::new();
    for table in tables {
        let prefix = format!("db/{table}_tables/");
        let files = winners(base, mods, &prefix, |_| true);
        if !files.iter().any(|(_, source)| source.priority < mods.len()) {
            continue;
        }
        // The game reads table files in name order; the first copy of a row wins.
        let mut rows: Vec<Row> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut template: Option<(&Pack, String)> = None;
        for (path, source) in &files {
            let Ok(RFileDecoded::DB(db)) = decoded(source.pack, path) else {
                continue;
            };
            let fields = db.definition().fields_processed();
            let keys: Vec<&str> = fields
                .iter()
                .filter(|field| field.is_key(None))
                .map(|field| field.name())
                .collect();
            for record in super::rows_at(source.pack, path)? {
                let id = if keys.is_empty() {
                    serde_json::to_string(&record)?
                } else {
                    keys.iter()
                        .map(|key| record.get(*key).map(ToString::to_string).unwrap_or_default())
                        .collect::<Vec<_>>()
                        .join("\u{1f}")
                };
                if seen.insert(id) {
                    rows.push(record);
                }
            }
            // Write with the base game's table version where it has one.
            if template.is_none() || source.priority == mods.len() {
                template = Some((source.pack, path.clone()));
            }
        }
        let Some((pack, path)) = template else {
            continue;
        };
        let mut scratch = super::new_pack("resolved");
        add_rows_like(&mut scratch, &table, "data__", rows, pack, &path)
            .with_context(|| format!("Apply mods to {table}"))?;
        resolved.push((prefix, scratch));
    }
    for (prefix, scratch) in resolved {
        let stale: Vec<String> = base
            .files()
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect();
        for path in stale {
            base.remove(&rpfm_lib::files::ContainerPath::File(path));
        }
        for file in scratch.files().values() {
            base.insert(file.clone())?;
        }
    }
    Ok(())
}

/// Text from mods, resolved like tables and written into the base game's text file for
/// each entry's table, so every lookup sees it.
fn apply_text(base: &mut Pack, local_en: &Path, mods: &[Pack]) -> Result<()> {
    let english = open_pack(local_en).ok();
    // The base game's text files by table, e.g. text/db/unit_abilities__.loc.
    let mut targets: Vec<(String, String)> = base
        .files()
        .keys()
        .chain(english.iter().flat_map(|pack| pack.files().keys()))
        .filter_map(|path| {
            let table = path.strip_prefix("text/db/")?.strip_suffix("__.loc")?;
            Some((table.to_owned(), path.clone()))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    // Longest table names first, so a key matches its most specific table.
    targets.sort_by_key(|(table, _)| std::cmp::Reverse(table.len()));
    let text = |pack: &Pack, path: &str| localization(pack, path).unwrap_or_default();
    let files = winners(base, mods, "", |path| path.ends_with(".loc"));
    let mut entries = BTreeMap::<String, (String, String)>::new();
    for (path, source) in files.iter().filter(|(_, s)| s.priority < mods.len()) {
        for (key, value) in text(source.pack, path) {
            // The first file by name wins, as with tables.
            entries.entry(key).or_insert((path.clone(), value));
        }
    }
    // Per base game text file: each change, and whether that file sorts before the mod's.
    let mut overrides = BTreeMap::<String, Vec<(String, String, bool)>>::new();
    for (key, (path, value)) in entries {
        let Some((_, target)) = targets
            .iter()
            .find(|(table, _)| key.starts_with(&format!("{table}_")))
        else {
            continue;
        };
        let base_first = target < &path;
        overrides
            .entry(target.clone())
            .or_default()
            .push((key, value, base_first));
    }
    for (target, changes) in overrides {
        let mut merged = if base.file(&target, false).is_some() {
            text(base, &target)
        } else {
            english
                .as_ref()
                .map(|pack| text(pack, &target))
                .unwrap_or_default()
        };
        for (key, value, base_first) in changes {
            // A base game file that sorts first keeps its own text for keys it has.
            if base_first && merged.contains_key(&key) {
                continue;
            }
            merged.insert(key, value);
        }
        add_loc(base, &target, merged)?;
    }
    Ok(())
}
