use anyhow::{Context, Result, ensure};
use rpfm_lib::files::pack::Pack;

use super::CLASS_TABLE;
use crate::{
    caab::Edit,
    config::{Config, Officer},
    game::{
        Localization, add_rows, field,
        historical_officers::{CAMPAIGN_ADULT_AGE, EARLY_RECRUIT_AGE},
        rows, set,
    },
    startpos::Mode,
    trom,
};

pub(super) fn bring_historical_recruits_of_age(
    bytes: Vec<u8>,
    config: &Config,
    faction: &str,
) -> Result<Vec<u8>> {
    if !config.adult_historical_recruits || config.historical_officers.is_empty() {
        return Ok(bytes);
    }

    let (frontend, world) = trom::campaign_documents(&bytes)?;
    let founder = world.record("PERSISTENT_CHARACTER", 10, &format!("{faction}_leader"))?;
    // The founder's birthday uses the opening campaign season and day.
    let opening = founder.fields()[7].fields();
    let season = world.id(&opening[1])?;
    let day = world.id(&opening[2])?;
    let family_members = world.find(&world.root, "FAMILY_MEMBER");
    let mut edit = Edit::new(&world);
    let mut changed = false;
    for character in world.find(&world.root, "PERSISTENT_CHARACTER") {
        let fields = character.fields();
        if !fields
            .get(10)
            .and_then(|n| world.text(n))
            .is_some_and(|key| config.historical_officers.contains(key))
            || !fields.iter().any(|n| world.name(n) == "ACTIVE_CHARACTER")
        {
            continue;
        }
        let birth = fields[7].fields();
        let date = (
            world.id(&birth[0])?,
            world.id(&birth[1])?,
            world.id(&birth[2])?,
        );
        if date > (190 - CAMPAIGN_ADULT_AGE, season, day) {
            edit.replace_int(&birth[0], 190 - EARLY_RECRUIT_AGE);
            edit.replace_int(&birth[1], season);
            edit.replace_int(&birth[2], day);
            let id = world.id(&fields[0])?;
            if let Some(member) = family_members
                .iter()
                .find(|member| world.number(&member.fields()[1]) == Some(id))
            {
                let fields = member.fields();
                // The family record stores adulthood separately from the character's birth date.
                // Its child list is variable-length, so anchor the flag to the last DATE.
                let date = fields
                    .iter()
                    .rposition(|node| world.name(node) == "DATE")
                    .context("Missing historical recruit's family dates")?;
                let adult = fields.get(date + 2).context("Missing adulthood flag")?;
                ensure!(
                    matches!(world.raw(adult), [0x12] | [0x13]),
                    "Invalid historical recruit adulthood flag"
                );
                edit.replace(adult, vec![0x12]);
            }
            changed = true;
        }
    }
    if changed {
        trom::finish_campaign(Edit::new(&frontend), edit)
    } else {
        Ok(bytes)
    }
}

