use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use rpfm_lib::files::{Container, pack::Pack};

use super::{Game, Localization, Row, field, localization, open_pack, rows};
use crate::{
    config::{CAMPAIGN, CLASSES, SkillTree},
    portraits::words,
    startpos::Mode,
    unlocks::Sources,
};

pub(crate) const SETS: &str = "character_skill_node_sets";
pub(crate) const NODES: &str = "character_skill_nodes";
pub(crate) const LINKS: &str = "character_skill_node_links";
const SKILLS: &str = "character_skills";
const LEVELS: &str = "character_skill_level_details";
const MODES: &str = "character_generation_template_game_mode_details";
const MAX_RANK: u8 = 10;

pub(crate) struct Skill {
    pub title: String,
    pub description: String,
    pub icon: Option<(usize, String)>,
    pub rank: i64,
    /// Personal battle abilities unlocked at any level of this skill.
    pub battle_abilities: BTreeSet<String>,
    levels: i64,
}

/// One line of a skill's effects, as the game's skill tooltip lists them.
pub(crate) struct SkillEffect {
    pub label: String,
    /// The condition the effect applies under, in the game's words: "(own retinue)".
    pub scope: Option<String>,
    /// Pack index and path of the effect's icon.
    pub icon: Option<(usize, String)>,
    /// The battle ability this effect grants, if any.
    pub ability: Option<String>,
    priority: i64,
}

/// A battle ability as the game's ability card describes it.
pub(crate) struct Ability {
    requires_effect_enabling: bool,
    pub title: String,
    /// The ability type, such as "Melee Attack".
    pub kind: String,
    pub icon: Option<(usize, String)>,
    /// When the ability can be used, such as "In melee".
    pub conditions: Vec<String>,
    /// Stat changes while active: the value as shown, and the stat's name.
    pub stats: Vec<(String, String)>,
    pub duration: Option<f64>,
    /// The cooldown, after the enabled mods but before the character's own bonuses.
    pub cooldown: Option<f64>,
    /// Uses per battle, when limited.
    pub uses: Option<i64>,
    /// Always on, rather than activated in battle.
    pub passive: bool,
}

pub(crate) struct Node {
    pub row: Row,
}

impl Node {
    pub fn key(&self) -> &str {
        field(&self.row, "key")
    }

    pub fn skill(&self) -> &str {
        field(&self.row, "character_skill_key")
    }

    pub fn points(&self) -> i64 {
        self.row["points_on_creation"].as_i64().unwrap_or_default()
    }

    pub fn starting_points(&self, project: Option<&SkillTree>) -> i64 {
        project
            .and_then(|tree| tree.starting_points.get(self.key()))
            .map_or_else(|| self.points(), |points| i64::from(*points))
    }

    pub fn visible(&self) -> bool {
        self.row["visible_in_ui"].as_bool() == Some(true)
    }

    pub fn position(&self) -> (f64, f64) {
        (
            self.row["tier"].as_f64().unwrap_or_default(),
            self.row["indent"].as_f64().unwrap_or_default(),
        )
    }

    pub fn chosen<'a>(&'a self, project: Option<&'a SkillTree>) -> &'a str {
        project
            .and_then(|tree| tree.replacements.get(self.key()))
            .map_or_else(|| self.skill(), String::as_str)
    }
}

pub(crate) struct Preset {
    pub row: Row,
    pub title: String,
    pub class: &'static str,
    nodes: Vec<Node>,
    links: Vec<Row>,
}

impl Preset {
    pub fn key(&self) -> &str {
        field(&self.row, "key")
    }

    pub fn nodes(&self, mode: Mode) -> impl Iterator<Item = &Node> {
        self.nodes
            .iter()
            .filter(move |node| available(&node.row, mode))
    }

    pub fn links(&self, mode: Mode) -> impl Iterator<Item = &Row> {
        let keys: BTreeSet<_> = self.nodes(mode).map(Node::key).collect();
        self.links.iter().filter(move |link| {
            keys.contains(field(link, "parent_key")) && keys.contains(field(link, "child_key"))
        })
    }

