use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use rpfm_lib::files::pack::Pack;

use crate::{
    caab::{Edit, integer},
    config::{CAMPAIGN, CharacterBuild, SkillTree},
    game::{
        self, Row, db_path, field, set,
        skills::{self, Preset, SkillCatalog},
    },
    startpos::Mode,
    trom,
    unlocks::Sources,
};

#[derive(Debug)]
pub(super) struct OpeningSkills {
    pub unspent: u8,
    pub purchases: Vec<(String, i64)>,
}

pub(super) type OpeningSkillPlans = BTreeMap<String, BTreeMap<Mode, OpeningSkills>>;

const UNIT_ABILITIES: &str = "land_units_to_unit_abilites_junctions";

#[derive(Default)]
pub(super) struct SkillTrees {
    sets: Vec<Row>,
    nodes: Vec<Row>,
    links: Vec<Row>,
    unit_abilities: BTreeMap<String, BTreeSet<String>>,
    pub opening: OpeningSkillPlans,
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
        starting_rank: u8,
        original_balances: BTreeMap<Mode, (u8, u8)>,
    ) -> Result<()> {
        for (&mode, project) in &build.skill_trees {
            let preset = catalog
                .resolve(project, mode, starting_rank)
                .with_context(|| format!("Set {character}'s {} skill tree", mode.label()))?;
            let key = tree_key(character, mode);
            let plan = original_balances.get(&mode).and_then(|&(budget, unspent)| {
                opening_points(
                    preset,
                    catalog,
                    project,
                    mode,
                    starting_rank,
                    budget,
                    unspent,
                )
            });
            let mut set_row = preset.row.clone();
            set(&mut set_row, "key", key.as_str());
            // Generation templates and the founder record reference these sets directly.
            // Leaving the subtype empty prevents them from becoming class fallback trees.
            set(&mut set_row, "agent_subtype_key", "");
            set(&mut set_row, "game_mode", mode.key());
            self.sets.push(set_row);
            let mut ids = BTreeMap::new();
            let unit = mode.generic_unit(build.element());
            for (index, node) in preset.nodes(mode).enumerate() {
                let mut row = node.row.clone();
                let id = format!("{key}_{index}");
                set(&mut row, "key", id.as_str());
                set(&mut row, "character_skill_node_set_key", key.as_str());
                let chosen = node.chosen(Some(project));
                set(&mut row, "character_skill_key", chosen);
                // Include later unlocks as well as the character's opening skills.
                if let Some(skill) = catalog.skills.get(chosen)
                    && !skill.battle_abilities.is_empty()
                {
                    self.unit_abilities
                        .entry(unit.clone())
                        .or_default()
                        .extend(skill.battle_abilities.iter().cloned());
                }
                set(
                    &mut row,
                    "points_on_creation",
                    plan.as_ref().map_or_else(
                        || node.starting_points(Some(project)),
                        |(initial, _)| initial[node.key()],
                    ),
                );
                ids.insert(node.key(), id);
                self.nodes.push(row);
            }
            for link in preset.links(mode) {
                let parent = &ids[field(link, "parent_key")];
                let child = &ids[field(link, "child_key")];
                let mut row = link.clone();
                set(&mut row, "parent_key", parent.as_str());
                set(&mut row, "child_key", child.as_str());
                self.links.push(row);
            }
            if let Some((_, plan)) = plan {
                self.opening
                    .entry(character.into())
                    .or_default()
                    .insert(mode, plan);
            }
        }
        Ok(())
    }

    // A learned skill enables its effect, but the battle UI also requires the
    // corresponding land unit to list the ability. Preserve existing mod links.
    fn missing_abilities(&self, sources: &Sources<'_>) -> Result<Vec<Row>> {
        if self.unit_abilities.is_empty() {
            return Ok(Vec::new());
        }
        let units = sources.effective("main_units", &["unit"])?;
        let mut missing = BTreeSet::new();
        for (unit, abilities) in &self.unit_abilities {
            let land = units
                .iter()
                .find(|row| field(row, "unit") == unit)
                .map(|row| field(row, "land_unit"))
                .filter(|land| !land.is_empty())
                .with_context(|| format!("Missing battle unit for {unit}"))?;
            missing.extend(abilities.iter().map(|ability| (land, ability.as_str())));
        }
        let existing = sources.effective(UNIT_ABILITIES, &["ability", "land_unit"])?;
        for row in &existing {
            missing.remove(&(field(row, "land_unit"), field(row, "ability")));
        }
        Ok(missing
            .into_iter()
            .map(|(unit, ability)| {
                super::row! { "land_unit": unit, "ability": ability }
            })
            .collect())
    }

    pub fn write(
        self,
        retail: &Pack,
        sources: &Sources<'_>,
        pack: &mut Pack,
        faction: &str,
    ) -> Result<OpeningSkillPlans> {
        let abilities = self.missing_abilities(sources)?;
        for (table, rows) in [
            (skills::SETS, self.sets),
            (skills::NODES, self.nodes),
            (skills::LINKS, self.links),
            (UNIT_ABILITIES, abilities),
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
        Ok(self.opening)
    }
}