pub(super) fn write(
    retail: &Pack,
    template: &Pack,
    pack: &mut Pack,
    loc: &mut Localization,
    config: &Config,
    faction: &str,
    artwork: &std::collections::BTreeMap<String, crate::portraits::FounderArt>,
) -> Result<()> {
    if config.officers.is_empty() {
        return Ok(());
    }
    let officer_templates = "character_generation_templates";
    let generation = rows(retail, officer_templates)?;
    let modes = rows(retail, CLASS_TABLE)?;
    let base_names = rows(template, "names")?;
    let given = base_names
        .iter()
        .find(|row| row["id"].as_i64() == Some(1900000001) || field(row, "id") == "1900000001")
        .context("Missing given name template")?;
    let family = base_names
        .iter()
        .find(|row| row["id"].as_i64() == Some(1900000002) || field(row, "id") == "1900000002")
        .context("Missing family name template")?;
    let mut new_names = Vec::new();
    let mut new_templates = Vec::new();
    let mut ages = Vec::new();
    let mut new_modes = Vec::new();
    for (index, officer) in config.officers.iter().enumerate() {
        let key = Officer::key(faction, index);
        let element = officer.subtype.trim_start_matches("3k_general_");
        let male = format!("3k_main_template_generic_{element}_minister_normal_m_hero");
        let female = format!("3k_main_template_generic_{element}_minister_normal_f_hero");
        let donor = generation
            .iter()
            .find(|row| officer.female && field(row, "key") == female)
            .or_else(|| generation.iter().find(|row| field(row, "key") == male))
            .with_context(|| format!("Missing generic officer for {element}"))?;
        let given_id = 1_900_000_200 + 2 * index as u32;
        for (offset, (base, value)) in [(given, &officer.forename), (family, &officer.surname)]
            .into_iter()
            .enumerate()
        {
            let id = given_id + offset as u32;
            let mut row = base.clone();
            set(&mut row, "id", id);
            set(&mut row, "name", value.as_str());
            new_names.push(row);
            loc.insert(format!("names_name_{id}"), value.clone());
        }
        let mut row = donor.clone();
        set(&mut row, "key", key.as_str());
        set(&mut row, "forename", given_id);
        set(&mut row, "family_name", given_id + 1);
        set(&mut row, "clan_name", serde_json::Value::Null);
        set(&mut row, "other_name", serde_json::Value::Null);
        set(&mut row, "weight", 0);
        set(&mut row, "is_male", !officer.female);
        set(&mut row, "unique", officer.legendary);
        if let Some(art) = artwork.get(&key) {
            set(&mut row, "art_set_override", art.key.as_str());
        } else if officer.female && field(donor, "key") == male {
            let fallback = if element == "wood" {
                "3k_main_art_set_historical_zheng_jiang_general"
            } else {
                "3k_main_art_set_historical_lady_sun_general"
            };
            // The game has no generic female Wood or Fire minister template.
            if element == "wood" || element == "fire" {
                set(&mut row, "art_set_override", fallback);
            }
        }
        set(&mut row, "can_be_born", false);
        if let Some(age) = officer.age {
            set(&mut row, "spawn_age_range", key.as_str());
            ages.push(super::row! {
                "key": key, "has_valid_birth_year": true, "birth_year": 190 - i32::from(age),
                "min_age_for_birth_year": 0, "max_age_for_birth_year": 1000,
                "min_random_age": age, "max_random_age": age, "min_spawn_year": 190,
                "max_spawn_year": 190, "min_spawn_year_round": 0, "max_spawn_year_round": 999
            });
        }
        if officer.female && field(donor, "key") == male {
            let voice = if element == "wood" {
                "vo_actor_group_hero_Zheng_Jiang"
            } else {
                "vo_actor_group_hero_Lady_Sun"
            };
            set(&mut row, "voiceover_actor", voice);
        }
        new_templates.push(row);
        for mode in Mode::ALL {
            let mut row = modes
                .iter()
                .find(|row| {
                    field(row, "character_generation_template") == field(donor, "key")
                        && field(row, "game_mode") == mode.key()
                })
                .with_context(|| format!("Missing {} officer template for {element}", mode.key()))?
                .clone();
            set(&mut row, "character_generation_template", key.as_str());
            let rank = officer.starting_rank.unwrap_or(1) - 1;
            set(&mut row, "min_rank", rank);
            set(&mut row, "max_rank", rank);
            super::skill_trees::assign(&mut row, &key, &officer.character, mode);
            if officer.legendary || !officer.attributes.is_empty() {
                super::set_character_attributes(
                    retail,
                    pack,
                    &mut row,
                    &key,
                    element,
                    officer.legendary,
                    &officer.attributes,
                )?;
            }
            new_modes.push(row);
        }
    }
    let suffix = format!("{faction}_officers");
    add_rows(pack, "character_generation_spawn_age_ranges", &suffix, ages)?;
    add_rows(pack, "names", &suffix, new_names)?;
    add_rows(pack, officer_templates, &suffix, new_templates)?;
    add_rows(pack, CLASS_TABLE, &suffix, new_modes)
}