    pub fn prerequisites(&self, mode: Mode) -> BTreeMap<&str, Prerequisites<'_>> {
        let nodes: BTreeMap<_, _> = self.nodes(mode).map(|node| (node.key(), node)).collect();
        let mut rules = BTreeMap::<_, Prerequisites>::new();
        for link in self.links(mode) {
            let parent = field(link, "parent_key");
            let child = field(link, "child_key");
            let rule = rules.entry(child).or_default();
            if field(link, "link_type") == "SUBSET_REQUIRED" {
                rule.alternatives.insert(parent);
                rule.minimum = nodes[child].row["required_num_parents"]
                    .as_u64()
                    .unwrap_or_default() as usize;
                if nodes[parent].row["can_meet_parent_requirment_with_children"].as_bool()
                    == Some(true)
                {
                    let rule = rules.entry(parent).or_default();
                    rule.alternatives.insert(child);
                    rule.minimum = nodes[parent].row["required_num_parents"]
                        .as_u64()
                        .unwrap_or_default() as usize;
                }
            } else {
                rule.required.insert(parent);
            }
        }
        rules
    }

    pub fn starting<'a>(
        &'a self,
        mode: Mode,
        project: &'a SkillTree,
    ) -> impl Iterator<Item = (&'a Node, &'a str)> {
        self.nodes(mode)
            .filter(|node| node.starting_points(Some(project)) > 0)
            .map(move |node| (node, node.chosen(Some(project))))
    }
}

#[derive(Default)]
pub(crate) struct Prerequisites<'a> {
    pub required: BTreeSet<&'a str>,
    pub alternatives: BTreeSet<&'a str>,
    pub minimum: usize,
}

impl Prerequisites<'_> {
    pub(crate) fn met(&self, learned: &BTreeSet<&str>) -> bool {
        self.required.is_subset(learned)
            && self.alternatives.intersection(learned).count() >= self.minimum
    }
}

