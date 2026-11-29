use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rpfm_lib::files::{Container, pack::Pack};
use xmltree::{Element, XMLNode};

use super::{EquipmentMode, EquipmentModes, Row, Sources, field};
use crate::game::raw;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Wearers {
    male: bool,
    female: bool,
}

impl Wearers {
    fn note(self, scope: &str) -> Option<String> {
        let who = match (self.male, self.female) {
            (true, true) => "",
            (true, false) => " for male characters",
            (false, true) => " for female characters",
            (false, false) => return None,
        };
        Some(format!("Changes the 3D outfit{who}{scope}."))
    }
}

#[derive(Default)]
pub(super) struct ArmourAppearance {
    romance: Wearers,
    records: Wearers,
}

impl ArmourAppearance {
    pub(super) fn note(
        &self,
        modes: &EquipmentModes,
        filter: Option<EquipmentMode>,
    ) -> Option<String> {
        use EquipmentMode::{Dynasty, Records, Romance};
        if let Some(mode) = filter {
            if !modes.includes(mode) {
                return None;
            }
            return match mode {
                Records => self.records,
                Romance | Dynasty => self.romance,
            }
            .note("");
        }
        // Dynasty loadouts use the Romance equipment variant.
        let scope = match (modes.romance, modes.dynasty) {
            (true, true) => " in Romance and Dynasty",
            (true, false) => " in Romance",
            (false, true) => " in Dynasty",
            (false, false) => {
                return if modes.records {
                    self.records.note("")
                } else {
                    None
                };
            }
        };
        if !modes.records || self.romance == self.records {
            return self.romance.note("");
        }
        let romance = self.romance.note(scope);
        let records = self.records.note(" in Records");
        match (romance, records) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (a, b) => a.or(b),
        }
    }
}

pub(super) struct ArmourModels<'a> {
    packs: &'a [&'a Pack],
    files: BTreeMap<String, String>,
    verified: BTreeMap<String, bool>,
}

impl<'a> ArmourModels<'a> {
    pub(super) fn new(sources: &Sources, packs: &'a [&'a Pack]) -> Result<Self> {
        let files = sources
            .effective("variants", &["variant_name"])?
            .iter()
            .filter(|row| !field(row, "variant_filename").is_empty())
            .map(|row| {
                (
                    field(row, "variant_name").to_owned(),
                    mesh_path(field(row, "variant_filename")),
                )
            })
            .collect();
        Ok(Self {
            packs,
            files,
            verified: BTreeMap::new(),
        })
    }

    pub(super) fn appearance(
        &mut self,
        romance: Option<&Row>,
        records: Option<&Row>,
    ) -> ArmourAppearance {
        let mut wearers = |row: Option<&Row>| {
            row.map_or_else(Wearers::default, |row| Wearers {
                male: self.has_model(field(row, "male_vmd")),
                female: self.has_model(field(row, "female_vmd")),
            })
        };
        ArmourAppearance {
            romance: wearers(romance),
            records: wearers(records),
        }
    }

    fn has_model(&mut self, variant: &str) -> bool {
        let Some(path) = self.files.get(variant) else {
            return false;
        };
        if let Some(&visible) = self.verified.get(path) {
            return visible;
        }
        let visible = has_geometry(self.packs, path, &mut BTreeSet::new());
        self.verified.insert(path.clone(), visible);
        visible
    }
}

fn mesh_path(filename: &str) -> String {
    let name = filename.trim().replace('\\', "/").to_ascii_lowercase();
    let base = "variantmeshes/variantmeshdefinitions/";
    let relative = name.strip_prefix(base).unwrap_or(&name);
    format!(
        "{base}{}.variantmeshdefinition",
        relative.trim_end_matches(".variantmeshdefinition")
    )
}

// A valid variant can point to an empty VMD (for instance TROM's female Wood armour).
// Only count it when its winning definition supplies a model from the active packs.
fn has_geometry(packs: &[&Pack], path: &str, visited: &mut BTreeSet<String>) -> bool {
    if !visited.insert(path.to_owned()) {
        return false;
    }
    let Some(pack) = packs.iter().rev().find(|p| p.file(path, true).is_some()) else {
        return false;
    };
    let Ok(bytes) = raw(pack, path) else {
        return false;
    };
    let Ok(root) = Element::parse(bytes.as_slice()) else {
        return false;
    };
    contains_model(&root, packs, visited)
}

