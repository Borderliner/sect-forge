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

pub(crate) struct Skill {
    pub title: String,
    pub description: String,
    pub icon: Option<(usize, String)>,
    pub rank: i64,
    levels: i64,
}

/// One line of a skill's effects, as the game's skill tooltip lists them.
pub(crate) struct SkillEffect {
    pub label: String,
    /// Pack index and path of the effect's icon.
    pub icon: Option<(usize, String)>,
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

    pub fn starting<'a>(
        &'a self,
        mode: Mode,
        project: &'a SkillTree,
    ) -> impl Iterator<Item = (&'a Node, &'a str)> {
        self.nodes(mode)
            .filter(|node| node.points() > 0)
            .map(move |node| (node, node.chosen(Some(project))))
    }
}

pub(crate) struct SkillCatalog {
    presets: Vec<Preset>,
    pub skills: BTreeMap<String, Skill>,
    /// Effects of each skill at each level.
    pub effects: BTreeMap<(String, i64), Vec<SkillEffect>>,
    pub links: Vec<Row>,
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
            let level = row["level"].as_i64().unwrap_or_default();
            levels
                .entry(field(&row, "skill_key").to_owned())
                .and_modify(|max: &mut i64| *max = (*max).max(level))
                .or_insert(level);
        }
        let skills: BTreeMap<_, _> = source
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
                        levels: levels.get(key).copied().unwrap_or(1).max(1),
                    },
                )
            })
            .collect();
        let mut nodes = BTreeMap::<String, Vec<Node>>::new();
        for row in source.effective(NODES, &["key"])? {
            nodes
                .entry(field(&row, "character_skill_node_set_key").into())
                .or_default()
                .push(Node { row });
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
                continue;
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
            presets.push(Preset {
                row,
                title,
                class,
                nodes,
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
        let links = source.effective(LINKS, &["parent_key", "child_key"])?;
        let effects = self.skill_effects(&source, overlays)?;
        Ok(SkillCatalog {
            presets,
            skills,
            effects,
            links,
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
    ) -> Result<BTreeMap<(String, i64), Vec<SkillEffect>>> {
        let mut labels = self.effect_labels();
        for pack in overlays {
            let mut files: Vec<_> = pack
                .files()
                .keys()
                .filter(|p| p.ends_with(".loc"))
                .collect();
            files.sort_unstable();
            for path in files {
                labels.extend(
                    localization(pack, path)?
                        .into_iter()
                        .filter(|(key, _)| key.starts_with("effects_description_")),
                );
            }
        }
        let packs: Vec<&Pack> = std::iter::once(self.pack.as_ref())
            .chain(overlays.iter().copied())
            .collect();
        let icons: BTreeMap<String, Option<(usize, String)>> = source
            .effective("effects", &["effect"])?
            .into_iter()
            .map(|row| {
                let path = format!("ui/campaign ui/effect_bundles/{}", field(&row, "icon"));
                let icon = packs
                    .iter()
                    .enumerate()
                    .filter(|(_, pack)| pack.file(&path, false).is_some())
                    .last()
                    .map(|(index, _)| (index, path));
                (field(&row, "effect").to_owned(), icon)
            })
            .collect();
        let mut effects = BTreeMap::<(String, i64), Vec<SkillEffect>>::new();
        for row in source.effective(
            "character_skill_level_to_effects_junctions",
            &["character_skill_key", "level", "effect_key"],
        )? {
            let effect = field(&row, "effect_key");
            let Some(template) = labels.get(&format!("effects_description_{effect}")) else {
                continue;
            };
            let value = row["value"].as_f64().unwrap_or_default() as f32;
            let Some(label) = super::ceo::format_effect(template, value, field(&row, "effect_scope"))
            else {
                continue;
            };
            let level = row["level"].as_i64().unwrap_or(1);
            let lines = effects
                .entry((field(&row, "character_skill_key").to_owned(), level))
                .or_default();
            if !lines.iter().any(|line| line.label == label) {
                lines.push(SkillEffect {
                    label,
                    icon: icons.get(effect).cloned().flatten(),
                });
            }
        }
        Ok(effects)
    }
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
    ) -> impl Iterator<Item = (&'a str, &'a Skill)> {
        let used: BTreeSet<&str> = preset
            .nodes(mode)
            .filter(|other| other.key() != node.key())
            .map(|other| other.chosen(project))
            .collect();
        self.available_skills[mode.index()]
            .iter()
            .filter_map(move |key| {
                let skill = self.skills.get(key)?;
                (!used.contains(key.as_str())
                    && skill.levels >= node.points()
                    && (node.points() == 0 || skill.rank == 0))
                    .then_some((key.as_str(), skill))
            })
    }

    pub fn resolve(&self, project: &SkillTree, mode: Mode) -> Result<&Preset> {
        let preset = self.preset(&project.preset, mode).with_context(|| {
            format!(
                "Skill tree {} is unavailable in {}. Choose a preset from the selected campaign.",
                project.preset,
                mode.label()
            )
        })?;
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
            ensure!(
                node.skill() == skill
                    || self
                        .choices(preset, node, Some(project), mode)
                        .any(|(key, _)| key == skill),
                "Skill {skill} is unavailable or duplicated in {}. Choose another skill for {key}.",
                mode.label()
            );
        }
        Ok(preset)
    }
}
