use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

use super::{Localization, field};
use crate::{relationships::display_key, unlocks::Sources};

#[derive(Clone)]
pub(crate) struct Recruit {
    pub name: String,
    pub subtype: String,
    pub male: bool,
    pub birth_year: Option<u32>,
}

pub(crate) type RecruitCatalog = BTreeMap<String, Recruit>;

pub(crate) const CAMPAIGN_ADULT_AGE: u32 = 16;
pub(crate) const EARLY_RECRUIT_AGE: u32 = 18;

pub(crate) fn catalog(sources: &Sources, loc: &Localization) -> Result<RecruitCatalog> {
    let mut modes = BTreeMap::<String, BTreeSet<String>>::new();
    for row in sources.effective(
        "character_generation_template_game_mode_details",
        &["character_generation_template", "game_mode"],
    )? {
        modes
            .entry(field(&row, "character_generation_template").into())
            .or_default()
            .insert(field(&row, "game_mode").into());
    }
    let ages: BTreeMap<_, _> = sources
        .effective("character_generation_spawn_age_ranges", &["key"])?
        .into_iter()
        .filter(|r| r["has_valid_birth_year"].as_bool() == Some(true))
        .filter_map(|r| {
            Some((
                field(&r, "key").to_owned(),
                u32::try_from(r["birth_year"].as_i64()?).ok()?,
            ))
        })
        .collect();
    let mut recruits = BTreeMap::new();
    for row in sources.effective("character_generation_templates", &["key"])? {
        let key = field(&row, "key");
        let subtype = field(&row, "subtype");
        // Both generated starts need usable mode data; an empty mode is the game's shared row.
        if !subtype.starts_with("3k_general_")
            || !subtype
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || key.contains("placeholder")
            || !(key.contains("_historical_") || row["unique"].as_bool() == Some(true))
            || !modes.get(key).is_some_and(|m| {
                m.contains("") || (m.contains("romance") && m.contains("historical"))
            })
        {
            continue;
        }
        let name = ["family_name", "forename"]
            .iter()
            .filter_map(|field| row[*field].as_i64().filter(|id| *id != 0))
            .filter_map(|id| loc.get(&format!("names_name_{id}")))
            .filter(|s| !s.trim().is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        recruits.insert(
            key.to_owned(),
            Recruit {
                name: if name.is_empty() {
                    display_key(key)
                } else {
                    name
                },
                subtype: subtype.to_owned(),
                male: row["is_male"].as_bool() == Some(true),
                birth_year: ages.get(field(&row, "spawn_age_range")).copied(),
            },
        );
    }
    Ok(recruits)
}
