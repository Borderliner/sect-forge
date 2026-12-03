use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use rpfm_lib::files::pack::Pack;

use super::CLASS_TABLE;
use crate::{
    caab::Edit,
    config::{Config, Officer},
    game::{
        Localization, Row, add_rows, add_rows_like, db_path, field,
        historical_officers::{CAMPAIGN_ADULT_AGE, EARLY_RECRUIT_AGE},
        rows, set,
        units::RETINUE_SLOTS,
    },
    startpos::Mode,
    trom,
    unlocks::Sources,
};

const RETINUES: &str = "retinues";
const INITIAL_UNITS: &str = "retinue_slot_initial_units";

/// The campaign's retinue tables, read once when an officer brings chosen units.
struct RetinueData {
    templates: BTreeMap<String, String>,
    general_units: BTreeMap<String, Vec<Row>>,
    units: BTreeSet<String>,
}

impl RetinueData {
    fn read(sources: &Sources<'_>) -> Result<Self> {
        let templates = sources
            .effective(RETINUES, &["key"])?
            .into_iter()
            .map(|row| {
                (
                    field(&row, "key").to_owned(),
                    field(&row, "template").to_owned(),
                )
            })
            .collect();
        let mut general_units: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for row in sources.effective(INITIAL_UNITS, &["retinue", "slot_index", "campaign"])? {
            if row.get("slot_index").and_then(|v| v.as_i64()) == Some(0) {
                general_units
                    .entry(field(&row, "retinue").to_owned())
                    .or_default()
                    .push(row);
            }
        }
        let units = sources
            .effective("main_units", &["unit"])?
            .iter()
            .map(|row| field(row, "unit").to_owned())
            .collect();
        Ok(Self {
            templates,
            general_units,
            units,
        })
    }

    /// A retinue like `donor` that brings `units` in its unit slots. The general's own
    /// unit in slot 0 stays the donor's.
    fn custom(
        &self,
        donor: &str,
        key: &str,
        officer: &Officer,
        retinues: &mut Vec<Row>,
        initial: &mut Vec<Row>,
    ) -> Result<()> {
        let template = self
            .templates
            .get(donor)
            .with_context(|| format!("Missing retinue {donor}"))?;
        retinues.push(super::row! { "key": key, "template": template });
        let general = self
            .general_units
            .get(donor)
            .with_context(|| format!("Missing the general's unit in retinue {donor}"))?;
        for row in general {
            let mut row = row.clone();
            set(&mut row, "retinue", key);
            initial.push(row);
        }
        for (slot, unit) in officer.retinue.iter().enumerate() {
            initial.push(super::row! {
                "initial_unit_record": unit, "retinue": key,
                "slot_index": slot + 1, "campaign": ""
            });
        }
        Ok(())
    }
}

