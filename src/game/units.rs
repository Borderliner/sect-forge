//! Land units an officer can bring as a starting retinue, read from the selected campaign:
//! the base game plus any TROM or 190 Expanded overlay.

use std::collections::BTreeMap;

use anyhow::Result;
use rpfm_lib::files::{Container, pack::Pack};

use super::{Game, Localization, Row, field, localization, open_pack};
use crate::{config::CAMPAIGN, startpos::Mode, unlocks::Sources};

/// Unit slots a general's retinue holds beside the general's own unit.
pub const RETINUE_SLOTS: usize = 6;

/// The element a unit belongs to, from the folder of its unit card.
pub const ELEMENTS: [&str; 5] = ["wood", "fire", "earth", "metal", "water"];

#[derive(Clone, Debug)]
pub struct Unit {
    pub key: String,
    pub title: String,
    pub description: String,
    /// `melee_infantry`, `missile_cavalry` and so on.
    pub caste: String,
    /// The unit class shown in game, such as Spear Infantry.
    pub class: String,
    pub element: Option<&'static str>,
    pub tier: i64,
    pub cost: i64,
    pub upkeep: i64,
    pub melee_attack: i64,
    pub melee_defence: i64,
    pub charge: i64,
    pub morale: i64,
    pub card: Option<String>,
    /// Which pack holds the card: 0 for the base game, 1 or 2 for a campaign overlay.
    pub card_source: usize,
    /// The round portrait the game's unit tooltip shows.
    pub portrait: Option<Art>,
    /// The unit group's icon and name, such as Spear Infantry.
    pub group_icon: Option<Art>,
    /// The unit group's colour in game, as `0xRRGGBB`.
    pub group_colour: Option<u32>,
    pub group: String,
    /// `light`, `medium` or `heavy`.
    pub weight: String,
    pub bullets: Vec<Bullet>,
    pub abilities: Vec<Ability>,
    pub stats: Vec<Stat>,
}

/// An image and the pack that holds it, as `Editor::catalog_art` takes them.
pub type Art = (usize, String);

/// A line under the unit's name: its role, a strength or a weakness.
#[derive(Clone, Debug)]
pub struct Bullet {
    pub text: String,
    pub positive: bool,
}

#[derive(Clone, Debug)]
pub struct Ability {
    pub icon: Option<Art>,
    pub kind: AbilityKind,
    /// The background the game draws behind the icon, as `0xRRGGBB`.
    pub colour: Option<u32>,
}

/// What a tooltip icon stands for, in the order the game shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AbilityKind {
    /// A trait such as Disciplined, drawn as its own gold medallion.
    Attribute,
    Formation,
    Ability,
}

/// One of the unit's battle stats, from the campaign's data before any modifiers.
#[derive(Clone, Debug)]
pub struct Stat {
    pub icon: Option<Art>,
    pub value: f64,
    pub max: f64,
    pub percent: bool,
}

impl Unit {
    pub fn caste_label(&self) -> &'static str {
        caste_label(&self.caste)
    }
}

pub fn caste_label(caste: &str) -> &'static str {
    match caste {
        "melee_infantry" => "Melee infantry",
        "missile_infantry" => "Missile infantry",
        "melee_cavalry" => "Melee cavalry",
        "missile_cavalry" => "Missile cavalry",
        "warmachine" => "Siege engine",
        _ => "Other",
    }
}

/// Units an officer can lead, by `main_units` key.
#[derive(Default)]
pub struct UnitCatalog {
    pub units: BTreeMap<String, Unit>,
    pub cost_icon: Option<Art>,
    pub upkeep_icon: Option<Art>,
    /// The units a generic officer of each element brings in each campaign mode, in
    /// slot order, when no retinue is chosen.
    defaults: BTreeMap<(String, Mode), Vec<String>>,
}

impl UnitCatalog {
    pub fn get(&self, key: &str) -> Option<&Unit> {
        self.units.get(key)
    }