pub(crate) struct SkillCatalog {
    presets: Vec<Preset>,
    pub skills: BTreeMap<String, Skill>,
    /// Effects of each skill at each level.
    pub effects: BTreeMap<(String, i64), Vec<SkillEffect>>,
    /// Battle abilities granted through skill effects.
    pub abilities: BTreeMap<String, Ability>,
    available_skills: [BTreeSet<String>; 2],
    defaults: BTreeMap<(String, &'static str), String>,
}

fn available(row: &Row, mode: Mode) -> bool {
    matches!(field(row, "campaign_key"), "" | CAMPAIGN)
        && field(row, "faction_key").is_empty()
        && matches!(field(row, "subculture"), "" | "3k_main_chinese")
        && (field(row, "game_mode").is_empty() || field(row, "game_mode") == mode.key())
}

fn skill_labels(game: &Game, overlays: &[&Pack]) -> Result<Localization> {
    let path = format!("text/db/{SKILLS}__.loc");
    let mut loc = localization(&game.pack, &path)
        .or_else(|_| localization(&open_pack(&game.local_en)?, &path))
        .unwrap_or_default();
    for pack in overlays {
        let mut files: Vec<_> = pack
            .files()
            .keys()
            .filter(|p| p.ends_with(".loc"))
            .collect();
        files.sort_unstable();
        for path in files {
            loc.extend(
                localization(pack, path)?
                    .into_iter()
                    .filter(|(key, _)| key.starts_with("character_skills_")),
            );
        }
    }
    Ok(loc)
}

impl Game {
    pub(crate) fn skill_trees(&self, overlays: &[&Pack]) -> Result<SkillCatalog> {
        let source = Sources::new(&self.pack, overlays.iter().copied());
        let names = self.relationship_labels(overlays.iter().copied())?;
        let recruits = super::historical_officers::catalog(&source, &names)?;
        let labels = skill_labels(self, overlays)?;
        let mut historical = BTreeMap::new();
        for row in source.effective(MODES, &["character_generation_template", "game_mode"])? {
            if let Some(officer) = recruits.get(field(&row, "character_generation_template")) {
                historical.insert(field(&row, "skill_set_override").to_owned(), officer);
            }
        }
        let mut defaults: BTreeMap<(String, &'static str), String> = BTreeMap::new();
        let retail = rows(&self.pack, MODES)?;
        for (subtype, _, ..) in CLASSES {
            let element = subtype.trim_start_matches("3k_general_");
            let generic = format!("3k_main_template_generic_{element}_minister_normal_m_hero");
            for mode in Mode::ALL {
                if let Some(row) = retail.iter().find(|row| {
                    field(row, "character_generation_template") == generic
                        && field(row, "game_mode") == mode.key()
                }) {
                    defaults.insert(
                        (subtype.into(), mode.key()),
                        field(row, "skill_set_override").into(),
                    );
                }
            }
        }
        let mut levels = BTreeMap::new();
        for row in source.effective(
            LEVELS,
            &[
                "skill_key",
                "level",
                "campaign_key",
                "faction_key",
                "subculture_key",
            ],
        )? {
            if !matches!(field(&row, "campaign_key"), "" | CAMPAIGN)
                || !field(&row, "faction_key").is_empty()
                || !matches!(field(&row, "subculture_key"), "" | "3k_main_chinese")
            {
                continue;
            }
            let level = row["level"].as_i64().unwrap_or_default();
            levels
                .entry(field(&row, "skill_key").to_owned())
                .and_modify(|max: &mut i64| *max = (*max).max(level))
                .or_insert(level);
        }
        let mut skills: BTreeMap<_, _> = source
            .effective(SKILLS, &["key"])?
            .into_iter()
            .map(|r| {
                let key = field(&r, "key");
                let label = |column: &str| {
                    labels
                        .get(&format!("character_skills_{column}_{key}"))
                        .filter(|value| !value.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| field(&r, column).into())
                };
                let title = label("localised_name");
                let image = field(&r, "image_path");
                let icon = format!("ui/campaign ui/skills/{image}.png");
                let icon = std::iter::once(self.pack.as_ref())
                    .chain(overlays.iter().copied())
                    .enumerate()
                    .filter(|(_, pack)| pack.file(&icon, false).is_some())
                    .last()
                    .map(|(index, _)| (index, icon));
                (
                    key.to_owned(),
                    Skill {
                        title: if title.trim().is_empty() {
                            words(key)
                        } else {
                            title
                        },
                        description: label("localised_description"),
                        icon,
                        rank: r["unlocked_at_rank"].as_i64().unwrap_or_default(),
                        battle_abilities: BTreeSet::new(),
                        levels: levels.get(key).copied().unwrap_or(1).max(1),
                    },
                )
            })
            .collect();
        let mut nodes = BTreeMap::<String, Vec<Node>>::new();
        let mut node_sets = BTreeMap::new();
        for row in source.effective(NODES, &["key"])? {
            let preset = field(&row, "character_skill_node_set_key").to_owned();
            node_sets.insert(field(&row, "key").to_owned(), preset.clone());
            nodes.entry(preset).or_default().push(Node { row });
        }
        let mut links = BTreeMap::<_, Vec<_>>::new();
        for row in source.effective(LINKS, &["parent_key", "child_key"])? {
            if let Some(preset) = node_sets.get(field(&row, "child_key"))
                && node_sets.get(field(&row, "parent_key")) == Some(preset)
            {
                links.entry(preset.clone()).or_default().push(row);
            }
        }
        let mut presets = Vec::new();
        for row in source.effective(SETS, &["key"])? {
            let key = field(&row, "key");
            let donor = historical.get(key).copied();
            let generic = defaults.iter().find(|(_, default)| *default == key);
            let subtype = generic
                .map(|((subtype, _), _)| subtype.as_str())
                .or_else(|| donor.map(|officer| officer.subtype.as_str()))
                .unwrap_or_else(|| field(&row, "agent_subtype_key"));
            let Some(class) = CLASSES.iter().find(|c| c.0 == subtype).map(|c| c.1) else {
                continue;
            };
            let title = if generic.is_some() {
                format!("Generic {class}")
            } else if let Some(officer) = donor {
                officer.name.clone()
            } else {
                words(key.trim_start_matches("3k_main_skillset_"))
            };
            let Some(mut nodes) = nodes.remove(key) else {
                continue;
            };
            nodes.sort_by(|a, b| {
                let (at, ai) = a.position();
                let (bt, bi) = b.position();
                at.total_cmp(&bt)
                    .then_with(|| ai.total_cmp(&bi))
                    .then_with(|| a.key().cmp(b.key()))
            });
            let links = links.remove(key).unwrap_or_default();
            presets.push(Preset {
                row,
                title,
                class,
                nodes,
                links,
            });
        }
        presets.sort_by_cached_key(|preset| (preset.title.to_lowercase(), preset.key().to_owned()));
        let mut available_skills = std::array::from_fn(|_| BTreeSet::new());
        for mode in Mode::ALL {
            for preset in presets.iter().filter(|p| usable(p, mode)) {
                available_skills[mode.index()].extend(
                    preset
                        .nodes(mode)
                        .filter(|n| n.visible())
                        .map(|n| n.skill().to_owned()),
                );
            }
        }
        let abilities = self.abilities(&source, overlays)?;
        let effects = self.skill_effects(&source, overlays, &abilities, &mut skills)?;
        Ok(SkillCatalog {
            presets,
            skills,
            effects,
            abilities,
            available_skills,
            defaults,
        })
    }
}

impl Game {
    /// Readable effect lines, with icons, for every skill level.
    fn skill_effects(
        &self,
        source: &Sources,
        overlays: &[&Pack],
        abilities: &BTreeMap<String, Ability>,
        skills: &mut BTreeMap<String, Skill>,
    ) -> Result<BTreeMap<(String, i64), Vec<SkillEffect>>> {
        let mut enables = BTreeMap::<String, Vec<&str>>::new();
        for row in source.effective(
            "effect_bonus_value_unit_ability_junctions",
            &["effect", "bonus_value_id", "unit_ability"],
        )? {
            if field(&row, "bonus_value_id") == "enable"
                && let Some((key, _)) = abilities.get_key_value(field(&row, "unit_ability"))
            {
                enables
                    .entry(field(&row, "effect").to_owned())
                    .or_default()
                    .push(key);
            }
        }
        let mut labels = self.effect_labels();
        for path in [super::ceo::SCOPE_LOC, super::ceo::REPLACEMENT_LOC] {
            labels.extend(
                localization(&self.pack, path)
                    .or_else(|_| localization(&open_pack(&self.local_en)?, path))
                    .unwrap_or_default(),
            );
        }
        for pack in overlays {
            let mut files: Vec<_> = pack
                .files()
                .keys()
                .filter(|p| p.ends_with(".loc"))
                .collect();
            files.sort_unstable();
            for path in files {
                labels.extend(localization(pack, path)?.into_iter().filter(|(key, _)| {
                    key.starts_with("effects_description_")
                        || key.starts_with("campaign_effect_scopes_")
                        || key.starts_with("ui_text_replacements_")
                }));
            }
        }
        let packs: Vec<&Pack> = std::iter::once(self.pack.as_ref())
            .chain(overlays.iter().copied())
            .collect();
        let icons: BTreeMap<String, (Option<(usize, String)>, i64)> = source
            .effective("effects", &["effect"])?
            .into_iter()
            .map(|row| {
                let path = format!("ui/campaign ui/effect_bundles/{}", field(&row, "icon"));
                let icon = locate(&packs, path);
                let priority = row["priority"].as_i64().unwrap_or_default();
                (field(&row, "effect").to_owned(), (icon, priority))
            })
            .collect();
        let mut effects = BTreeMap::<(String, i64), Vec<SkillEffect>>::new();
        for row in source.effective(
            "character_skill_level_to_effects_junctions",
            &["character_skill_key", "level", "effect_key"],
        )? {
            let effect = field(&row, "effect_key");
            let granted = enables.get(effect).map_or(&[][..], Vec::as_slice);
            // Unit eligibility must survive missing translations and hidden tooltip lines.
            // Shared generic units can only safely receive effect-gated abilities.
            if field(&row, "effect_scope") == "character_to_character_own"
                && let Some(skill) = skills.get_mut(field(&row, "character_skill_key"))
            {
                for &key in granted {
                    if abilities[key].requires_effect_enabling {
                        skill.battle_abilities.insert(key.to_owned());
                    }
                }
            }
            let Some(template) = labels.get(&format!("effects_description_{effect}")) else {
                continue;
            };
            let value = row["value"].as_f64().unwrap_or_default() as f32;
            let Some(line) = super::ceo::effect_line(
                template,
                value,
                field(&row, "effect_scope"),
                &labels,
                None,
            ) else {
                continue;
            };
            let (label, scope) = (line.label, line.scope);
            let level = row["level"].as_i64().unwrap_or(1);
            let lines = effects
                .entry((field(&row, "character_skill_key").to_owned(), level))
                .or_default();
            if !lines
                .iter()
                .any(|line| line.label == label && line.scope == scope)
            {
                let (icon, priority) = icons.get(effect).cloned().unwrap_or((None, 0));
                let ability = granted.last().map(|key| (*key).to_owned());
                // As in the game, an ability line shows the ability's own icon.
                let icon = ability
                    .as_ref()
                    .and_then(|key| abilities.get(key))
                    .and_then(|ability| ability.icon.clone())
                    .or(icon);
                lines.push(SkillEffect {
                    label,
                    scope,
                    icon,
                    ability,
                    priority,
                });
            }
        }
        // The game lists a skill's effects by their priority.
        for lines in effects.values_mut() {
            lines.sort_by_key(|line| line.priority);
        }
        Ok(effects)
    }