pub(super) fn rank_budgets(source: &Sources<'_>) -> Result<BTreeMap<u8, u8>> {
    let rows = source.effective(
        "character_experience_skill_tiers",
        &[
            "agent_key",
            "skill_rank",
            "optional_campaign_key",
            "for_army",
            "for_navy",
        ],
    )?;
    let mut tiers = BTreeMap::new();
    for row in &rows {
        let agent = field(row, "agent_key");
        let campaign = field(row, "optional_campaign_key");
        if !matches!(agent, "" | "general")
            || !matches!(campaign, "" | CAMPAIGN)
            || row["for_army"].as_bool() != Some(false)
            || row["for_navy"].as_bool() != Some(false)
        {
            continue;
        }
        let rank: u8 = row["skill_rank"].as_i64().unwrap_or(-1).try_into()?;
        let points: u8 = row["skill_points"].as_i64().unwrap_or(-1).try_into()?;
        let specificity = (!campaign.is_empty(), !agent.is_empty());
        if tiers
            .get(&rank)
            .is_none_or(|(current, _)| specificity > *current)
        {
            tiers.insert(rank, (specificity, points));
        }
    }
    let first = tiers
        .keys()
        .next()
        .copied()
        .context("Missing general skill ranks")?;
    let mut budgets = BTreeMap::new();
    let mut total = 0u8;
    for rank in 1..=10 {
        let Some((_, points)) = tiers.get(&(first + rank - 1)) else {
            break;
        };
        total = total
            .checked_add(*points)
            .context("Invalid general skill point award")?;
        budgets.insert(rank, total);
    }
    Ok(budgets)
}