    /// The class's default retinue for a character of `element` in `mode`.
    pub fn default_retinue(&self, element: &str, mode: Mode) -> &[String] {
        self.defaults
            .get(&(element.to_owned(), mode))
            .map_or(&[], Vec::as_slice)
    }
}

/// Default retinues of the generic officers that custom officers are made from.
fn default_retinues(sources: &Sources<'_>) -> Result<BTreeMap<(String, Mode), Vec<String>>> {
    let mut retinues = BTreeMap::new();
    for row in sources.effective(
        "character_generation_template_game_mode_details",
        &["character_generation_template", "game_mode"],
    )? {
        let template = field(&row, "character_generation_template");
        let Some(element) = template
            .strip_prefix("3k_main_template_generic_")
            .and_then(|rest| rest.strip_suffix("_minister_normal_m_hero"))
        else {
            continue;
        };
        let Some(mode) = Mode::ALL
            .into_iter()
            .find(|mode| mode.key() == field(&row, "game_mode"))
        else {
            continue;
        };
        retinues.insert(
            field(&row, "retinue").to_owned(),
            (element.to_owned(), mode),
        );
    }
    // Campaign-specific rows replace the shared ones for the same slot.
    let mut slots: BTreeMap<(String, Mode), BTreeMap<i64, (bool, String)>> = BTreeMap::new();
    for row in sources.effective(
        "retinue_slot_initial_units",
        &["retinue", "slot_index", "campaign"],
    )? {
        let Some(owner) = retinues.get(field(&row, "retinue")) else {
            continue;
        };
        let campaign = field(&row, "campaign");
        if !matches!(campaign, "" | CAMPAIGN) {
            continue;
        }
        let slot = int(&row, "slot_index");
        if slot < 1 {
            continue;
        }
        let specific = campaign == CAMPAIGN;
        let entry = slots.entry(owner.clone()).or_default();
        if entry
            .get(&slot)
            .is_none_or(|(existing, _)| specific || !existing)
        {
            entry.insert(
                slot,
                (specific, field(&row, "initial_unit_record").to_owned()),
            );
        }
    }
    Ok(slots
        .into_iter()
        .map(|(owner, units)| (owner, units.into_values().map(|(_, unit)| unit).collect()))
        .collect())
}

fn float(row: &Row, key: &str) -> f64 {
    row.get(key).and_then(|value| value.as_f64()).unwrap_or(0.)
}

/// Rows of `table` by their `key` column.
fn by_key(sources: &Sources<'_>, table: &str, key: &str) -> Result<BTreeMap<String, Row>> {
    Ok(sources
        .effective(table, &[key])?
        .into_iter()
        .map(|row| (field(&row, key).to_owned(), row))
        .collect())
}

/// The stats a unit tooltip shows, as the game lists them for the unit's class.
struct StatLayout {
    /// Stat key, icon and largest value, in the game's order, by unit class.
    by_class: BTreeMap<String, Vec<(String, Option<Art>, f64)>>,
    caste_max: BTreeMap<(String, String), f64>,
}

