use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use rpfm_lib::files::{Container, pack::Pack};
use serde::{Deserialize, Serialize};

use crate::{
    caab::{Document, Edit},
    config::{Config, Variant},
    game::{self, Row, add, field, raw, set},
};

mod artwork;
#[cfg(test)]
mod tests;
pub use artwork::Design;
#[cfg(feature = "desktop")]
pub(crate) use artwork::{custom_png, decode_png, preview};

const UI_FILES: [&str; 5] = [
    "mon_24.png",
    "mon_64.png",
    "mon_256.png",
    "ui_flag.dds",
    "ui_flag_tassle.dds",
];
const MODELS: &str = "variantmeshes/_variantmodels/flags/all";
const DEFINITIONS: &str = "variantmeshes/variantmeshdefinitions/set_unit_flags";
const SHAPES: [&str; 3] = [
    "3k_main_faction_cao_cao",
    "3k_dlc06_faction_nanman_ahuinan",
    "3k_main_faction_han_empire",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Flag {
    Vanilla(String),
    Expanded(String),
    Alternative(String),
    Reborn(String),
    Design(Design),
    /// Cropped, normalized PNG. Projects remain portable when the source image moves.
    Custom(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Vanilla,
    Expanded,
    Alternative,
    Reborn,
}

impl Source {
    pub(crate) fn workshop(self, paths: &[PathBuf]) -> Option<&Path> {
        let id = match self {
            Self::Reborn => "2991341607",
            Self::Alternative => "1815453709",
            _ => return None,
        };
        paths
            .iter()
            .find(|p| {
                p.parent()
                    .and_then(Path::file_name)
                    .is_some_and(|s| s == id)
            })
            .map(PathBuf::as_path)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Expanded => "190 Expanded",
            Self::Alternative => "Alternative Flags",
            Self::Reborn => "Reborn",
        }
    }

    pub(crate) fn flag(self, folder: String) -> Flag {
        match self {
            Self::Vanilla => Flag::Vanilla(folder),
            Self::Expanded => Flag::Expanded(folder),
            Self::Alternative => Flag::Alternative(folder),
            Self::Reborn => Flag::Reborn(folder),
        }
    }
}

impl Flag {
    pub(crate) fn automatic(config: &Config) -> Option<Self> {
        if config.variant == Variant::Tribe {
            Some(Self::Expanded(config.warlord()?.portrait.clone()))
        } else {
            None
        }
    }

    pub(crate) fn selected(config: &Config) -> Option<Self> {
        config.flag.clone().or_else(|| Self::automatic(config))
    }

    pub(crate) fn source(&self) -> Option<(Source, &str)> {
        Some(match self {
            Self::Vanilla(k) => (Source::Vanilla, k),
            Self::Expanded(k) => (Source::Expanded, k),
            Self::Alternative(k) => (Source::Alternative, k),
            Self::Reborn(k) => (Source::Reborn, k),
            _ => return None,
        })
    }

    pub(crate) fn validate(&self, expanded: bool) -> Result<()> {
        ensure!(
            expanded || !matches!(self, Self::Expanded(_)),
            "This flag requires 190 Expanded."
        );
        if let Some((_, folder)) = self.source() {
            ensure!(
                !folder.is_empty()
                    && folder.len() <= 160
                    && folder
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'\'' | b'-')),
                "Invalid flag folder."
            );
        }
        if let Self::Custom(data) = self {
            artwork::decode_custom(data)?;
        }
        Ok(())
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::Design(d) => d.label().into(),
            Self::Custom(_) => "Imported PNG".into(),
            _ => {
                let (_, folder) = self.source().unwrap();
                if matches!(self, Self::Expanded(_))
                    && let Some(tribe) = crate::config::TRIBES.iter().find(|t| t.portrait == folder)
                {
                    return tribe.name.clone();
                }
                let slug = folder
                    .split_once("_faction_")
                    .map_or(folder, |(_, name)| name);
                let name = match slug {
                    "white_tiger_yan" => "Yan Baihu".into(),
                    "zhai_rong" => "Ze Rong".into(),
                    "lu_bu" => "Lü Bu".into(),
                    _ => crate::portraits::words(slug),
                };
                if folder.starts_with("3k_dlc05_") {
                    format!("{name} · 194")
                } else {
                    name
                }
            }
        }
    }
}