    /// Battle abilities with the details the game's ability card shows.
    fn abilities(&self, source: &Sources, overlays: &[&Pack]) -> Result<BTreeMap<String, Ability>> {
        let mut labels = Localization::new();
        for table in [
            "unit_abilities",
            "unit_ability_types",
            "special_ability_invalid_usage_flags",
            "unit_stat_localisations",
        ] {
            let path = format!("text/db/{table}__.loc");
            labels.extend(
                localization(&self.pack, &path)
                    .or_else(|_| localization(&open_pack(&self.local_en)?, &path))
                    .unwrap_or_default(),
            );
        }
        for pack in overlays {
            let mut files: Vec<_> = pack
                .files()
                .keys()
                .filter(|p| p.ends_with(".loc"))
                .collect();
            files.sort_unstable();
            for path in files {
                labels.extend(localization(pack, path)?.into_iter().filter(|(key, _)| {
                    key.starts_with("unit_abilit")
                        || key.starts_with("special_ability_invalid_usage_flags_")
                        || key.starts_with("unit_stat_localisations_")
                }));
            }
        }
        let text = |key: String| labels.get(&key).filter(|v| !v.trim().is_empty()).cloned();
        let packs: Vec<&Pack> = std::iter::once(self.pack.as_ref())
            .chain(overlays.iter().copied())
            .collect();
        let types: BTreeMap<String, Row> = source
            .effective("unit_ability_types", &["key"])?
            .into_iter()
            .map(|row| (field(&row, "key").to_owned(), row))
            .collect();
        let specials: BTreeMap<String, Row> = source
            .effective("unit_special_abilities", &["key"])?
            .into_iter()
            .map(|row| (field(&row, "key").to_owned(), row))
            .collect();
        let mut phases = BTreeMap::<String, Vec<(i64, String)>>::new();
        for row in source.effective(
            "special_ability_to_special_ability_phase_junctions",
            &["special_ability", "phase"],
        )? {
            phases
                .entry(field(&row, "special_ability").to_owned())
                .or_default()
                .push((
                    row["order"].as_i64().unwrap_or_default(),
                    field(&row, "phase").to_owned(),
                ));
        }
        let phase_rows: BTreeMap<String, Row> = source
            .effective("special_ability_phases", &["id"])?
            .into_iter()
            .map(|row| (field(&row, "id").to_owned(), row))
            .collect();
        let mut stats = BTreeMap::<String, Vec<Row>>::new();
        for row in source.effective("special_ability_phase_stat_effects", &["phase", "stat"])? {
            stats
                .entry(field(&row, "phase").to_owned())
                .or_default()
                .push(row);
        }
        let mut flags = BTreeMap::<String, Vec<String>>::new();
        for row in source.effective(
            "special_ability_to_invalid_usage_flags",
            &["special_ability", "invalid_usage_flag"],
        )? {
            let flag = field(&row, "invalid_usage_flag");
            if let Some(label) = text(format!(
                "special_ability_invalid_usage_flags_alt_description_{flag}"
            )) {
                flags
                    .entry(field(&row, "special_ability").to_owned())
                    .or_default()
                    .push(label);
            }
        }
        let mut abilities = BTreeMap::new();
        for row in source.effective("unit_abilities", &["key"])? {
            let key = field(&row, "key");
            let kind_key = field(&row, "type");
            let kind = types.get(kind_key);
            let icon = kind
                .map(|kind| field(kind, "icon_path").to_owned())
                .filter(|path| !path.is_empty())
                .and_then(|path| locate(&packs, path));
            let special = specials.get(key);
            let mut order = phases.remove(key).unwrap_or_default();
            order.sort();
            let mut lines = Vec::new();
            for (_, phase) in &order {
                for stat in stats.get(phase).into_iter().flatten() {
                    let name = field(stat, "stat");
                    let value = stat["value"].as_f64().unwrap_or_default();
                    let shown = if field(stat, "how") == "mult" {
                        format!("{:+}%", ((value - 1.) * 100.).round())
                    } else {
                        format!("{value:+}")
                    };
                    let label = text(format!("unit_stat_localisations_onscreen_name_{name}"))
                        .unwrap_or_else(|| {
                            words(
                                name.trim_start_matches("scalar_")
                                    .trim_start_matches("stat_"),
                            )
                        });
                    lines.push((shown, label));
                }
            }
            let duration = special
                .and_then(|s| s["active_time"].as_f64())
                .filter(|t| *t > 0.)
                .or_else(|| {
                    order
                        .first()
                        .and_then(|(_, phase)| phase_rows.get(phase))
                        .and_then(|p| p["duration"].as_f64())
                        .filter(|t| *t > 0.)
                });
            abilities.insert(
                key.to_owned(),
                Ability {
                    requires_effect_enabling: row["requires_effect_enabling"].as_bool()
                        == Some(true),
                    title: text(format!("unit_abilities_onscreen_name_{key}"))
                        .unwrap_or_else(|| words(key)),
                    kind: text(format!("unit_ability_types_onscreen_name_{kind_key}"))
                        .unwrap_or_default(),
                    icon,
                    conditions: flags.remove(key).unwrap_or_default(),
                    stats: lines,
                    duration,
                    cooldown: special
                        .and_then(|s| s["recharge_time"].as_f64())
                        .filter(|t| *t > 0.),
                    uses: special
                        .and_then(|s| s["num_uses"].as_i64())
                        .filter(|uses| *uses > 0),
                    passive: special
                        .and_then(|s| s["passive"].as_bool())
                        .unwrap_or(false),
                },
            );
        }
        Ok(abilities)
    }
}

/// The last pack (overlays win) that holds `path`, with its index.
fn locate(packs: &[&Pack], path: String) -> Option<(usize, String)> {
    packs
        .iter()
        .enumerate()
        .filter(|(_, pack)| pack.file(&path, false).is_some())
        .last()
        .map(|(index, _)| (index, path))
}

fn usable(tree: &Preset, mode: Mode) -> bool {
    available(&tree.row, mode) && tree.nodes(mode).any(Node::visible)
}

impl SkillCatalog {
    pub fn presets(&self, mode: Mode) -> impl Iterator<Item = &Preset> {
        self.presets.iter().filter(move |p| usable(p, mode))
    }