impl StatLayout {
    fn read(sources: &Sources<'_>, locate: &impl Fn(&str) -> Option<Art>) -> Result<Self> {
        let stats = by_key(sources, "ui_unit_stats", "key")?;
        let mut by_class: BTreeMap<String, Vec<(i64, String, Option<Art>, f64)>> = BTreeMap::new();
        for row in sources.effective("ui_unit_stat_to_classes", &["stat_key", "unit_class"])? {
            if !matches!(field(&row, "filter"), "expanded" | "both") {
                continue;
            }
            let key = field(&row, "stat_key");
            let Some(stat) = stats.get(key) else {
                continue;
            };
            let icon = Some(field(stat, "icon"))
                .filter(|icon| !icon.contains("placeholder"))
                .and_then(locate);
            by_class
                .entry(field(&row, "unit_class").to_owned())
                .or_default()
                .push((
                    int(&row, "list_order"),
                    key.to_owned(),
                    icon,
                    int(stat, "max_value") as f64,
                ));
        }
        let caste_max = sources
            .effective("ui_unit_stat_to_unit_castes", &["stat", "unit_caste"])?
            .into_iter()
            .map(|row| {
                (
                    (
                        field(&row, "stat").to_owned(),
                        field(&row, "unit_caste").to_owned(),
                    ),
                    int(&row, "max_value_override") as f64,
                )
            })
            .collect();
        Ok(Self {
            by_class: by_class
                .into_iter()
                .map(|(class, mut stats)| {
                    stats.sort_by_key(|(order, ..)| *order);
                    (
                        class,
                        stats
                            .into_iter()
                            .map(|(_, key, icon, max)| (key, icon, max))
                            .collect(),
                    )
                })
                .collect(),
            caste_max,
        })
    }
}

/// The tables a unit's battle stats come from.
struct BattleData {
    melee_weapons: BTreeMap<String, Row>,
    missile_weapons: BTreeMap<String, Row>,
    projectiles: BTreeMap<String, Row>,
    shields: BTreeMap<String, Row>,
    armour: BTreeMap<String, Row>,
    templates: BTreeMap<String, Row>,
    composed: BTreeMap<String, Row>,
    men: BTreeMap<String, Row>,
    mounts: BTreeMap<String, Row>,
    entities: BTreeMap<String, Row>,
}

impl BattleData {
    fn read(sources: &Sources<'_>) -> Result<Self> {
        Ok(Self {
            melee_weapons: by_key(sources, "melee_weapons", "key")?,
            missile_weapons: by_key(sources, "missile_weapons", "key")?,
            projectiles: by_key(sources, "projectiles", "key")?,
            shields: by_key(sources, "unit_shield_types", "key")?,
            armour: by_key(sources, "unit_armour_types", "key")?,
            templates: by_key(sources, "land_units_templates", "land_unit")?,
            composed: by_key(sources, "composed_entities", "key")?,
            men: by_key(sources, "mens", "key")?,
            mounts: by_key(sources, "mounts", "key")?,
            entities: by_key(sources, "battle_entities", "key")?,
        })
    }

    /// How fast the unit runs, as the game's speed stat counts it.
    fn speed(&self, land_unit: &Row) -> Option<f64> {
        let template = self.templates.get(field(land_unit, "key"))?;
        let composed = self.composed.get(field(template, "composed_entity"))?;
        let entity = match field(composed, "mount") {
            "" => field(self.men.get(field(composed, "man"))?, "battle_entity"),
            mount => field(self.mounts.get(mount)?, "entity"),
        };
        Some((float(self.entities.get(entity)?, "run_speed") * 10.).round())
    }

    /// The value of the game's `stat` for a unit, where the data alone decides it.
    fn stat(&self, stat: &str, land_unit: &Row) -> Option<f64> {
        let melee = self
            .melee_weapons
            .get(field(land_unit, "primary_melee_weapon"));
        let shield = self.shields.get(field(land_unit, "shield"));
        let projectile = self
            .missile_weapons
            .get(field(land_unit, "primary_missile_weapon"))
            .and_then(|weapon| self.projectiles.get(field(weapon, "default_projectile")));
        let value = |row: Option<&Row>, key| row.map(|row| int(row, key) as f64);
        match stat {
            "stat_morale" => value(Some(land_unit), "morale"),
            "stat_charge_bonus" => value(Some(land_unit), "charge_bonus"),
            "stat_melee_damage_base" => value(melee, "damage"),
            "stat_melee_damage_ap" => value(melee, "ap_damage"),
            "stat_melee_defence_base" => value(Some(land_unit), "melee_defence"),
            "stat_shield_defence" => value(shield, "shield_defence_value"),
            "stat_shield_armour" => value(shield, "shield_armour_value"),
            "stat_missile_block_chance" => value(shield, "missile_block_chance"),
            "stat_armour_base" => {
                value(self.armour.get(field(land_unit, "armour")), "armour_value")
            }
            "scalar_missile_damage_base" => value(projectile, "damage"),
            "scalar_missile_damage_ap" => value(projectile, "ap_damage"),
            "scalar_missile_range" => value(projectile, "effective_range"),
            "stat_ammo" => projectile.map(|_| int(land_unit, "primary_ammo") as f64),
            "scalar_speed" => self.speed(land_unit),
            _ => None,
        }
    }
}

