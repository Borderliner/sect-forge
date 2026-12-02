use std::collections::BTreeMap;

use anyhow::{Context, Result};
use rpfm_lib::files::{Container, pack::Pack};

use crate::{
    caab::{Document, Node},
    config::CLASSES,
};

use super::{Game, Localization, localization, open_pack, raw};

pub(super) const CEO_DATA: &str = "campaigns/ceo_data.ccd";
const EFFECT_LOC: &str = "text/db/effects__.loc";
const SET_LOC: &str = "text/db/ceo_equipped_set_bonuses__.loc";
pub(super) const SCOPE_LOC: &str = "text/db/campaign_effect_scopes__.loc";
const OPINION_LOC: &str = "text/db/character_relationship_opinion_topics__.loc";
pub(super) const REPLACEMENT_LOC: &str = "text/db/ui_text_replacements__.loc";

/// One effect as the game's tooltips show it: its text, the condition it applies under on
/// a second line, its icon, and the game's ordering priority.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectLine {
    pub label: String,
    pub scope: Option<String>,
    pub icon: Option<(usize, String)>,
    pub priority: i64,
}

/// Icons and ordering priorities from the game's effects table.
pub(super) fn effect_details(
    packs: &[&Pack],
) -> Result<BTreeMap<String, (Option<(usize, String)>, i64)>> {
    let Some((game, overlays)) = packs.split_first() else {
        return Ok(BTreeMap::new());
    };
    let source = crate::unlocks::Sources::new(game, overlays.iter().copied());
    Ok(source
        .effective("effects", &["effect"])?
        .into_iter()
        .map(|row| {
            let path = format!(
                "ui/campaign ui/effect_bundles/{}",
                super::field(&row, "icon")
            );
            let icon = packs
                .iter()
                .rposition(|pack| pack.file(&path, false).is_some())
                .map(|index| (index, path));
            let priority = row["priority"].as_i64().unwrap_or_default();
            (super::field(&row, "effect").to_owned(), (icon, priority))
        })
        .collect())
}

/// An effect line with the game's own wording for its scope, such as "(when commanding)".
pub(super) fn effect_line(
    template: &str,
    value: f32,
    scope: &str,
    labels: &Localization,
    details: Option<&(Option<(usize, String)>, i64)>,
) -> Option<EffectLine> {
    let label = replace_terms(&format_effect(template, value, "")?, labels);
    // The game shows no scope line for effects on the character itself.
    if scope == "character_to_character_own" {
        let (icon, priority) = details.cloned().unwrap_or((None, 0));
        return Some(EffectLine {
            label,
            scope: None,
            icon,
            priority,
        });
    }
    let scope = labels
        .get(&format!("campaign_effect_scopes_localised_text_{scope}"))
        .map(|text| strip_markup(&replace_terms(text, labels)))
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            let fallback = format_effect(template, value, scope)?;
            let context = fallback.strip_prefix(&label)?.trim_start_matches(" · ");
            (!context.is_empty()).then(|| format!("({context})"))
        });
    let (icon, priority) = details.cloned().unwrap_or((None, 0));
    Some(EffectLine {
        label,
        scope,
        icon,
        priority,
    })
}

/// Fills the game's {{tr:...}} placeholders from its text replacements.
fn replace_terms(text: &str, labels: &Localization) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{tr:") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("}}") else {
            break;
        };
        let term = &rest[start + 5..start + end];
        match labels.get(&format!("ui_text_replacements_localised_text_{term}")) {
            Some(value) => out.push_str(&strip_markup(value)),
            None => out.push_str(&rest[start..start + end + 2]),
        }
        rest = &rest[start + end + 2..];
    }
    out.push_str(rest);
    out
}

/// Removes the game's [[col:...]] and similar text markup.
fn strip_markup(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        out.push_str(&rest[..start]);
        match rest[start..].find("]]") {
            Some(end) => rest = &rest[start + end + 2..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    // The game's text writes line breaks as an escaped "\n".
    out.replace("\\\\n", "\n")
        .replace("\\n", "\n")
        .trim()
        .to_owned()
}

pub(crate) struct CampaignCeos<'a> {
    pub(super) doc: Document,
    pub(super) loc: Localization,
    // Retail first, then Workshop packs in increasing priority.
    pub(super) packs: Vec<&'a Pack>,
}

pub(super) fn sections<'a>(doc: &'a Document, name: &str) -> Result<BTreeMap<&'a str, &'a [Node]>> {
    Ok(doc
        .one(&doc.root, name)?
        .groups
        .iter()
        .filter_map(|row| Some((doc.text(row.first()?)?, row.get(1)?.fields())))
        .collect())
}