fn opening_points<'a>(
    preset: &'a Preset,
    catalog: &SkillCatalog,
    project: &SkillTree,
    mode: Mode,
    rank: u8,
    budget: u8,
    unspent: u8,
) -> Option<(BTreeMap<&'a str, i64>, OpeningSkills)> {
    let to_spend = budget.checked_sub(unspent)?;
    if to_spend == 0 {
        return None;
    }

    let nodes: Vec<_> = preset.nodes(mode).collect();
    let mut initial: BTreeMap<_, _> = nodes
        .iter()
        .map(|node| (node.key(), node.starting_points(Some(project))))
        .collect();
    let mut levels: BTreeSet<_> = initial
        .iter()
        .filter_map(|(&node, &points)| (points > 0).then_some(node))
        .collect();
    let rules = preset.prerequisites(mode);
    let mut eligible = nodes
        .iter()
        .filter(|node| {
            let skill = node.chosen(Some(project));
            node.visible()
                && initial[node.key()] > 0
                && catalog
                    .skills
                    .get(skill)
                    .is_some_and(|s| s.rank < i64::from(rank))
                && nodes
                    .iter()
                    .filter(|n| n.chosen(Some(project)) == skill)
                    .count()
                    == 1
        })
        .collect::<Vec<_>>();
    // Prefer keeping the preset's innate points. Working backwards guarantees each
    // purchased node has its prerequisites when replayed in the opposite order.
    eligible.sort_by_key(|node| node.points() > 0);
    let mut purchases = Vec::new();
    for _ in 0..to_spend {
        let node = eligible.iter().copied().find(|node| {
            let key = node.key();
            if initial[key] == 0 {
                return false;
            }
            if initial[key] == 1 {
                levels.remove(key);
            }
            let can_relearn = rules.get(key).is_none_or(|rule| rule.met(&levels));
            levels.insert(key);
            can_relearn
        })?;
        let points = initial.get_mut(node.key())?;
        purchases.push((node.chosen(Some(project)).into(), *points));
        *points -= 1;
        if *points == 0 {
            levels.remove(node.key());
        }
    }
    purchases.reverse();
    Some((initial, OpeningSkills { unspent, purchases }))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export::row, game::add_rows};

    #[test]
    fn battle_links_follow_campaign_units_and_skip_existing_abilities() -> Result<()> {
        let mut game = game::new_pack("base.pack");
        let mut campaign = game::new_pack("campaign.pack");
        add_rows(
            &mut game,
            "main_units",
            "data__",
            vec![row! { "unit": "hero", "land_unit": "base" }],
        )?;
        add_rows(
            &mut campaign,
            "main_units",
            "mod",
            vec![row! { "unit": "hero", "land_unit": "champion" }],
        )?;
        add_rows(
            &mut campaign,
            UNIT_ABILITIES,
            "mod",
            vec![
                row! { "land_unit": "champion", "ability": "existing" },
                row! { "land_unit": "another", "ability": "strike" },
            ],
        )?;
        let sources = Sources::new(&game, [&campaign]);
        let mut trees = SkillTrees::default();
        assert!(trees.missing_abilities(&sources)?.is_empty());
        trees.unit_abilities.insert(
            "hero".into(),
            BTreeSet::from(["existing".into(), "strike".into()]),
        );
        assert_eq!(
            trees.missing_abilities(&sources)?,
            [row! { "land_unit": "champion", "ability": "strike" },]
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires installed Three Kingdoms"]
    fn earth_shattering_strike_for_swapped_and_historical_trees() -> Result<()> {
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let catalog = game.skill_trees(&[])?;
        let sources = Sources::new(&game.pack, []);
        let mut trees = SkillTrees::default();
        let mut build = CharacterBuild::default();
        let generic = "3k_main_skillset_generic_minister_wood";
        let strike = "3k_main_skill_special_ability_wood_earth_shattering_strike";
        build.skill_trees.insert(
            Mode::Romance,
            SkillTree {
                preset: generic.into(),
                replacements: BTreeMap::from([(format!("{generic}_2A_romance"), strike.into())]),
                starting_points: BTreeMap::new(),
            },
        );
        trees.copy(&catalog, &build, "founder", 1, BTreeMap::new())?;
        trees.copy(&catalog, &build, "second_champion", 1, BTreeMap::new())?;
        // The officer uses the full historical tree on a different class. The
        // battle unit must come from the recipient, even for later unlocks.
        build.subtype = "3k_general_fire".into();
        build.skill_trees.insert(
            Mode::Romance,
            SkillTree {
                preset: "3k_main_skillset_historical_xu_chu".into(),
                replacements: BTreeMap::new(),
                starting_points: BTreeMap::new(),
            },
        );
        trees.copy(&catalog, &build, "officer", 1, BTreeMap::new())?;
        let mut pack = game::new_pack("skills.pack");
        trees.write(&game.pack, &sources, &mut pack, "test")?;
        let rows = game::rows_at(&pack, &db_path(UNIT_ABILITIES, "test"))?;
        let linked = |ability: &str| {
            rows.iter()
                .filter(|r| field(r, "ability") == ability)
                .map(|r| field(r, "land_unit"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            linked("3k_main_ability_earth_shattering_strike"),
            ["3k_main_hero_fire_generic", "3k_main_hero_wood_generic"]
        );
        assert!(linked("3k_main_ability_binding_fury").is_empty());
        assert_eq!(
            linked("3k_main_ability_stalwart_defender"),
            ["3k_main_hero_fire_generic"]
        );
        Ok(())
    }
}
