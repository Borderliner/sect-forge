use std::collections::BTreeMap;

use anyhow::{Context, Result};
use rpfm_lib::files::Container;

use super::{
    Equipment, EquipmentCatalog,
    attributes::{StartingCeos, starting_ceos},
    ceo::{CampaignCeos, sections},
    field, raw,
    skills::SkillCatalog,
};
#[cfg(any(feature = "desktop", test))]
use super::{Trait, attributes::AttributeCatalog};
#[cfg(any(feature = "desktop", test))]
use crate::config::{HistoricalSource, Officer, WarlordFamily};
use crate::{
    config::{
        CAMPAIGN, CLASSES, CharacterBuild, DEFAULT_OFFICER_AGE, MAX_FOUNDER_AGE, MIN_FOUNDER_AGE,
        SkillTree,
    },
    startpos::Mode,
    trom,
    unlocks::Sources,
};

const MODES: &str = "character_generation_template_game_mode_details";

type Learned = BTreeMap<(String, u32, u32), u8>;

#[derive(Default)]
struct Active {
    art: String,
    birth: Option<u32>,
    set: String,
    rank: Option<u8>,
    unspent: Option<u8>,
    learned: Learned,
    ceos: Vec<String>,
}

#[derive(Default)]
pub(crate) struct HistoricalBuilds(BTreeMap<String, [Option<Build>; 2]>);

pub(crate) struct Build {
    active: bool,
    age: u8,
    art: String,
    female: bool,
    legendary: bool,
    rank: Option<u8>,
    unspent: Option<u8>,
    subtype: String,
    attribute_set: String,
    ceos: StartingCeos,
    tree: Option<SkillTree>,
}

impl Build {
    pub(crate) fn traits(&self) -> &[String] {
        &self.ceos.traits
    }

    pub(crate) fn permits_gear(&self, key: &str, item: &Equipment) -> bool {
        self.ceos
            .gear
            .get(item.slot)
            .is_some_and(|equipped| equipped == key)
            && item.slot == "armour"
            && item.unavailable.is_none()
            && item.permission.is_some()
    }
}

