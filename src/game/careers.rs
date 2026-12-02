use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use anyhow::Result;
use regex::{Captures, Regex};
use rpfm_lib::files::{Container, pack::Pack};

use super::career_search::CareerEffect;
use super::{Game, ceo::map_ceo_effects, localization, open_pack};

const TERMS_LOC: &str = "text/db/ui_text_replacements__.loc";
const TERM_PREFIX: &str = "ui_text_replacements_localised_text_";
static TERM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{tr:([^{}]+)\}\}").unwrap());

pub struct Career {
    pub key: String,
    pub title: String,
    pub description: String,
    pub effects: Vec<CareerEffect>,
    /// Effects as the game's tooltip lists them: icon, text and scope, in its order.
    pub lines: Vec<super::EffectLine>,
}

impl Game {
    pub(crate) fn expanded_careers(
        &self,
        regions: &Pack,
        characters: &Pack,
    ) -> Result<Vec<Career>> {
        let source = [characters, regions];
        self.careers(&source)
    }

    pub(crate) fn careers(&self, overlays: &[&Pack]) -> Result<Vec<Career>> {
        let overlay = overlays
            .iter()
            .find(|pack| pack.file(super::ceo::CEO_DATA, false).is_some());
        let doc = self.ceo_data(overlay.copied())?;
        let mut loc = self.loc.clone();
        let mut effects_loc = self.effect_labels();
        let mut terms = localization(&self.pack, TERMS_LOC)
            .or_else(|_| localization(&open_pack(&self.local_en)?, TERMS_LOC))
            .unwrap_or_default();
        for pack in overlays.iter().rev() {
            for path in pack.files().keys().filter(|path| path.ends_with(".loc")) {
                let Ok(entries) = localization(pack, path) else {
                    continue;
                };
                for (key, value) in entries {
                    if key.starts_with("ceo_nodes_") {
                        loc.insert(key, value);
                    } else if key.starts_with("effects_description_") {
                        effects_loc.insert(key, value);
                    } else if key.starts_with(TERM_PREFIX) {
                        terms.insert(key, value);
                    }
                }
            }
        }
        for template in effects_loc.values_mut().filter(|s| s.contains("{{tr:")) {
            *template = TERM
                .replace_all(template, |m: &Captures<'_>| {
                    terms
                        .get(&format!("{TERM_PREFIX}{}", &m[1]))
                        .map(String::as_str)
                        .unwrap_or(&m[0])
                        .to_owned()
                })
                .into_owned();
        }
        let groups = |name| -> Result<HashMap<_, _>> {
            Ok(doc
                .one(&doc.root, name)?
                .groups
                .iter()
                .filter_map(|group| Some((doc.text(group.first()?)?, group.get(1)?)))
                .collect())
        };
        let thresholds = groups("CEO_THRESHOLD_TABLE_POPULATE")?;
        let nodes = groups("CEO_NODE_TABLE_POPULATE")?;
        let mut backgrounds = Vec::new();
        for (key, record) in groups("CEO_TABLE_POPULATE")? {
            let fields = record.fields();
            if fields.first().and_then(|field| doc.text(field))
                != Some("3k_main_ceo_category_career")
            {
                continue;
            }
            let Some(threshold) = fields
                .get(13)
                .and_then(|field| doc.text(field))
                .and_then(|key| thresholds.get(key))
            else {
                continue;
            };
            let Some(node_key) = doc
                .find(threshold, "CEO_THRESHOLD_NODE_SECTION")
                .first()
                .and_then(|section| section.fields().first())
                .and_then(|value| doc.text(value))
            else {
                continue;
            };
            let Some(node) = nodes.get(node_key) else {
                continue;
            };
            let fields = node.fields();
            let Some(title) = fields
                .get(2)
                .and_then(|field| doc.text(field))
                .and_then(|key| loc.get(key))
                .filter(|title| !title.trim().is_empty())
            else {
                continue;
            };
            let description = fields
                .get(3)
                .and_then(|field| doc.text(field))
                .and_then(|key| loc.get(key))
                .cloned()
                .unwrap_or_default();
            let effect_key = fields
                .first()
                .and_then(|field| doc.text(field))
                .unwrap_or(node_key);
            backgrounds.push((key, title, description, effect_key));
        }
        let lists: HashSet<_> = backgrounds.iter().map(|b| b.3).collect();
        let effects = map_ceo_effects(&doc, &effects_loc, |k| lists.contains(k), CareerEffect::new);
        let mut line_labels = effects_loc.clone();
        for path in [super::ceo::SCOPE_LOC, super::ceo::REPLACEMENT_LOC] {
            line_labels.extend(
                localization(&self.pack, path)
                    .or_else(|_| localization(&open_pack(&self.local_en)?, path))
                    .unwrap_or_default(),
            );
        }
        let packs: Vec<&Pack> = std::iter::once(self.pack.as_ref())
            .chain(overlays.iter().copied())
            .collect();
        let details = super::ceo::effect_details(&packs)?;
        let lines = map_ceo_effects(
            &doc,
            &line_labels,
            |k| lists.contains(k),
            |effect, value, scope, template, _| {
                super::ceo::effect_line(template, value, scope, &line_labels, details.get(effect))
            },
        );
        let mut careers: Vec<_> = backgrounds
            .into_iter()
            .map(|(key, title, description, effect_key)| Career {
                key: key.into(),
                title: title.clone(),
                description,
                effects: effects.get(effect_key).cloned().unwrap_or_default(),
                lines: {
                    let mut lines: Vec<_> = lines
                        .get(effect_key)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .cloned()
                        .collect();
                    lines.sort_by_key(|line| line.priority);
                    lines
                },
            })
            .collect();
        careers.sort_by_cached_key(|career| (career.title.to_lowercase(), career.key.clone()));
        Ok(careers)
    }
}