#[cfg(feature = "desktop")]
pub(crate) fn catalog(pack: &Pack, source: Source) -> Vec<Flag> {
    let mut list: Vec<_> = pack
        .files()
        .keys()
        .filter_map(|path| {
            let folder = path
                .strip_prefix("ui/flags/")?
                .strip_suffix("/mon_256.png")?;
            if !UI_FILES.iter().all(|file| {
                pack.file(&format!("ui/flags/{folder}/{file}"), false)
                    .is_some()
            }) {
                return None;
            }
            let flag = source.flag(folder.to_string());
            flag.validate(true).ok()?;
            Some(flag)
        })
        .collect();
    list.sort_by_cached_key(|f| (f.name(), f.source().unwrap().1.to_owned()));
    list
}

pub(crate) fn write(
    game: &Pack,
    expanded: Option<&Pack>,
    output: &mut Pack,
    config: &Config,
    key: &str,
) -> Result<Option<String>> {
    let Some(choice) = Flag::selected(config) else {
        return Ok(None);
    };
    let directory = format!("ui/flags/{key}");
    let (shape, texture) = if let Some((source, folder)) = choice.source() {
        let workshop;
        let pack = match source {
            Source::Vanilla => game,
            Source::Expanded => expanded.context("Select 190 Expanded to use its flags.")?,
            Source::Alternative | Source::Reborn => {
                let paths = game::workshop_packs();
                let path = source.workshop(&paths).with_context(|| {
                    format!(
                        "Install {} faction flags or choose another flag.",
                        source.label()
                    )
                })?;
                workshop = game::open_pack(path)?;
                &workshop
            }
        };
        // Isolate art under our own key. Both Workshop packs also contain unrelated gameplay rows.
        for file in UI_FILES {
            let bytes = raw(pack, &format!("ui/flags/{folder}/{file}"))?;
            add(output, &format!("{directory}/{file}"), &bytes)?;
        }
        if let Some((shape, path)) = battle_texture(game, pack, folder) {
            (shape, raw(pack, &path)?)
        } else {
            // Some cosmetic kingdoms and minor factions supply only campaign art.
            let ui = artwork::decode_png(&raw(pack, &format!("ui/flags/{folder}/mon_256.png"))?)?;
            let emblem = artwork::campaign_emblem(&ui);
            (0, artwork::battle(game, &emblem, config)?)
        }
    } else {
        let emblem = artwork::emblem(&choice, config)?;
        artwork::write_campaign(output, &directory, &emblem, config)?;
        (0, artwork::battle(game, &emblem, config)?)
    };
    write_battle(game, output, key, shape, &texture)?;
    Ok(project_path(config, key))
}

pub(crate) fn project_path(config: &Config, key: &str) -> Option<String> {
    (config.flag.is_some() || config.variant == Variant::Tribe)
        .then(|| format!(r"data\ui\flags\{key}"))
}

fn battle_texture(game: &Pack, pack: &Pack, folder: &str) -> Option<(usize, String)> {
    for name in [folder.to_owned(), format!("3k_{folder}")] {
        let mut candidates = (0..SHAPES.len())
            .map(|shape| (shape, texture_path(shape, &name)))
            .filter(|(_, path)| pack.file(path, false).is_some())
            .peekable();
        let Some(first) = candidates.next() else {
            continue;
        };
        if candidates.peek().is_none() {
            return Some(first);
        }
        // The Han Empire, among others, ships multiple atlases. Match the active mesh.
        let definition = format!("{DEFINITIONS}/set_unit_flag_{folder}.variantmeshdefinition");
        let mesh = raw(pack, &definition)
            .or_else(|_| raw(game, &definition))
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        return candidates
            .find(|(shape, _)| mesh.contains(&format!("flag_shape_{shape}_")))
            .or(Some(first));
    }
    None
}

