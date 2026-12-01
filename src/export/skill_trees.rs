use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use rpfm_lib::files::pack::Pack;

use crate::{
    caab::{Edit, integer},
    config::{CharacterBuild, SkillTree},
    game::{
        self, Row, db_path, field, set,
        skills::{self, Preset, SkillCatalog},
    },
    startpos::Mode,
    trom,
};

#[derive(Default)]
pub(super) struct SkillTrees {
    sets: Vec<Row>,
    nodes: Vec<Row>,
    links: Vec<Row>,
}

pub(super) fn tree_key(character: &str, mode: Mode) -> String {
    format!("{character}_skills_{}", mode.key())
}

pub(super) fn assign(row: &mut Row, character: &str, build: &CharacterBuild, mode: Mode) {
    if build.skill_trees.contains_key(&mode) {
        set(row, "skill_set_override", tree_key(character, mode));
    }
}

impl SkillTrees {
    pub fn copy(
        &mut self,
        catalog: &SkillCatalog,
        build: &CharacterBuild,
        character: &str,
    ) -> Result<()> {
        for (&mode, project) in &build.skill_trees {
            let preset = catalog
                .resolve(project, mode)
                .with_context(|| format!("Set {character}'s {} skill tree", mode.label()))?;
            let key = tree_key(character, mode);
            let mut set_row = preset.row.clone();
            set(&mut set_row, "key", key.as_str());
            // Generation templates and the founder record reference these sets directly.
            // Leaving the subtype empty prevents them from becoming class fallback trees.
            set(&mut set_row, "agent_subtype_key", "");
            set(&mut set_row, "game_mode", mode.key());
            self.sets.push(set_row);
            let mut ids = BTreeMap::new();
            for (index, node) in preset.nodes(mode).enumerate() {
                let mut row = node.row.clone();
                let id = format!("{key}_{index}");
                set(&mut row, "key", id.as_str());
                set(&mut row, "character_skill_node_set_key", key.as_str());
                set(&mut row, "character_skill_key", node.chosen(Some(project)));
                set(
                    &mut row,
                    "points_on_creation",
                    node.starting_points(Some(project)),
                );
                ids.insert(node.key(), id);
                self.nodes.push(row);
            }
            for link in &catalog.links {
                let (Some(parent), Some(child)) = (
                    ids.get(field(link, "parent_key")),
                    ids.get(field(link, "child_key")),
                ) else {
                    continue;
                };
                let mut row = link.clone();
                set(&mut row, "parent_key", parent.as_str());
                set(&mut row, "child_key", child.as_str());
                self.links.push(row);
            }
        }
        Ok(())
    }

    pub fn write(self, retail: &Pack, pack: &mut Pack, faction: &str) -> Result<()> {
        for (table, rows) in [
            (skills::SETS, self.sets),
            (skills::NODES, self.nodes),
            (skills::LINKS, self.links),
        ] {
            game::add_rows_like(
                pack,
                table,
                faction,
                rows,
                retail,
                &db_path(table, "data__"),
            )?;
        }
        Ok(())
    }
}

pub(super) fn patch_founder(
    bytes: &[u8],
    character: &str,
    mode: Mode,
    preset: &Preset,
    project: &SkillTree,
) -> Result<Vec<u8>> {
    let (frontend, world) = trom::campaign_documents(bytes)?;
    let founder = world.record("PERSISTENT_CHARACTER", 10, character)?;
    let skills = world.one(founder, "CAMPAIGN_SKILLS")?;
    let fields = skills.fields();
    let set = fields.get(1).context("Missing founder skill set")?;
    ensure!(world.text(set).is_some(), "Invalid founder skill set");
    let block = world.one(skills, "CAMPAIGN_SKILLS_BLOCK")?;
    let mut edit = Edit::new(&world);
    edit.replace_text(set, &tree_key(character, mode));
    let mut learned = Vec::new();
    for (node, skill) in preset.starting(mode, project) {
        let (tier, indent) = node.position();
        ensure!(
            tier >= 0. && tier.fract() == 0.,
            "Invalid starting skill tier"
        );
        let mut row = edit.text_reference(skill);
        row.extend(integer(tier as u32));
        row.push(0x0a); // CAAB 32-bit float
        row.extend((indent as f32).to_le_bytes());
        row.extend(integer(u32::try_from(node.starting_points(Some(project)))?));
        learned.push(row);
    }
    let learned = edit.array_like(block, &learned)?;
    edit.replace(block, learned);
    trom::finish_campaign(Edit::new(&frontend), edit)
}