    pub fn default_preset(&self, subtype: &str, mode: Mode) -> Option<&Preset> {
        self.presets(mode).find(|p| {
            self.defaults
                .get(&(subtype.into(), mode.key()))
                .is_some_and(|key| key == p.key())
        })
    }

    /// A skill's effects at a level, falling back to its first level.
    pub fn effects_at(&self, skill: &str, level: i64) -> &[SkillEffect] {
        self.effects
            .get(&(skill.to_owned(), level.max(1)))
            .or_else(|| self.effects.get(&(skill.to_owned(), 1)))
            .map_or(&[], Vec::as_slice)
    }

    pub fn preset(&self, key: &str, mode: Mode) -> Option<&Preset> {
        self.presets(mode).find(|p| p.key() == key)
    }

    pub fn choices<'a>(
        &'a self,
        preset: &'a Preset,
        node: &'a Node,
        project: Option<&'a SkillTree>,
        mode: Mode,
        starting_rank: u8,
    ) -> impl Iterator<Item = (&'a str, &'a Skill)> {
        let used: BTreeSet<&str> = preset
            .nodes(mode)
            .filter(|other| other.key() != node.key())
            .map(|other| other.chosen(project))
            .collect();
        let reachable = self.reachable(preset, project, mode, Some(node.key()));
        self.available_skills[mode.index()]
            .iter()
            .filter_map(move |key| {
                let skill = self.skills.get(key)?;
                (!used.contains(key.as_str())
                    && Self::swap_issue(node, project, skill, starting_rank, &reachable).is_none())
                .then_some((key.as_str(), skill))
            })
    }