/// Stats the game shows as a percentage.
const PERCENT_STATS: [&str; 5] = [
    "stat_melee_defence_base",
    "stat_shield_defence",
    "stat_armour_base",
    "stat_shield_armour",
    "stat_missile_block_chance",
];

fn int(row: &Row, key: &str) -> i64 {
    row.get(key).and_then(|value| value.as_i64()).unwrap_or(0)
}

fn unit_labels(game: &Game, overlays: &[&Pack]) -> Localization {
    const WANTED: [&str; 4] = [
        "land_units_onscreen_name_",
        "unit_description_short_texts_text_",
        "ui_unit_groupings_onscreen_",
        "ui_unit_bullet_point_enums_onscreen_name_",
    ];
    let mut loc = Localization::new();
    for path in [
        "text/db/land_units__.loc",
        "text/db/unit_description_short_texts__.loc",
        "text/db/ui_unit_groupings__.loc",
        "text/db/ui_unit_bullet_point_enums__.loc",
    ] {
        if let Ok(rows) = localization(&game.pack, path)
            .or_else(|_| open_pack(&game.local_en).and_then(|pack| localization(&pack, path)))
        {
            loc.extend(rows);
        }
    }
    for pack in overlays {
        let mut files: Vec<_> = pack
            .files()
            .keys()
            .filter(|p| p.ends_with(".loc"))
            .cloned()
            .collect();
        files.sort_unstable();
        for path in files {
            if let Ok(rows) = localization(pack, &path) {
                loc.extend(
                    rows.into_iter()
                        .filter(|(key, _)| WANTED.iter().any(|prefix| key.starts_with(prefix))),
                );
            }
        }
    }
    loc
}