impl CampaignCeos<'_> {
    pub(crate) fn historical_builds(
        &self,
        equipment: &EquipmentCatalog,
        skills: Option<&SkillCatalog>,
    ) -> Result<HistoricalBuilds> {
        let source = Sources::new(self.packs[0], self.packs[1..].iter().copied());
        let initial = sections(&self.doc, "INITAL_CEO_TABLE_POPULATE")?;
        let definitions = sections(&self.doc, "CEO_TABLE_POPULATE")?;
        let generation: BTreeMap<_, _> = source
            .effective("character_generation_templates", &["key"])?
            .into_iter()
            .filter(|row| {
                let key = field(row, "key");
                (key.contains("_historical_") || row["unique"].as_bool() == Some(true))
                    && CLASSES.iter().any(|c| c.0 == field(row, "subtype"))
            })
            .map(|row| (field(&row, "key").to_owned(), row))
            .collect();
        let ages: BTreeMap<_, _> = source
            .effective("character_generation_spawn_age_ranges", &["key"])?
            .into_iter()
            .map(|row| (field(&row, "key").to_owned(), row))
            .collect();
        let modes: BTreeMap<_, _> = source
            .effective(MODES, &["character_generation_template", "game_mode"])?
            .into_iter()
            .map(|row| {
                (
                    (
                        field(&row, "character_generation_template").to_owned(),
                        field(&row, "game_mode").to_owned(),
                    ),
                    row,
                )
            })
            .collect();
        let mut builds = HistoricalBuilds::default();
        for mode in Mode::ALL {
            let path = format!("campaigns/{CAMPAIGN}/startpos_{}.esf", mode.key());
            let pack = self
                .packs
                .iter()
                .rev()
                .find(|pack| pack.file(&path, false).is_some())
                .context("Missing 190 startpos for officer templates")?;
            let (_, world) = trom::campaign_documents(&raw(pack, &path)?)?;
            let active = active_officers(&world)?;
            for (key, row) in &generation {
                let Some(details) = modes
                    .get(&(key.clone(), mode.key().into()))
                    .or_else(|| modes.get(&(key.clone(), String::new())))
                else {
                    continue;
                };
                let start = active.get(key.as_str());
                let default_data = initial.get(field(details, "initial_ceos"));
                let mut ceos = default_data
                    .map(|data| starting_ceos(&self.doc, data, &definitions))
                    .transpose()?
                    .unwrap_or_default();
                ceos.gear = ceos
                    .gear
                    .into_values()
                    .map(|key| {
                        let key = personal_item(&key, equipment).to_owned();
                        let slot = equipment.get(&key).map_or(key.as_str(), |item| item.slot);
                        (slot.to_owned(), key)
                    })
                    .collect();
                if let Some(start) = start {
                    // The equipped item can belong to the character or to the faction.
                    // Keep the generation default only where the startpos has no item.
                    ceos.traits.clear();
                    for original in &start.ceos {
                        let key = personal_item(original, equipment);
                        if let Some(item) = equipment.get(key) {
                            ceos.gear.insert(item.slot.into(), key.into());
                        } else {
                            let category = definitions
                                .get(key)
                                .and_then(|row| row.first())
                                .and_then(|n| self.doc.text(n));
                            match category {
                                Some("3k_main_ceo_category_career") => {
                                    ceos.career = Some(key.into())
                                }
                                Some(
                                    "3k_main_ceo_category_traits_personality"
                                    | "3k_main_ceo_category_traits_physical",
                                ) => {
                                    ceos.traits.push(key.into());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                let age = ages.get(field(row, "spawn_age_range"));
                let birth = start.and_then(|a| a.birth).map(i64::from).or_else(|| {
                    age.filter(|a| a["has_valid_birth_year"].as_bool() == Some(true))
                        .and_then(|a| a["birth_year"].as_i64())
                });
                let age = birth.map(|year| 190 - year).unwrap_or_else(|| {
                    age.and_then(|a| a["min_random_age"].as_i64())
                        .unwrap_or(DEFAULT_OFFICER_AGE.into())
                });
                let rank = start.and_then(|a| a.rank).or_else(|| {
                    let minimum = details["min_rank"].as_i64()?;
                    u8::try_from(minimum + 1)
                        .ok()
                        .filter(|n| (1..=10).contains(n))
                });
                let subtype = field(row, "subtype");
                let tree = skills.and_then(|skills| {
                    copy_tree(
                        skills,
                        mode,
                        start,
                        field(details, "skill_set_override"),
                        subtype,
                    )
                });
                let art = start
                    .map(|a| a.art.as_str())
                    .filter(|art| !art.is_empty())
                    .unwrap_or_else(|| field(row, "art_set_override"));
                builds.0.entry(key.clone()).or_default()[mode.index()] = Some(Build {
                    active: start.is_some(),
                    age: age.clamp(MIN_FOUNDER_AGE.into(), MAX_FOUNDER_AGE.into()) as u8,
                    art: art.into(),
                    female: row["is_male"].as_bool() != Some(true),
                    legendary: row["unique"].as_bool() == Some(true),
                    rank,
                    unspent: start.and_then(|start| start.unspent),
                    subtype: subtype.into(),
                    attribute_set: field(details, "attribute_set").into(),
                    ceos,
                    tree,
                });
            }
        }
        Ok(builds)
    }
}

fn personal_item<'a>(key: &'a str, equipment: &EquipmentCatalog) -> &'a str {
    key.strip_suffix("_faction")
        .filter(|personal| equipment.contains_key(*personal))
        .unwrap_or(key)
}

impl HistoricalBuilds {
    pub(crate) fn donor(&self, character: &CharacterBuild) -> Option<&Build> {
        let source = character.historical_source.as_ref()?;
        self.donor_for_mode(character, source.loadout_mode)
    }

    fn donor_for_mode(&self, character: &CharacterBuild, mode: Mode) -> Option<&Build> {
        let source = character.historical_source.as_ref()?;
        self.0.get(&source.template)?[mode.index()]
            .as_ref()
            .filter(|build| build.subtype == character.subtype)
    }

    pub(crate) fn original_balance(
        &self,
        character: &CharacterBuild,
        mode: Mode,
        rank: u8,
        tree: &SkillTree,
    ) -> Option<u8> {
        let donor = self.donor_for_mode(character, mode)?;
        let original = donor.tree.as_ref()?;
        if donor.rank == Some(rank)
            && original.preset == tree.preset
            && original.starting_points == tree.starting_points
        {
            donor.unspent
        } else {
            None
        }
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) fn source(&self, key: &str, mode: Mode) -> Option<&'static str> {
        let build = self.0.get(key)?[mode.index()].as_ref()?;
        Some(if build.active {
            "190 opening build"
        } else {
            "Historical template"
        })
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) fn officer(
        &self,
        key: &str,
        mode: Mode,
        attributes: &AttributeCatalog,
        equipment: &EquipmentCatalog,
        traits: &[Trait],
        family: WarlordFamily,
    ) -> Result<(Officer, Vec<String>)> {
        let modes = self
            .0
            .get(key)
            .context("Historical officer template unavailable")?;
        let source = modes[mode.index()]
            .as_ref()
            .context("No historical build for this mode")?;
        let mut officer = Officer {
            forename: String::new(),
            surname: String::new(),
            title: String::new(),
            character: CharacterBuild {
                historical_source: Some(HistoricalSource {
                    template: key.into(),
                    loadout_mode: mode,
                }),
                art_set: source.art.clone(),
                subtype: source.subtype.clone(),
                starting_career: source.ceos.career.clone(),
                skill_trees: Mode::ALL
                    .into_iter()
                    .filter_map(|m| Some((m, modes[m.index()].as_ref()?.tree.clone()?)))
                    .collect(),
                ..CharacterBuild::default()
            },
            legendary: source.legendary,
            attributes: attributes.template_values(&source.attribute_set, mode),
            female: source.female,
            age: Some(source.age),
            starting_rank: source.rank,
        }
        .with_founder_defaults();
        let mut omitted = Vec::new();
        for (slot, key) in &source.ceos.gear {
            if equipment.get(key).is_some_and(|item| {
                item.slot == *slot
                    && (item.fits(officer.element()) || source.permits_gear(key, item))
            }) {
                officer
                    .starting_ancillaries
                    .insert(slot.clone(), key.clone());
            } else {
                omitted.push(
                    equipment
                        .get(key)
                        .map(|item| item.title.clone())
                        .unwrap_or_else(|| key.clone()),
                );
            }
        }
        for key in &source.ceos.traits {
            if officer.starting_traits.contains(key) {
                continue;
            }
            let item = traits.iter().find(|t| t.key == *key);
            if officer.starting_traits.len() < 3
                && item.is_some_and(|t| {
                    t.selection_issue(family, &officer, traits, &source.ceos.traits)
                        .is_none()
                })
            {
                officer.starting_traits.push(key.clone());
            } else {
                omitted.push(item.map(|t| t.title.clone()).unwrap_or_else(|| key.clone()));
            }
        }
        Ok((officer, omitted))
    }
}

fn copy_tree(
    skills: &SkillCatalog,
    mode: Mode,
    start: Option<&Active>,
    fallback: &str,
    subtype: &str,
) -> Option<SkillTree> {
    let active = start.and_then(|a| skills.preset(&a.set, mode));
    let preset = active
        .or_else(|| skills.preset(fallback, mode))
        .or_else(|| skills.default_preset(subtype, mode))?;
    let mut tree = SkillTree {
        preset: preset.key().into(),
        replacements: BTreeMap::new(),
        starting_points: BTreeMap::new(),
    };
    if let Some(start) = start.filter(|_| active.is_some()) {
        for node in preset.nodes(mode) {
            let (tier, indent) = node.position();
            let position = (node.skill().into(), tier as u32, (indent as f32).to_bits());
            let points = start.learned.get(&position).copied().unwrap_or_default();
            if i64::from(points) != node.points() {
                tree.starting_points.insert(node.key().into(), points);
            }
        }
    }
    Some(tree)
}

fn active_officers(world: &crate::caab::Document) -> Result<BTreeMap<&str, Active>> {
    let mut equipped = BTreeMap::new();
    for row in &world.one(&world.root, "ALL_OWNED_CEOS")?.groups {
        let [item, data, ..] = row.as_slice() else {
            continue;
        };
        let data = data.fields();
        if let (Some(key), Some(slot @ 1..)) =
            (world.text(item), data.get(5).and_then(|n| world.number(n)))
        {
            equipped.insert(slot, key);
        }
    }
    let mut loadouts = BTreeMap::new();
    for row in &world
        .one(&world.root, "CHARACTERS_CONNECTED_CEO_MANAGEMENT")?
        .groups
    {
        let [character, link, ..] = row.as_slice() else {
            continue;
        };
        if let Some(character) = world.number(character) {
            let items = world
                .find(link, "CEO_EQUIPMENT_SLOT")
                .into_iter()
                .filter_map(|slot| {
                    let id = world.number(slot.fields().first()?)?;
                    equipped.get(&id).map(|key| (*key).to_owned())
                })
                .collect::<Vec<_>>();
            loadouts.insert(character, items);
        }
    }
    let mut active = BTreeMap::new();
    for character in world.find(&world.root, "PERSISTENT_CHARACTER") {
        let fields = character.fields();
        let Some(key) = fields
            .get(10)
            .and_then(|n| world.text(n))
            .filter(|k| !k.is_empty())
        else {
            continue;
        };
        let Some(body) = fields.iter().find(|n| world.name(n) == "ACTIVE_CHARACTER") else {
            continue;
        };
        let Ok(skills) = world.one(body, "CAMPAIGN_SKILLS") else {
            continue;
        };
        let skills_fields = skills.fields();
        let learned = world
            .one(skills, "CAMPAIGN_SKILLS_BLOCK")?
            .groups
            .iter()
            .filter_map(|r| {
                let [skill, tier, indent, points, ..] = r.as_slice() else {
                    return None;
                };
                Some((
                    (
                        world.text(skill)?.into(),
                        world.number(tier)?,
                        world.float(indent)?.to_bits(),
                    ),
                    u8::try_from(world.number(points)?).ok()?,
                ))
            })
            .collect();
        let data = Active {
            art: fields
                .get(4)
                .and_then(|n| n.fields().get(6))
                .and_then(|n| world.text(n))
                .unwrap_or_default()
                .into(),
            birth: fields
                .get(7)
                .and_then(|n| n.fields().first())
                .and_then(|n| world.number(n)),
            set: skills_fields
                .get(1)
                .and_then(|n| world.text(n))
                .unwrap_or_default()
                .into(),
            rank: skills_fields
                .get(5)
                .and_then(|n| world.number(n))
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| (1..=10).contains(n)),
            unspent: skills_fields
                .get(4)
                .and_then(|n| world.number(n))
                .and_then(|n| u8::try_from(n).ok()),
            learned,
            ceos: fields
                .first()
                .and_then(|n| world.number(n))
                .and_then(|cqi| loadouts.remove(&cqi))
                .unwrap_or_default(),
        };
        active.entry(key).or_insert(data);
    }
    Ok(active)
}