pub(super) fn ceo_ids(doc: &Document) -> Result<BTreeMap<&str, usize>> {
    Ok(doc
        .one(&doc.root, "CEO_TABLE_CREATE")?
        .groups
        .iter()
        .filter_map(|row| Some((doc.text(row.first()?)?, doc.number(row.get(1)?)? as usize)))
        .collect())
}

pub(super) struct CeoPermission<'a> {
    pub(super) key: &'a str,
    pub(super) character: bool,
    items: &'a [u8],
}

impl CeoPermission<'_> {
    pub(super) fn includes(&self, id: usize) -> bool {
        self.items
            .get(id / 8)
            .is_some_and(|byte| byte & (1 << (id % 8)) != 0)
    }
}

pub(super) fn scripted_permissions(doc: &Document) -> Result<Vec<CeoPermission<'_>>> {
    let mut result = Vec::new();
    for (key, data) in sections(doc, "SCRIPTED_PERMISSIONS_TABLE_POPULATE")? {
        // The permission starts with its inventory location: character (0) or faction (1).
        let location = match data.first().and_then(|n| doc.number(n)) {
            Some(location @ (0 | 1)) => location,
            _ => continue,
        };
        let Some(locations) = data.get(2) else {
            continue;
        };
        if let Some(items) = locations
            .groups
            .iter()
            .find(|row| row.first().and_then(|n| doc.number(n)) == Some(location))
            .and_then(|row| row.get(1))
            .and_then(|slot| slot.fields().first())
            .and_then(|bitset| doc.bitset(bitset))
        {
            result.push(CeoPermission {
                key,
                character: location == 0,
                items,
            });
        }
    }
    Ok(result)
}

impl Game {
    pub(crate) fn campaign_ceos<'a>(
        &'a self,
        overlays: Option<[&'a Pack; 2]>,
    ) -> Result<CampaignCeos<'a>> {
        let packs: Vec<_> = std::iter::once(self.pack.as_ref())
            .chain(overlays.into_iter().flatten())
            .collect();
        let doc = self.ceo_data(
            packs
                .iter()
                .rev()
                .copied()
                .find(|p| p.file(CEO_DATA, false).is_some()),
        )?;
        let mut loc = Localization::new();
        for path in [
            super::CEO_LOC,
            EFFECT_LOC,
            SET_LOC,
            SCOPE_LOC,
            OPINION_LOC,
            REPLACEMENT_LOC,
        ] {
            if packs[1..].iter().any(|p| p.file(path, false).is_some()) {
                continue;
            }
            match path {
                super::CEO_LOC => loc.extend(self.loc.clone()),
                EFFECT_LOC => loc.extend(self.effect_labels()),
                _ => loc.extend(
                    localization(&self.pack, path)
                        .or_else(|_| localization(&open_pack(&self.local_en)?, path))?,
                ),
            }
        }
        for (i, pack) in packs.iter().enumerate().skip(1) {
            let mut paths: Vec<_> = pack
                .files()
                .keys()
                .filter(|p| {
                    p.ends_with(".loc")
                        && !packs[i + 1..]
                            .iter()
                            .any(|higher| higher.file(p, false).is_some())
                })
                .collect();
            paths.sort_unstable();
            for path in paths {
                loc.extend(localization(pack, path)?.into_iter().filter(|(key, _)| {
                    key.starts_with("ceo_nodes_")
                        || key.starts_with("ceo_equipped_set_bonuses_")
                        || key.starts_with("effects_description_")
                        || key.starts_with("campaign_effect_scopes_")
                        || key.starts_with("ui_text_replacements_")
                        || key.starts_with("character_relationship_opinion_topics_")
                }));
            }
        }
        Ok(CampaignCeos { doc, loc, packs })
    }

    pub(super) fn ceo_data(&self, overlay: Option<&Pack>) -> Result<Document> {
        let pack = overlay
            .filter(|pack| pack.file(CEO_DATA, false).is_some())
            .unwrap_or(&self.pack);
        Document::read_catalog(&raw(pack, CEO_DATA)?)
            .context("Read the game's character and equipment data")
    }

    pub(super) fn effect_labels(&self) -> Localization {
        localization(&self.pack, EFFECT_LOC)
            .or_else(|_| localization(&open_pack(&self.local_en)?, EFFECT_LOC))
            .unwrap_or_default()
    }
}

pub(super) fn ceo_effects<'a>(
    doc: &'a Document,
    labels: &Localization,
    include: impl Fn(&str) -> bool,
) -> BTreeMap<&'a str, Vec<String>> {
    map_ceo_effects(doc, labels, include, |_, _, _, _, label| label)
}