    // At maximum rank, start with the skills the campaign grants and follow every
    // available path. A node under consideration may use any otherwise valid skill.
    fn reachable<'a>(
        &self,
        preset: &'a Preset,
        project: Option<&SkillTree>,
        mode: Mode,
        edited_node: Option<&str>,
    ) -> BTreeSet<&'a str> {
        let rules = preset.prerequisites(mode);
        let mut learned: BTreeSet<_> = preset
            .nodes(mode)
            .filter(|node| node.starting_points(project) > 0)
            .map(Node::key)
            .collect();
        loop {
            let next: Vec<_> = preset
                .nodes(mode)
                .filter(|node| {
                    !learned.contains(node.key())
                        && (edited_node == Some(node.key())
                            || self
                                .skills
                                .get(node.chosen(project))
                                .is_some_and(|skill| skill.rank < i64::from(MAX_RANK)))
                        && rules.get(node.key()).is_none_or(|rule| rule.met(&learned))
                })
                .map(Node::key)
                .collect();
            if next.is_empty() {
                return learned;
            }
            learned.extend(next);
        }
    }

    fn swap_issue(
        node: &Node,
        project: Option<&SkillTree>,
        skill: &Skill,
        starting_rank: u8,
        reachable: &BTreeSet<&str>,
    ) -> Option<&'static str> {
        let points = node.starting_points(project);
        if skill.levels < points {
            Some("the skill has fewer levels than the slot's starting points")
        } else if skill.rank >= i64::from(MAX_RANK) {
            Some("the skill's rank requirement exceeds the campaign maximum")
        } else if points > 0 && skill.rank >= i64::from(starting_rank) {
            Some("the character's starting rank is below the skill's requirement")
        } else if !reachable.contains(node.key()) {
            Some("the slot cannot be unlocked through this tree's linked prerequisites")
        } else {
            None
        }
    }

    pub fn resolve(&self, project: &SkillTree, mode: Mode, starting_rank: u8) -> Result<&Preset> {
        let preset = self.preset(&project.preset, mode).with_context(|| {
            format!(
                "Skill tree {} is unavailable in {}. Choose a preset from the selected campaign.",
                project.preset,
                mode.label()
            )
        })?;
        for key in project.starting_points.keys() {
            let node = preset
                .nodes(mode)
                .find(|node| node.key() == key)
                .with_context(|| {
                    format!(
                        "Starting skill slot {key} is unavailable in {}.",
                        mode.label()
                    )
                })?;
            let skill = self
                .skills
                .get(node.chosen(Some(project)))
                .context("Unknown starting skill")?;
            ensure!(
                node.starting_points(Some(project)) <= skill.levels,
                "The starting skill {} has too many points.",
                skill.title
            );
        }
        if project.replacements.is_empty() {
            return Ok(preset);
        }
        let reachable = self.reachable(preset, Some(project), mode, None);
        for (key, skill) in &project.replacements {
            let node = preset
                .nodes(mode)
                .find(|n| n.visible() && n.key() == key)
                .with_context(|| {
                    format!(
                        "Skill slot {key} is unavailable in {}. Reset or choose the tree again.",
                        mode.label()
                    )
                })?;
            if node.skill() == skill {
                continue;
            }
            let chosen = self
                .skills
                .get(skill)
                .filter(|_| self.available_skills[mode.index()].contains(skill))
                .with_context(|| format!("Skill {skill} is unavailable in {}.", mode.label()))?;
            ensure!(
                !preset
                    .nodes(mode)
                    .any(|other| other.key() != key && other.chosen(Some(project)) == skill),
                "{} is already used elsewhere in this {} tree.",
                chosen.title,
                mode.label(),
            );
            if let Some(reason) =
                Self::swap_issue(node, Some(project), chosen, starting_rank, &reachable)
            {
                anyhow::bail!(
                    "Cannot place {} in {} slot {key}: {reason}.",
                    chosen.title,
                    mode.label()
                );
            }
        }
        Ok(preset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(value: serde_json::Value) -> Row {
        value.as_object().unwrap().clone()
    }

    fn fixture() -> SkillCatalog {
        let nodes = [
            ("starter", 1, "", 1, false),
            ("branch", 0, "", 2, false),
            ("extra", 0, "romance", 0, false),
            ("isolated", 0, "", 1, true),
            ("isolated_child", 0, "", 1, false),
            ("backtrack", 0, "", 1, true),
        ]
        .map(|(key, starting, mode, minimum, can_use_children)| Node {
            row: row(json!({
                "key": key,
                "character_skill_key": key,
                "points_on_creation": starting,
                "game_mode": mode,
                "visible_in_ui": true,
                "required_num_parents": minimum,
                "can_meet_parent_requirment_with_children": can_use_children,
            })),
        });
        let links = [
            ("extra", "branch"),
            ("starter", "branch"),
            ("isolated", "isolated_child"),
            ("backtrack", "starter"),
        ]
        .map(|(parent, child)| {
            row(json!({
                "parent_key": parent,
                "child_key": child,
                "link_type": "SUBSET_REQUIRED",
            }))
        });
        let skills: BTreeMap<_, _> = nodes
            .iter()
            .map(|node| (node.skill(), 0))
            .chain([("replace_at_rank_two", 1), ("beyond_max_rank", 10)])
            .map(|(key, rank)| {
                (
                    key.into(),
                    Skill {
                        title: key.into(),
                        description: String::new(),
                        icon: None,
                        rank,
                        battle_abilities: BTreeSet::new(),
                        levels: 1,
                    },
                )
            })
            .collect();
        SkillCatalog {
            presets: vec![Preset {
                row: row(json!({"key": "preset"})),
                title: "Test preset".into(),
                class: "Champion",
                nodes: nodes.into(),
                links: links.into(),
            }],
            available_skills: std::array::from_fn(|_| skills.keys().cloned().collect()),
            skills,
            effects: BTreeMap::new(),
            abilities: BTreeMap::new(),
            defaults: BTreeMap::new(),
        }
    }

    #[test]
    fn picker_and_export_use_the_same_rank_and_link_checks() {
        let catalog = fixture();
        let preset = &catalog.presets[0];
        for (slot, mode, rank, check) in [
            ("starter", Mode::Romance, 1, Some("starting rank")),
            ("starter", Mode::Romance, 2, None),
            ("branch", Mode::Romance, 1, None),
            ("branch", Mode::Historical, 1, Some("linked prerequisites")),
            ("backtrack", Mode::Historical, 1, None),
            ("isolated", Mode::Romance, 1, Some("linked prerequisites")),
        ] {
            let node = preset.nodes(mode).find(|node| node.key() == slot).unwrap();
            let replacement = "replace_at_rank_two";
            let options = catalog
                .choices(preset, node, None, mode, rank)
                .map(|(key, _)| key)
                .collect::<BTreeSet<_>>();
            assert!(!options.contains("beyond_max_rank"));
            assert_eq!(
                options.contains(replacement),
                check.is_none(),
                "{slot} {mode:?}"
            );
            let project = SkillTree {
                preset: "preset".into(),
                replacements: BTreeMap::from([(slot.into(), replacement.into())]),
                starting_points: BTreeMap::new(),
            };
            let result = catalog.resolve(&project, mode, rank);
            if let Some(message) = check {
                assert!(result.err().unwrap().to_string().contains(message));
            } else {
                assert!(result.is_ok(), "{slot} {mode:?}");
            }
        }
    }
}