fn contains_model(node: &Element, packs: &[&Pack], visited: &mut BTreeSet<String>) -> bool {
    match node.name.as_str() {
        "VARIANT_MESH" => {
            if let Some(model) = node.attributes.get("model") {
                let path = model.trim().replace('\\', "/");
                if !path.is_empty() && packs.iter().any(|p| p.file(&path, true).is_some()) {
                    return true;
                }
            }
        }
        "VARIANT_MESH_REFERENCE" => {
            if let Some(name) = node.attributes.get("definition")
                && has_geometry(packs, &mesh_path(name), visited)
            {
                return true;
            }
        }
        _ => {}
    }
    node.children
        .iter()
        .filter_map(XMLNode::as_element)
        .any(|child| contains_model(child, packs, visited))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game;
    use anyhow::Context;

    #[test]
    fn notes_follow_wearer_and_game_mode() {
        let models = ArmourAppearance {
            romance: Wearers {
                male: false,
                female: true,
            },
            records: Wearers::default(),
        };
        let both = EquipmentModes {
            romance: true,
            dynasty: false,
            records: true,
        };
        assert_eq!(
            models.note(&both, None).as_deref(),
            Some("Changes the 3D outfit for female characters in Romance.")
        );
        assert!(models.note(&both, Some(EquipmentMode::Records)).is_none());
        assert!(models.note(&both, Some(EquipmentMode::Dynasty)).is_none());
    }

    #[test]
    fn the_winning_mesh_must_supply_geometry() -> Result<()> {
        let mut retail = game::new_pack("retail");
        let path = mesh_path("Armours\\Unique");
        let linked = mesh_path("linked");
        game::add(
            &mut retail,
            &path,
            br#"<VARIANT_MESH><VARIANT_MESH_REFERENCE definition="linked"/></VARIANT_MESH>"#,
        )?;
        game::add(
            &mut retail,
            &linked,
            br#"<VARIANT_MESH><VARIANT_MESH model="Body.wsmodel"/></VARIANT_MESH>"#,
        )?;
        assert!(!has_geometry(&[&retail], &path, &mut BTreeSet::new()));
        game::add(&mut retail, "body.wsmodel", b"body")?;
        assert!(has_geometry(&[&retail], &path, &mut BTreeSet::new()));
        let mut overlay = game::new_pack("overlay");
        for replacement in [
            "<VARIANT_MESH/>",
            r#"<VARIANT_MESH><VARIANT_MESH_REFERENCE definition="Armours/Unique"/></VARIANT_MESH>"#,
        ] {
            game::add(&mut overlay, &linked, replacement.as_bytes())?;
            assert!(!has_geometry(
                &[&retail, &overlay],
                &path,
                &mut BTreeSet::new()
            ));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires installed Three Kingdoms, TROM and 190 Expanded"]
    fn unique_armour_in_installed_campaigns() -> Result<()> {
        use crate::{expanded, trom};
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let workshop = game::workshop_packs();
        for (name, paths) in [
            ("Vanilla", None),
            ("TROM", Some(trom::packs(&workshop)?)),
            ("190 Expanded", Some(expanded::packs(&workshop)?)),
        ] {
            let packs = paths
                .map(|[a, b]| -> Result<_> { Ok([game::open_pack(&a)?, game::open_pack(&b)?]) })
                .transpose()?;
            let items = game.equipment(packs.as_ref().map(|[a, b]| [a, b]))?;
            let note = |key: &str| items[key].armour_model_note(None);
            let male = Some("Changes the 3D outfit for male characters.");
            for key in [
                "3k_main_ancillary_armour_lu_bus_armour_unique",
                "3k_main_ancillary_armour_heavy_armour_wood_unique",
            ] {
                assert_eq!(note(key).as_deref(), male, "{name} {key}");
            }
            assert_eq!(
                note("3k_dlc06_ancillary_armour_nanman_medium_unique").as_deref(),
                Some("Changes the 3D outfit.")
            );
            assert_eq!(
                note("3k_main_ancillary_armour_zhao_yuns_armour_unique").as_deref(),
                if name == "TROM" { male } else { None }
            );
            assert!(note("3k_dlc04_ancillary_armour_empress_hes_armour_unique").is_none());
            assert!(note("3k_main_ancillary_weapon_trident_halberd").is_none());
            let count = items
                .values()
                .filter(|item| {
                    item.armour_model_note(None).is_some()
                        && (item.modes.romance || item.modes.records)
                })
                .count();
            eprintln!("{name}: {count} campaign armour items with 3D outfits");
        }
        Ok(())
    }
}