pub(super) fn map_ceo_effects<'a, T: PartialEq>(
    doc: &'a Document,
    labels: &Localization,
    include: impl Fn(&str) -> bool,
    map: impl Fn(&str, f32, &str, &str, String) -> T,
) -> BTreeMap<&'a str, Vec<T>> {
    let mut result = BTreeMap::new();
    for table in doc.find(&doc.root, "EFFECTS_LIST_TABLE_POPULATE") {
        for group in &table.groups {
            let Some(key) = group
                .first()
                .and_then(|field| doc.text(field))
                .filter(|key| include(key))
            else {
                continue;
            };
            let Some(section) = group.get(1) else {
                continue;
            };
            let mut effects = Vec::new();
            for block in doc.find(section, "EFFECT_INFOS_BLOCK") {
                for row in &block.groups {
                    let [effect, value, scope, ..] = row.as_slice() else {
                        continue;
                    };
                    let (Some(effect), Some(value), Some(scope)) =
                        (doc.text(effect), doc.float(value), doc.text(scope))
                    else {
                        continue;
                    };
                    if let Some(template) = labels.get(&format!("effects_description_{effect}"))
                        && let Some(label) = format_effect(template, value, scope)
                    {
                        let item = map(effect, value, scope, template, label);
                        if !effects.contains(&item) {
                            effects.push(item);
                        }
                    }
                }
            }
            result.insert(key, effects);
        }
    }
    result
}

pub(super) fn format_effect(template: &str, value: f32, scope: &str) -> Option<String> {
    let template = template.trim();
    if template.is_empty() || template.starts_with("[HIDDEN]") {
        return None;
    }
    let mut label = effect_text(template)
        .replace("%+n", &format!("{value:+}"))
        .replace("%n", &value.to_string());
    let context = match scope {
        "character_to_force_own" => "own army",
        "character_to_force_own_when_commanding" => "when commanding",
        "character_to_character_own_retinue" | "character_to_military_force_retinue_own" => {
            "own retinue"
        }
        "character_to_character_own_forcewide" => "characters in the same army",
        "character_to_character_regionwide" => "characters in the same region",
        "character_to_character_own_provincewide_when_governor" => {
            "friendly characters in the administered commandery"
        }
        "character_to_character_own_factionwide" | "character_to_faction_unseen" => "faction-wide",
        "character_to_province_own_when_governor"
        | "character_to_region_own_provincewide_when_governor" => "administered commandery",
        "character_to_force_own_provincewide_when_governor" => {
            "friendly armies in the administered commandery"
        }
        "character_to_force_enemy_provincewide_when_governor" => {
            "enemy armies in the administered commandery"
        }
        "character_to_force_regionwide_own" => "friendly armies in the same region",
        "character_to_force_regionwide_enemy" => "enemy armies in the same region",
        "character_to_province_own" => "local commandery",
        "character_minister_to_force_factionwide"
        | "character_minister_to_faction"
        | "character_minister_to_character_factionwide"
        | "character_minister_to_region_factionwide"
        | "character_minister_to_province_factionwide" => "faction-wide as minister",
        _ => "",
    };
    if !context.is_empty() {
        label.push_str(" · ");
        label.push_str(context);
    }
    Some(label)
}

pub(super) fn effect_text(template: &str) -> String {
    let mut label = template
        .replace("[[b]]", "")
        .replace("[[/b]]", "")
        .replace("{{tr:military_supplies}}", "military supplies")
        .replace("{{tr:public_order}}", "public order");
    if label.contains("{{tr:3k_general_type_") {
        for (class, name, _, _) in CLASSES {
            let element = class.trim_start_matches("3k_general_");
            label = label.replace(&format!("{{{{tr:3k_general_type_{element}}}}}"), name);
        }
    }
    label
}

#[cfg(test)]
mod tests {
    use super::format_effect;

    #[test]
    fn trait_effects_expand_values_and_keep_their_campaign_scope() {
        assert_eq!(
            format_effect(
                "[[b]]%+n%[[/b]] income from all sources",
                5.,
                "character_to_region_own_provincewide_when_governor"
            )
            .as_deref(),
            Some("+5% income from all sources · administered commandery")
        );
        assert_eq!(
            format_effect(
                "[[b]]%+n[[/b]] {{tr:public_order}}",
                -2.,
                "character_to_character_own"
            )
            .as_deref(),
            Some("-2 public order")
        );
        assert_eq!(
            format_effect("[HIDDEN]", 5., "character_to_character_own"),
            None
        );
    }
}