/// The founder's chosen units in their retinue slots, each placed on the node of the
/// slot's upgrade tree that recruits it. Units with no node keep an empty node.
pub(super) fn founder_retinue(
    sources: &Sources<'_>,
    founder: &Officer,
    retinue: &str,
) -> Result<Option<Vec<trom::RetinueSlot>>> {
    if founder.retinue.is_empty() {
        return Ok(None);
    }
    ensure!(
        founder.retinue.len() <= RETINUE_SLOTS,
        "The founder can bring at most {RETINUE_SLOTS} units."
    );
    let units: BTreeSet<String> = sources
        .effective("main_units", &["unit"])?
        .iter()
        .map(|row| field(row, "unit").to_owned())
        .collect();
    if let Some(unit) = founder.retinue.iter().find(|unit| !units.contains(*unit)) {
        anyhow::bail!(
            "The founder's retinue unit {unit} is unavailable in the selected campaign. Remove it under Military or switch campaign compatibility."
        );
    }
    let template = sources
        .effective(RETINUES, &["key"])?
        .into_iter()
        .find(|row| field(row, "key") == retinue)
        .map(|row| field(&row, "template").to_owned())
        .with_context(|| format!("Missing the founder's retinue {retinue}"))?;
    let trees: BTreeMap<i64, String> = sources
        .effective(
            "retinue_template_slots",
            &["retinue_template", "slot_index"],
        )?
        .into_iter()
        .filter(|row| field(row, "retinue_template") == template)
        .map(|row| {
            (
                row.get("slot_index").and_then(|v| v.as_i64()).unwrap_or(-1),
                field(&row, "upgrade_tree").to_owned(),
            )
        })
        .collect();
    let mut subtrees: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in sources.effective(
        "retinue_slot_upgrade_tree_to_subtree_junctions",
        &["tree", "subtree"],
    )? {
        subtrees
            .entry(field(&row, "tree").to_owned())
            .or_default()
            .push(field(&row, "subtree").to_owned());
    }
    let mut nodes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in sources.effective(
        "retinue_slot_upgrade_subtree_to_node_junctions",
        &["subtree", "node"],
    )? {
        nodes
            .entry(field(&row, "subtree").to_owned())
            .or_default()
            .push(field(&row, "node").to_owned());
    }
    let node_units: BTreeMap<String, String> = sources
        .effective("retinue_slot_upgrade_nodes", &["key"])?
        .into_iter()
        .map(|row| {
            (
                field(&row, "key").to_owned(),
                field(&row, "unit").to_owned(),
            )
        })
        .collect();
    let fallback_tree = trees
        .values()
        .find(|tree| !tree.is_empty())
        .cloned()
        .unwrap_or_default();
    founder
        .retinue
        .iter()
        .enumerate()
        .map(|(index, unit)| {
            let tree = trees
                .get(&(index as i64 + 1))
                .filter(|tree| !tree.is_empty())
                .unwrap_or(&fallback_tree)
                .clone();
            let candidates = subtrees.get(&tree).map(Vec::as_slice).unwrap_or_default();
            let found = candidates.iter().find_map(|subtree| {
                nodes.get(subtree)?.iter().find_map(|node| {
                    (node_units.get(node) == Some(unit)).then(|| (subtree.clone(), node.clone()))
                })
            });
            let (subtree, node) = found.unwrap_or_else(|| {
                (
                    candidates.first().cloned().unwrap_or_default(),
                    "node_empty".to_owned(),
                )
            });
            Ok(trom::RetinueSlot {
                unit: unit.clone(),
                tree,
                node,
                subtree,
            })
        })
        .collect::<Result<_>>()
        .map(Some)
}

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
    campaign: &[&Pack],
) -> Result<()> {
    if config.officers.is_empty() {
        return Ok(());
    }
    let retinue_data = config
        .officers
        .iter()
        .any(|officer| !officer.retinue.is_empty())
        .then(|| RetinueData::read(&Sources::new(retail, campaign.iter().copied())))
        .transpose()?;
    if let Some(data) = &retinue_data {
        for officer in &config.officers {
            ensure!(
                officer.retinue.len() <= RETINUE_SLOTS,
                "{} can bring at most {RETINUE_SLOTS} units.",
                officer.name()
            );
            if let Some(unit) = officer
                .retinue
                .iter()
                .find(|unit| !data.units.contains(*unit))
            {
                anyhow::bail!(
                    "{}'s retinue unit {unit} is unavailable in the selected campaign. Remove it under Military or switch campaign compatibility.",
                    officer.name()
                );
            }
        }
    }
    let mut new_retinues = Vec::new();
    let mut initial_units = Vec::new();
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
            if let Some(data) = retinue_data
                .as_ref()
                .filter(|_| !officer.retinue.is_empty())
            {
                let retinue = format!("{key}_{}_retinue", mode.key());
                data.custom(
                    field(&row, "retinue"),
                    &retinue,
                    officer,
                    &mut new_retinues,
                    &mut initial_units,
                )?;
                set(&mut row, "retinue", retinue.as_str());
            }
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
    add_rows(pack, CLASS_TABLE, &suffix, new_modes)?;
    // Match the game's table versions; the shared schema also lists later ones.
    for (table, rows) in [(RETINUES, new_retinues), (INITIAL_UNITS, initial_units)] {
        add_rows_like(
            pack,
            table,
            &suffix,
            rows,
            retail,
            &db_path(table, "data__"),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::{Context, Result};

    use crate::{
        config::{CharacterBuild, Config, Officer},
        game::{self, Game, field, rows_at},
    };

    #[test]
    #[ignore = "requires installed Three Kingdoms and 190 Expanded packs"]
    fn officers_bring_their_chosen_retinue() -> Result<()> {
        const MILITIA: &str = "3k_main_unit_wood_ji_militia";
        const ARCHERS: &str = "3k_main_unit_water_archers";
        let game = Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let sample: Config = serde_json::from_str(include_str!("../../configs/white_lotus.json"))?;
        for expanded in [false, true] {
            let output = tempfile::tempdir()?;
            let mut config = Config {
                expanded_compat: expanded,
                officers: vec![
                    Officer {
                        forename: "Qing".into(),
                        surname: "He".into(),
                        title: String::new(),
                        character: CharacterBuild {
                            subtype: "3k_general_water".into(),
                            retinue: vec![ARCHERS.into(), ARCHERS.into(), MILITIA.into()],
                            ..CharacterBuild::default()
                        },
                        legendary: false,
                        attributes: Default::default(),
                        female: true,
                        age: Some(24),
                        starting_rank: None,
                    },
                    Officer {
                        forename: "Ming".into(),
                        surname: "Zhou".into(),
                        title: String::new(),
                        character: CharacterBuild::default(),
                        legendary: false,
                        attributes: Default::default(),
                        female: false,
                        age: Some(30),
                        starting_rank: None,
                    },
                ],
                ..sample.clone()
            };
            if expanded {
                config.start_region = "ironic_region_lelang_capital".into();
            }
            let key = config.key();
            let path = crate::export::build(&game, config, output.path(), |_| {})?;
            let pack = game::open_pack(&path)?;
            let table = |name: &str| -> Result<Vec<game::Row>> {
                let prefix = format!("db/{name}_tables/");
                let mut all = Vec::new();
                for path in pack.files().keys().filter(|path| path.starts_with(&prefix)) {
                    all.extend(rows_at(&pack, path)?);
                }
                anyhow::ensure!(!all.is_empty(), "Missing {name}");
                Ok(all)
            };
            let first = Officer::key(&key, 0);
            let modes = table(super::super::CLASS_TABLE)?;
            for mode in ["romance", "historical"] {
                let retinue = format!("{first}_{mode}_retinue");
                let row = modes
                    .iter()
                    .find(|row| {
                        field(row, "character_generation_template") == first
                            && field(row, "game_mode") == mode
                    })
                    .context("Officer mode row")?;
                assert_eq!(field(row, "retinue"), retinue);
                let mut units: Vec<_> = table(super::INITIAL_UNITS)?
                    .into_iter()
                    .filter(|row| field(row, "retinue") == retinue)
                    .map(|row| {
                        (
                            row["slot_index"].as_i64().unwrap(),
                            field(&row, "initial_unit_record").to_owned(),
                        )
                    })
                    .collect();
                units.sort();
                eprintln!("{expanded} {mode}: {units:?}");
                assert!(units[0].0 == 0 && units[0].1.contains("water"));
                assert_eq!(
                    units[1..]
                        .iter()
                        .map(|(_, unit)| unit.as_str())
                        .collect::<Vec<_>>(),
                    [ARCHERS, ARCHERS, MILITIA]
                );
                assert!(
                    table(super::RETINUES)?
                        .iter()
                        .any(|row| field(row, "key") == retinue)
                );
            }
            // An officer without chosen units keeps the class retinue.
            let second = Officer::key(&key, 1);
            assert!(modes.iter().any(|row| {
                field(row, "character_generation_template") == second
                    && !field(row, "retinue").starts_with(&second)
            }));
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires installed Three Kingdoms and 190 Expanded packs"]
    fn founder_starts_with_the_chosen_retinue() -> Result<()> {
        const UNITS: [&str; 3] = [
            "3k_main_unit_water_archers",
            "3k_main_unit_metal_sabre_infantry",
            "3k_main_unit_wood_ji_militia",
        ];
        let game = Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let sample: Config = serde_json::from_str(include_str!("../../configs/white_lotus.json"))?;
        for (expanded, subtype) in [
            (false, "3k_general_wood"),
            (false, "3k_general_fire"),
            (true, "3k_general_wood"),
        ] {
            let output = tempfile::tempdir()?;
            let mut config = Config {
                expanded_compat: expanded,
                ..sample.clone()
            };
            config.founder.character.subtype = subtype.into();
            config.founder.character.retinue = UNITS.map(str::to_owned).to_vec();
            if expanded {
                config.start_region = "ironic_region_lelang_capital".into();
            }
            let key = config.key();
            let path = crate::export::build(&game, config, output.path(), |_| {})?;
            let pack = game::open_pack(&path)?;
            let script = String::from_utf8(game::raw(
                &pack,
                &format!("script/campaign/mod/{key}_rules.lua"),
            )?)?;
            assert!(
                script.contains("local expanded_start = true"),
                "deploy flag"
            );
            for mode in ["romance", "historical"] {
                let bytes = game::raw(
                    &pack,
                    &format!("campaigns/3k_main_campaign_map/startpos_{mode}.esf"),
                )?;
                let (_, world) = crate::trom::campaign_documents(&bytes)?;
                let faction = world.record("FACTION", 1, &key)?;
                assert!(
                    world.one(faction, "ARMY_ARRAY")?.groups.is_empty(),
                    "army in reserve"
                );
                let character =
                    world.record("PERSISTENT_CHARACTER", 10, &format!("{key}_leader"))?;
                let mut slots = Vec::new();
                for slot in world.find(character, "CHARACTER_PERSISTENT_RETINUE_SLOT") {
                    let index = world.id(&slot.fields()[0])?;
                    let unit = world
                        .text(
                            &world
                                .one(slot, "PERSISTENT_RETINUE_SLOT_UNIT_INFO")?
                                .fields()[0],
                        )
                        .unwrap_or_default()
                        .to_owned();
                    let node = world
                        .find(slot, "CHARACTER_PERSISTENT_RETINUE_SLOT_RECRUITMENT")
                        .first()
                        .map(|r| {
                            r.fields()
                                .iter()
                                .map(|f| world.text(f).unwrap_or_default().to_owned())
                                .collect::<Vec<_>>()
                        });
                    slots.push((index, unit, node));
                }
                slots.sort();
                eprintln!("{expanded} {subtype} {mode}: {slots:?}");
                assert_eq!(slots.len(), 7);
                for (index, unit) in UNITS.iter().enumerate() {
                    assert_eq!(slots[index + 1].1, *unit);
                }
                assert!(slots[4..].iter().all(|slot| slot.1.is_empty()));
            }
        }
        Ok(())
    }
}