impl Game {
    pub(crate) fn unit_catalog(&self, overlays: &[&Pack]) -> Result<UnitCatalog> {
        let sources = Sources::new(&self.pack, overlays.iter().copied());
        let packs: Vec<&Pack> = std::iter::once(&*self.pack)
            .chain(overlays.iter().copied())
            .collect();
        let loc = unit_labels(self, overlays);
        let land: BTreeMap<String, Row> = sources
            .effective("land_units", &["key"])?
            .into_iter()
            .map(|row| (field(&row, "key").to_owned(), row))
            .collect();
        let classes: BTreeMap<String, String> = sources
            .effective("unit_class", &["key"])?
            .into_iter()
            .map(|row| {
                (
                    field(&row, "key").to_owned(),
                    field(&row, "onscreen").to_owned(),
                )
            })
            .collect();
        let locate = |path: &str| -> Option<Art> {
            let path = if path.ends_with(".png") {
                path.to_owned()
            } else {
                format!("{path}.png")
            };
            packs
                .iter()
                .rposition(|pack| pack.file(&path, true).is_some())
                .map(|source| (source, path))
        };
        let layout = StatLayout::read(&sources, &locate)?;
        let battle = BattleData::read(&sources)?;
        let groupings = by_key(&sources, "ui_unit_groupings", "key")?;
        let bullet_enums = by_key(&sources, "ui_unit_bullet_point_enums", "key")?;
        let mut bullets: BTreeMap<String, Vec<(i64, String, bool)>> = BTreeMap::new();
        for row in sources.effective(
            "ui_unit_bullet_point_unit_overrides",
            &["bullet_point", "unit_key"],
        )? {
            let key = field(&row, "bullet_point");
            let Some(text) = loc
                .get(&format!("ui_unit_bullet_point_enums_onscreen_name_{key}"))
                .filter(|text| !text.trim().is_empty())
            else {
                continue;
            };
            let point = bullet_enums.get(key);
            bullets
                .entry(field(&row, "unit_key").to_owned())
                .or_default()
                .push((
                    point.map_or(0, |point| int(point, "sort_order")),
                    text.trim().to_owned(),
                    point.is_none_or(|point| field(point, "state") != "negative"),
                ));
        }
        let colours: BTreeMap<String, u32> = sources
            .effective("ui_colours", &["key"])?
            .into_iter()
            .filter_map(|row| {
                let hex = row
                    .iter()
                    .find(|(name, _)| name.starts_with("unnamed colour"))
                    .and_then(|(_, value)| value.as_str())?;
                Some((
                    field(&row, "key").to_owned(),
                    u32::from_str_radix(hex, 16).ok()?,
                ))
            })
            .collect();
        let ability_colours: BTreeMap<String, u32> = sources
            .effective("ability_colours", &["key"])?
            .into_iter()
            .filter(|row| field(row, "key") != "placeholder")
            .filter_map(|row| {
                let colour = colours.get(field(&row, "background_colour"))?;
                Some((field(&row, "key").to_owned(), *colour))
            })
            .collect();
        // Traits the game lists among the unit's abilities, by attribute group.
        let shown_attributes: BTreeMap<String, Art> = sources
            .effective("unit_attributes", &["key"])?
            .into_iter()
            .filter(|row| row.get("show_in_ui").and_then(|v| v.as_bool()) == Some(true))
            .filter_map(|row| {
                let key = field(&row, "key");
                Some((
                    key.to_owned(),
                    locate(&format!("ui/battle ui/ability_icons/{key}"))?,
                ))
            })
            .collect();
        let mut attributes: BTreeMap<String, Vec<(String, Art)>> = BTreeMap::new();
        for row in sources.effective(
            "unit_attributes_to_groups_junctions",
            &["attribute", "attribute_group"],
        )? {
            let attribute = field(&row, "attribute");
            if let Some(icon) = shown_attributes.get(attribute) {
                attributes
                    .entry(field(&row, "attribute_group").to_owned())
                    .or_default()
                    .push((attribute.to_owned(), icon.clone()));
            }
        }
        let ability_rows = by_key(&sources, "unit_abilities", "key")?;
        let mut abilities: BTreeMap<String, Vec<(AbilityKind, i64, String, Ability)>> =
            BTreeMap::new();
        for row in sources.effective(
            "land_units_to_unit_abilites_junctions",
            &["ability", "land_unit"],
        )? {
            let key = field(&row, "ability");
            let Some(ability) = ability_rows.get(key) else {
                continue;
            };
            let flag = |name| ability.get(name).and_then(|v| v.as_bool()) == Some(true);
            // The game shows an ability that needs enabling only once research, a skill
            // or another campaign effect enables it.
            if flag("is_hidden_in_ui") || flag("requires_effect_enabling") {
                continue;
            }
            let icon = field(ability, "icon_name");
            let kind = if field(ability, "type").contains("formation") {
                AbilityKind::Formation
            } else {
                AbilityKind::Ability
            };
            abilities
                .entry(field(&row, "land_unit").to_owned())
                .or_default()
                .push((
                    kind,
                    int(ability, "sort_order"),
                    key.to_owned(),
                    Ability {
                        icon: (!icon.is_empty())
                            .then(|| locate(&format!("ui/battle ui/ability_icons/{icon}")))
                            .flatten(),
                        kind,
                        colour: ability_colours
                            .get(field(ability, "ability_colour"))
                            .copied(),
                    },
                ));
        }
        let mut units = BTreeMap::new();
        for row in sources.effective("main_units", &["unit"])? {
            let caste = field(&row, "caste");
            if matches!(caste, "lord" | "hero")
                || row.get("is_naval").and_then(|v| v.as_bool()) == Some(true)
            {
                continue;
            }
            let key = field(&row, "unit");
            let Some(land_unit) = land.get(field(&row, "land_unit")) else {
                continue;
            };
            let land_key = field(land_unit, "key");
            let Some(title) = loc
                .get(&format!("land_units_onscreen_name_{land_key}"))
                .filter(|title| !title.trim().is_empty())
            else {
                continue;
            };
            let card_path = field(&row, "unit_card");
            let card = (!card_path.is_empty()).then(|| {
                if card_path.ends_with(".png") {
                    card_path.to_owned()
                } else {
                    format!("{card_path}.png")
                }
            });
            let card_source = card.as_ref().and_then(|card| {
                packs
                    .iter()
                    .rposition(|pack| pack.file(card, true).is_some())
            });
            let element = card_path
                .split('/')
                .rev()
                .nth(1)
                .and_then(|folder| ELEMENTS.iter().find(|element| **element == folder).copied())
                .or_else(|| {
                    let group = field(&row, "ui_unit_group_land");
                    ELEMENTS
                        .iter()
                        .find(|element| group.ends_with(&format!("_{element}")))
                        .copied()
                });
            let portrait = card
                .as_deref()
                .and_then(|card| card.strip_suffix(".png"))
                .and_then(|card| locate(&format!("{card}_bobblehead")));
            let grouping = field(&row, "ui_unit_group_land");
            let group_icon = groupings
                .get(grouping)
                .map(|group| field(group, "icon"))
                .filter(|icon| !matches!(*icon, "" | "placeholder"))
                .and_then(|icon| {
                    let path = format!("ui/common ui/unit_category_icons/{icon}");
                    locate(&format!("{path}_tooltip")).or_else(|| locate(&path))
                });
            let group_colour = groupings
                .get(grouping)
                .and_then(|group| colours.get(field(group, "colour")))
                .copied();
            let group = loc
                .get(&format!("ui_unit_groupings_onscreen_{grouping}"))
                .map(|name| name.trim().to_owned())
                .unwrap_or_default();
            let mut unit_bullets = bullets
                .get(key)
                .or_else(|| bullets.get(land_key))
                .cloned()
                .unwrap_or_default();
            unit_bullets.sort();
            let mut unit_abilities: Vec<_> = attributes
                .get(field(land_unit, "attribute_group"))
                .into_iter()
                .flatten()
                .map(|(attribute, icon)| {
                    (
                        AbilityKind::Attribute,
                        0,
                        attribute.clone(),
                        Ability {
                            icon: Some(icon.clone()),
                            kind: AbilityKind::Attribute,
                            colour: None,
                        },
                    )
                })
                .chain(abilities.get(land_key).cloned().unwrap_or_default())
                .collect();
            unit_abilities.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
            let stats = layout
                .by_class
                .get(field(land_unit, "class"))
                .into_iter()
                .flatten()
                .filter_map(|(stat, icon, max)| {
                    let value = battle.stat(stat, land_unit)?;
                    Some(Stat {
                        icon: icon.clone(),
                        value,
                        max: layout
                            .caste_max
                            .get(&(stat.clone(), caste.to_owned()))
                            .copied()
                            .unwrap_or(*max),
                        percent: PERCENT_STATS.contains(&stat.as_str()),
                    })
                })
                .collect();
            let description = loc
                .get(&format!(
                    "unit_description_short_texts_text_{}",
                    field(land_unit, "short_description_text")
                ))
                .cloned()
                .unwrap_or_default();
            units.insert(
                key.to_owned(),
                Unit {
                    key: key.to_owned(),
                    title: title.trim().to_owned(),
                    description,
                    caste: caste.to_owned(),
                    class: classes
                        .get(field(land_unit, "class"))
                        .cloned()
                        .unwrap_or_default(),
                    element,
                    tier: int(&row, "tier"),
                    cost: int(&row, "recruitment_cost"),
                    upkeep: int(&row, "upkeep_cost"),
                    melee_attack: int(land_unit, "melee_attack"),
                    melee_defence: int(land_unit, "melee_defence"),
                    charge: int(land_unit, "charge_bonus"),
                    morale: int(land_unit, "morale"),
                    card: card.filter(|_| card_source.is_some()),
                    card_source: card_source.unwrap_or(0),
                    portrait,
                    group_icon,
                    group_colour,
                    group,
                    weight: field(&row, "weight").to_owned(),
                    bullets: unit_bullets
                        .into_iter()
                        .map(|(_, text, positive)| Bullet { text, positive })
                        .collect(),
                    abilities: unit_abilities
                        .into_iter()
                        .map(|(.., ability)| ability)
                        .collect(),
                    stats,
                },
            );
        }
        Ok(UnitCatalog {
            units,
            cost_icon: locate("ui/skins/default/icon_treasury_32"),
            upkeep_icon: locate("ui/skins/default/icon_upkeep_32"),
            defaults: default_retinues(&sources)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use anyhow::Context;

    use crate::game;

    #[test]
    #[ignore = "requires installed Three Kingdoms"]
    fn reads_the_base_game_units() -> anyhow::Result<()> {
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let catalog = game.unit_catalog(&[])?;
        let militia = catalog
            .get("3k_main_unit_wood_ji_militia")
            .context("Ji militia")?;
        println!("{} units; {militia:?}", catalog.units.len());
        assert!(catalog.units.len() > 100);
        assert_eq!(militia.element, Some("wood"));
        assert!(militia.card.is_some());
        assert!(!militia.title.is_empty());
        let defenders = catalog
            .get("3k_main_unit_wood_imperial_defenders")
            .context("Imperial Defenders")?;
        println!("{defenders:#?}");
        assert!(defenders.portrait.is_some() && defenders.group_icon.is_some());
        assert!(!defenders.bullets.is_empty() && !defenders.abilities.is_empty());
        assert!(defenders.stats.len() >= 10);
        assert_eq!(defenders.group_colour, Some(0x269963));
        for element in super::ELEMENTS {
            for mode in crate::startpos::Mode::ALL {
                let units = catalog.default_retinue(element, mode);
                println!("{element} {}: {units:?}", mode.key());
                assert!(!units.is_empty(), "{element} {}", mode.key());
            }
        }
        assert_eq!(
            catalog.default_retinue("wood", crate::startpos::Mode::Romance),
            [
                "3k_main_unit_wood_ji_militia",
                "3k_main_unit_wood_ji_militia"
            ]
        );
        for name in [
            "ui_units_wood_3k_main_unit_wood_imperial_defenders.png",
            "ui_units_wood_large_3k_main_unit_wood_imperial_defenders_bobblehead.png",
        ] {
            let img = image::open(format!("/private/tmp/claude-501/-Users-catennacio--claude-spares-spare-HQ6kWw/4a94e25c-69a6-45ae-babf-1ada99c6a544/scratchpad/{name}"))?.to_rgba8();
            let mut out = image::RgbaImage::from_pixel(
                img.width(),
                img.height(),
                image::Rgba([20, 20, 30, 255]),
            );
            image::imageops::overlay(&mut out, &img, 0, 0);
            out.save(format!("/private/tmp/claude-501/-Users-catennacio--claude-spares-spare-HQ6kWw/4a94e25c-69a6-45ae-babf-1ada99c6a544/scratchpad/dark_{name}"))?;
            let alpha: Vec<u8> = img.pixels().map(|p| p[3]).collect();
            println!("{name}: max alpha {:?}", alpha.iter().max());
        }
        Ok(())
    }
}