fn texture_path(shape: usize, name: &str) -> String {
    format!("{MODELS}/weighted/tex/flag_shape_{shape}_{name}_base_colour.dds")
}

fn write_battle(
    game: &Pack,
    output: &mut Pack,
    key: &str,
    shape: usize,
    texture: &[u8],
) -> Result<()> {
    let donor = SHAPES[shape];
    let variant = format!("flag_{donor}");
    let mut row = game::rows(game, "variants")?
        .into_iter()
        .find(|r| field(r, "variant_name") == variant)
        .context("Missing game flag model")?;
    set(&mut row, "variant_name", format!("flag_{key}"));
    set(
        &mut row,
        "variant_filename",
        format!(r"set_unit_flags\set_unit_flag_{key}"),
    );
    game::add_rows_like(
        output,
        "variants",
        key,
        vec![row],
        game,
        "db/variants_tables/data__",
    )?;
    let stem = format!("flag_shape_{shape}_{donor}");
    let mut copy = |path: String| -> Result<()> {
        let data = String::from_utf8(raw(game, &path)?)?;
        ensure!(data.contains(donor), "Unexpected flag reference in {path}");
        add(
            output,
            &path.replace(donor, key),
            data.replace(donor, key).as_bytes(),
        )
    };
    copy(format!(
        "{DEFINITIONS}/set_unit_flag_{donor}.variantmeshdefinition"
    ))?;
    copy(format!("{MODELS}/rigid/{stem}_rigid.wsmodel"))?;
    copy(format!("{MODELS}/weighted/{stem}.wsmodel"))?;
    for material in ["rigid_alpha_off", "weighted4_alpha_on"] {
        for suffix in ["xml", "xml.material"] {
            copy(format!(
                "{MODELS}/weighted/materials/{stem}_{material}.{suffix}"
            ))?;
        }
    }
    add(output, &texture_path(shape, key), texture)
}

pub(crate) fn faction(row: &mut Row, key: &str, path: &str) {
    set(row, "flags_path", path);
    for column in ["battle_flag_path", "battle_flag_path_historical"] {
        set(row, column, format!("flag_{key}"));
    }
}

/// Update only the custom faction's references. Other factions can share the original string.
pub(crate) fn startpos(
    bytes: Vec<u8>,
    key: &str,
    path: Option<&str>,
    world: bool,
) -> Result<Vec<u8>> {
    let Some(path) = path else { return Ok(bytes) };
    let doc = Document::read(&bytes)?;
    let mut edit = Edit::new(&doc);
    let flag = doc
        .group("FACTION_INFOS", 0, key)?
        .get(5)
        .context("Missing faction flag")?;
    ensure!(doc.text(flag).is_some(), "Unexpected faction flag field");
    edit.replace_text(flag, path);
    if world {
        edit.replace_text(world_flag(&doc, key)?, path);
    }
    edit.finish()
}

fn world_flag<'a>(world: &'a Document, key: &str) -> Result<&'a crate::caab::Node> {
    let faction = world.record("FACTION", 1, key)?;
    world
        .one(faction, "FACTION_FLAG_AND_COLOURS")?
        .fields()
        .first()
        .context("Missing in-campaign flag")
}

pub(crate) fn verify(front: &Document, world: &Document, key: &str, path: &str) -> Result<()> {
    for doc in [front, world] {
        ensure!(
            doc.group("FACTION_INFOS", 0, key)?
                .get(5)
                .and_then(|f| doc.text(f))
                == Some(path),
            "Incorrect campaign roster flag"
        );
    }
    ensure!(
        world.text(world_flag(world, key)?) == Some(path),
        "Incorrect campaign map flag"
    );
    Ok(())
}
