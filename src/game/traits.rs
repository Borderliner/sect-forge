use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use rpfm_lib::files::Container;

use super::{
    Game,
    ceo::{CampaignCeos, ceo_effects, ceo_ids, scripted_permissions, sections},
};
use crate::{
    caab::Document,
    config::{CAMPAIGN, CLASSES, CharacterBuild, WarlordFamily},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TraitCategory {
    Resolve,
    Cunning,
    Instinct,
    Authority,
    Expertise,
    Good,
    Bad,
}

impl TraitCategory {
    fn from_icon(icon: &str) -> Option<Self> {
        match icon.rsplit_once('_')?.1 {
            "wood.png" => Some(Self::Resolve),
            "water.png" => Some(Self::Cunning),
            "fire.png" => Some(Self::Instinct),
            "earth.png" => Some(Self::Authority),
            "metal.png" => Some(Self::Expertise),
            "good.png" => Some(Self::Good),
            "bad.png" => Some(Self::Bad),
            _ => None,
        }
    }
}

pub struct Trait {
    pub key: String,
    pub title: String,
    pub description: String,
    pub physical: bool,
    pub icon: Option<String>,
    pub category: Option<TraitCategory>,
    pub effects: Vec<String>,
    /// Effects as the game's trait tooltip lists them, in its order.
    pub lines: Vec<super::ceo::EffectLine>,
    /// Character opinions this trait brings, such as "Admires Zeal": the title, and
    /// whether it is a liking (true) or a dislike.
    pub opinions: Vec<(String, bool)>,
    pub icon_source: usize,
    classes: Vec<(WarlordFamily, &'static str)>,
    conflicts: Vec<String>,
}

impl Trait {
    pub fn fits(&self, family: WarlordFamily, subtype: &str) -> bool {
        self.classes
            .iter()
            .any(|&(f, class)| f == family && class == subtype)
    }

    pub(crate) fn selection_issue(
        &self,
        family: WarlordFamily,
        character: &CharacterBuild,
        traits: &[Trait],
        historical_traits: &[String],
    ) -> Option<String> {
        if !self.fits(family, &character.subtype) {
            return Some("Unavailable for this character’s class and playstyle".into());
        }
        for other in traits
            .iter()
            .filter(|t| t.key != self.key && character.starting_traits.contains(&t.key))
        {
            if (self.conflicts.contains(&other.key) || other.conflicts.contains(&self.key))
                && !(historical_traits.contains(&self.key)
                    && historical_traits.contains(&other.key))
            {
                return Some(format!("Conflicts with {}", other.title));
            }
            if self.physical && other.physical {
                return Some("Choose at most one physical trait".into());
            }
        }
        None
    }
}

impl Game {
    pub fn traits(&self) -> Result<Vec<Trait>> {
        self.campaign_ceos(None)?.traits()
    }
}

// Resolve the 190 campaign's equipment-manager lookup for a generated general.
// Named faction and historical-template overrides cannot match a custom character.
fn class_managers(doc: &Document) -> Result<BTreeMap<&str, Vec<(WarlordFamily, &'static str)>>> {
    let key = format!("{CAMPAIGN}character_equipment");
    let rules = doc
        .find(&doc.root, "LOOKUPS_MAP_BLOCK")
        .into_iter()
        .flat_map(|table| &table.groups)
        .find(|r| r.first().and_then(|n| doc.text(n)) == Some(&key))
        .and_then(|r| r.get(1))
        .context("Missing 190 character equipment manager lookup")?;
    let mut managers = BTreeMap::new();
    for (family, subculture) in [
        (WarlordFamily::Han, "3k_main_chinese"),
        (WarlordFamily::Bandit, "3k_dlc05_subculture_bandits"),
        (
            WarlordFamily::YellowTurban,
            "3k_main_subculture_yellow_turban",
        ),
        (WarlordFamily::Nanman, "3k_dlc06_subculture_nanman"),
    ] {
        for (subtype, _, _, _) in CLASSES {
            let criteria = ["", subculture, "", "general", subtype, ""];
            let manager = rules
                .groups
                .iter()
                .filter_map(|row| {
                    let mut specificity = 0;
                    for (i, actual) in criteria.iter().enumerate() {
                        let required = doc.text(row.get(i)?)?;
                        if !required.is_empty() {
                            if required != *actual {
                                return None;
                            }
                            specificity += 1;
                        }
                    }
                    Some((specificity, doc.text(row.get(6)?)?))
                })
                .max_by_key(|(score, _)| *score);
            if let Some((_, manager)) = manager {
                managers
                    .entry(manager)
                    .or_insert_with(Vec::new)
                    .push((family, subtype));
            }
        }
    }
    Ok(managers)
}

impl CampaignCeos<'_> {
    pub(crate) fn traits(&self) -> Result<Vec<Trait>> {
        let Self { doc, loc, packs } = self;
        let nodes = sections(doc, "CEO_NODE_TABLE_POPULATE")?;
        let thresholds = sections(doc, "CEO_THRESHOLD_TABLE_POPULATE")?;
        let effects = ceo_effects(doc, loc, |_| true);
        let details = super::ceo::effect_details(packs)?;
        let lines = super::ceo::map_ceo_effects(
            doc,
            loc,
            |_| true,
            |effect, value, scope, template, _| {
                super::ceo::effect_line(template, value, scope, loc, details.get(effect))
            },
        );
        let opinions = opinion_sets(packs, loc)?;
        let managers = sections(doc, "CEO_EQUIPMENT_MANAGER_TABLE_POPULATE")?;
        let mut classes = BTreeMap::<_, Vec<_>>::new();
        for (manager, eligible) in class_managers(doc)? {
            let allowed = managers
                .get(manager)
                .and_then(|r| r.get(2))
                .with_context(|| format!("Missing character manager {manager}"))?;
            for key in doc.text_array(allowed)? {
                classes.entry(key).or_default().extend_from_slice(&eligible);
            }
        }
        let template = sections(doc, "CEO_TEMPLATE_MANAGER_TABLE_POPULATE")?;
        let owned = template
            .get("3k_main_ceo_template_manager_character_generic")
            .and_then(|r| r.get(6))
            .context("Missing character ownership permissions")?;
        let owned: BTreeSet<_> = doc.text_array(owned)?.into_iter().collect();
        let permissions = scripted_permissions(doc)?;
        let grants: Vec<_> = permissions
            .iter()
            .filter(|p| {
                p.character
                    && matches!(
                        p.key,
                        "3k_main_ceo_permissions_trait_physical_all"
                            | "3k_main_ceo_permissions_trait_personality_all"
                    )
            })
            .collect();
        let ids = ceo_ids(doc)?;
        let mut traits = Vec::new();
        for (key, data) in sections(doc, "CEO_TABLE_POPULATE")? {
            let category = data.first().and_then(|n| doc.text(n));
            if !matches!(
                category,
                Some(
                    "3k_main_ceo_category_traits_personality"
                        | "3k_main_ceo_category_traits_physical"
                )
            ) {
                continue;
            }
            // The same categories also contain faction milestones and a learning progression.
            if !key.contains("_trait_")
                || !owned.contains(key)
                || !ids
                    .get(key)
                    .is_some_and(|&id| grants.iter().any(|p| p.includes(id)))
            {
                continue;
            }
            // A manual grant cannot guarantee an additional CEO prerequisite.
            if data.iter().skip(8).take(2).any(|n| {
                doc.find(n, "MATCH_ANY_CEO_SET_BLOCK")
                    .iter()
                    .any(|b| !b.groups.is_empty())
            }) {
                continue;
            }
            let threshold = data
                .get(13)
                .and_then(|n| doc.text(n))
                .and_then(|k| thresholds.get(k))
                .context("Missing starting trait threshold")?;
            // add_ceo grants the initial point value. Later wound stages need a campaign event.
            let starting_points = threshold
                .get(2)
                .and_then(|n| doc.number(n))
                .context("Missing trait starting points")?;
            let activation = threshold
                .first()
                .and_then(|n| doc.number(n))
                .context("Missing trait activation threshold")?;
            if starting_points < activation {
                continue;
            }
            let stages = threshold.get(6).context("Missing trait progression")?;
            let Some((_, node_key)) = doc
                .find(stages, "CEO_THRESHOLD_NODE_SECTION")
                .into_iter()
                .filter_map(|n| {
                    Some((
                        doc.number(n.fields().get(1)?)?,
                        doc.text(n.fields().first()?)?,
                    ))
                })
                .filter(|(points, _)| *points <= starting_points)
                .max_by_key(|(points, _)| *points)
            else {
                continue;
            };
            let presentation = nodes
                .get(node_key)
                .with_context(|| format!("Missing trait node {node_key}"))?;
            let text = |i: usize| presentation.get(i).and_then(|n| doc.text(n)).unwrap_or("");
            let Some(title) = loc.get(text(2)).filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let icon = text(4).replace('\\', "/").to_ascii_lowercase();
            let source = packs.iter().rposition(|p| p.file(&icon, true).is_some());
            traits.push(Trait {
                key: key.into(),
                title: title.clone(),
                description: loc.get(text(3)).cloned().unwrap_or_default(),
                physical: key.contains("_trait_physical_")
                    || category == Some("3k_main_ceo_category_traits_physical"),
                category: TraitCategory::from_icon(&icon),
                icon: source.map(|_| icon),
                icon_source: source.unwrap_or(0),
                effects: effects.get(text(0)).cloned().unwrap_or_default(),
                lines: {
                    let mut lines: Vec<_> = lines
                        .get(text(0))
                        .into_iter()
                        .flatten()
                        .flatten()
                        .cloned()
                        .collect();
                    lines.sort_by_key(|line| line.priority);
                    lines
                },
                opinions: key
                    .rsplit_once("_trait_")
                    .and_then(|(_, rest)| rest.split_once('_'))
                    .and_then(|(_, name)| {
                        let suffix = format!("_{name}");
                        opinions
                            .iter()
                            .find(|(set, _)| set.ends_with(&suffix))
                            .map(|(_, opinions)| opinions.clone())
                    })
                    .unwrap_or_default(),
                classes: classes.remove(key).unwrap_or_default(),
                conflicts: doc
                    .text_array(data.get(12).context("Missing trait exclusions")?)?
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            });
        }
        traits.sort_by_cached_key(|t| (t.title.to_lowercase(), t.key.clone()));
        Ok(traits)
    }
}

/// Each opinion topic set's likings and dislikes, with the game's titles for them.
fn opinion_sets(
    packs: &[&rpfm_lib::files::pack::Pack],
    loc: &super::Localization,
) -> Result<Vec<(String, Vec<(String, bool)>)>> {
    let Some((game, overlays)) = packs.split_first() else {
        return Ok(Vec::new());
    };
    let source = crate::unlocks::Sources::new(game, overlays.iter().copied());
    let mut sets = BTreeMap::<String, Vec<(String, bool)>>::new();
    for row in source.effective(
        "character_relationship_opinion_topic_set_to_topics",
        &["topic", "topic_set", "opinion_type"],
    )? {
        let positive = match super::field(&row, "opinion_type") {
            "positive" => true,
            "negative" => false,
            _ => continue,
        };
        let topic = super::field(&row, "topic");
        let column = if positive {
            "agreement_title"
        } else {
            "disagreement_title"
        };
        let Some(title) = loc
            .get(&format!(
                "character_relationship_opinion_topics_{column}_{topic}"
            ))
            .filter(|title| !title.trim().is_empty())
        else {
            continue;
        };
        let opinions = sets
            .entry(super::field(&row, "topic_set").to_owned())
            .or_default();
        if !opinions.iter().any(|(existing, _)| existing == title) {
            opinions.push((title.clone(), positive));
        }
    }
    // The game lists likings first, each group by title.
    for opinions in sets.values_mut() {
        opinions.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
    Ok(sets.into_iter().collect())
}
