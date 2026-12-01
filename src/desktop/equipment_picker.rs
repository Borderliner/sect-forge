use super::{catalog::filter_menu, ui_length};
use std::collections::{BTreeMap, BTreeSet};

use gpui::{Context, Div, ObjectFit, WeakEntity, Window, div, prelude::*, px, rgb};

use crate::{
    config::{CLASSES, SLOTS},
    game::{Equipment, EquipmentCatalog, EquipmentMode, EquipmentSet, WeaponType},
};

use super::{
    Editor, GOLD, JADE, MUTED, PAPER, RARITIES, body, caption, col, control, panel,
    picture, row_ui,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ClassFilter {
    #[default]
    Current,
    All,
    Element(&'static str),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum RarityFilter {
    #[default]
    All,
    NonUnique,
    Only(&'static str),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct EquipmentFilters {
    class: ClassFilter,
    weapon_type: Option<WeaponType>,
    pub(super) mode: Option<EquipmentMode>,
    rarity: RarityFilter,
    removable: Option<bool>,
    equippable_only: bool,
}

impl EquipmentFilters {
    /// Show only items the edited character's class can equip.
    pub(super) fn eligible_only(&mut self) {
        self.class = ClassFilter::Current;
        self.equippable_only = true;
    }

    pub(super) fn matches(&self, item: &Equipment, current_class: &str) -> bool {
        let class_matches = match self.class {
            ClassFilter::Current => item.supports_class(current_class),
            ClassFilter::All => true,
            ClassFilter::Element(element) => item.supports_class(element),
        };
        let rarity_matches = match self.rarity {
            RarityFilter::All => true,
            RarityFilter::NonUnique => item.rarity != "unique",
            RarityFilter::Only(rarity) => item.rarity == rarity,
        };
        class_matches
            && rarity_matches
            && item
                .weapon_type
                .is_none_or(|kind| self.weapon_type.is_none_or(|wanted| wanted == kind))
            && self.mode.is_none_or(|mode| item.modes.includes(mode))
            && self
                .removable
                .is_none_or(|removable| item.removable == removable)
            && (!self.equippable_only || item.fits(current_class))
    }
}

impl Editor {
    pub(super) fn equipment_filter_bar(
        &self,
        catalog: &EquipmentCatalog,
        cx: &mut Context<Self>,
    ) -> Div {
        let filters = self.equipment_filters;
        let mut classes = vec![
            (ClassFilter::Current, "This character"),
            (ClassFilter::All, "All classes"),
        ];
        classes.extend(CLASSES.map(|(key, name, ..)| {
            (
                ClassFilter::Element(key.trim_start_matches("3k_general_")),
                name,
            )
        }));
        let mut rarities = vec![
            (RarityFilter::All, "All rarities"),
            (RarityFilter::NonUnique, "Non-unique"),
        ];
        rarities.extend(RARITIES.map(|(key, name, _)| (RarityFilter::Only(key), name)));
        row_ui()
            .gap_3()
            .items_end()
            .flex_wrap()
            .child(filter_menu(
                "Class",
                classes,
                filters.class,
                |this, v| this.equipment_filters.class = v,
                cx,
            ))
            .when(self.slot == "weapon", |row| {
                let mut types: BTreeSet<_> =
                    catalog.values().filter_map(|i| i.weapon_type).collect();
                // Keep a filter removable even if the user changes to a campaign without that type.
                types.extend(filters.weapon_type);
                let mut choices = vec![(None, "All weapon types")];
                choices.extend(types.into_iter().map(|kind| (Some(kind), kind.label())));
                row.child(filter_menu(
                    "Weapon type",
                    choices,
                    filters.weapon_type,
                    |editor, kind| editor.equipment_filters.weapon_type = kind,
                    cx,
                ))
            })
            .child(filter_menu(
                "Game mode",
                vec![
                    (None, "All modes"),
                    (Some(EquipmentMode::Romance), "Romance"),
                    (Some(EquipmentMode::Records), "Records"),
                    (Some(EquipmentMode::Dynasty), "Dynasty"),
                ],
                filters.mode,
                |this, v| this.equipment_filters.mode = v,
                cx,
            ))
            .child(filter_menu(
                "Rarity",
                rarities,
                filters.rarity,
                |this, v| this.equipment_filters.rarity = v,
                cx,
            ))
            .child(filter_menu(
                "Binding",
                vec![
                    (None, "Any binding"),
                    (Some(true), "Removable"),
                    (Some(false), "Locked when equipped"),
                ],
                filters.removable,
                |this, v| this.equipment_filters.removable = v,
                cx,
            ))
            .child(
                control("gear-equippable", filters.equippable_only)
                    .h(ui_length(28.))
                    .child(if filters.equippable_only {
                        "✓ Can equip"
                    } else {
                        "Can equip"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.equipment_filters.equippable_only =
                            !this.equipment_filters.equippable_only;
                        this.set_results_page(0);
                        cx.notify();
                    })),
            )
    }

    pub(super) fn equipped_loadout(
        &self,
        catalog: &EquipmentCatalog,
        worn: &BTreeMap<String, String>,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let character = self.character();
        let slot = self.slot;
        let key = worn.get(slot);
        let item = key.and_then(|k| catalog.get(k));
        let chosen = character.starting_ancillaries.contains_key(slot);
        let expanded = key.is_some() && self.inspecting.as_ref() == key;
        panel()
            .p_2()
            .gap_1()
            .when(compact, |panel| panel.p_1())
            .child(
                row_ui()
                    .gap_2()
                    .flex_wrap()
                    .children(SLOTS.map(|(slot, _)| {
                        let selected = worn.get(slot);
                        let item = selected.and_then(|key| catalog.get(key));
                        let title = item
                            .map(|i| i.title.as_str())
                            .or_else(|| selected.map(String::as_str))
                            .unwrap_or("Campaign default");
                        control(format!("slot-{slot}"), self.slot == slot)
                            .flex_1()
                            .min_w(px(122.))
                            .min_h(ui_length(58.))
                            .h_auto()
                            .px_2()
                            .py_2()
                            .gap_2()
                            .when(compact, |tile| tile.min_h(ui_length(40.)).py_1())
                            .justify_start()
                            .when_some(item, |tile, item| {
                                tile.child(div().flex_shrink_0().size(px(30.)).child(picture(
                                    self.catalog_art(item.icon_source, &item.icon),
                                    "◇",
                                    ObjectFit::Contain,
                                )))
                            })
                            .child(
                                col()
                                    .min_w_0()
                                    .gap_1()
                                    .child(caption(slot_title(slot)))
                                    .child(
                                        body(title.to_owned())
                                            .when(compact, |text| text.truncate())
                                            .text_color(rgb(if selected.is_some() {
                                                PAPER
                                            } else {
                                                MUTED
                                            })),
                                    ),
                            )
                            .when_some(selected.filter(|_| item.is_some()), |tile, key| {
                                let tooltip = EquipmentTooltip {
                                    editor: cx.entity().downgrade(),
                                    key: key.clone(),
                                    worn: worn.clone(),
                                };
                                tile.tooltip(move |_, cx| cx.new(|_| tooltip.clone()).into())
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.slot = slot;
                                this.clear_search(window, cx);
                                cx.notify();
                            }))
                    })),
            )
            .child(
                row_ui()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .px_1()
                    .child(caption(format!(
                        "Equipped {}",
                        slot_title(slot).to_lowercase()
                    )))
                    .child(
                        body(
                            item.map(|i| i.title.as_str())
                                .or(key.map(String::as_str))
                                .unwrap_or("Campaign default")
                                .to_owned(),
                        )
                        .text_color(rgb(PAPER)),
                    )
                    .when(item.is_some() && !chosen, |line| {
                        line.child(caption("Campaign default"))
                    })
                    .when_some(item.and_then(|i| i.weapon_type), |line, kind| {
                        line.child(caption(kind.label()))
                    })
                    .when_some(
                        item.and_then(|i| RARITIES.iter().find(|(key, ..)| *key == i.rarity)),
                        |line, (_, rarity, tone)| {
                            line.child(caption(*rarity).text_color(rgb(*tone)))
                        },
                    )
                    .when_some(
                        item.and_then(|i| i.armour_model_note(None)),
                        |line, note| line.child(body(note).text_color(rgb(JADE))),
                    )
                    .when(item.is_none() && key.is_some(), |line| {
                        line.child(caption("Unavailable in this catalog"))
                    })
                    .child(div().flex_1())
                    .when_some(key.filter(|_| item.is_some()), |line, key| {
                        let key = key.clone();
                        line.child(
                            control("pinned-item-details", expanded)
                                .h(ui_length(24.))
                                .px_2()
                                .child(if expanded {
                                    "Hide details"
                                } else {
                                    "Item details"
                                })
                                .on_click(cx.listener(move |editor, _, _, cx| {
                                    editor.inspecting = (!expanded).then(|| key.clone());
                                    cx.notify();
                                })),
                        )
                    })
                    .when(chosen, |line| {
                        line.child(
                            control("gear-default", false)
                                .h(ui_length(24.))
                                .px_2()
                                .child("Use campaign default")
                                .on_click(cx.listener(move |editor, _, _, cx| {
                                    editor.character_mut().starting_ancillaries.remove(slot);
                                    editor.inspecting = None;
                                    editor.edited(cx);
                                })),
                        )
                    }),
            )
            .when_some(item.filter(|_| expanded), |panel, item| {
                panel.child(
                    col()
                        .id("pinned-equipment-details")
                        .max_h(ui_length(105.))
                        .overflow_y_scroll()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .child(super::equipment_stat_lines(item, None))
                        .children(
                            item.sets
                                .iter()
                                .map(|set| super::equipment_set_lines(set, worn)),
                        )
                        .when(!item.description.is_empty(), |details| {
                            details.child(body(item.description.clone()))
                        }),
                )
            })
    }

    pub(super) fn equipped_set_summaries(
        &self,
        catalog: &EquipmentCatalog,
        worn: &BTreeMap<String, String>,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        equipped_sets(worn, catalog)
            .into_iter()
            .map(|set| self.equipped_set(set, catalog, worn, cx))
            .collect()
    }

    fn equipped_set(
        &self,
        set: &EquipmentSet,
        catalog: &EquipmentCatalog,
        worn: &BTreeMap<String, String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let character = self.character();
        let missing = set.missing_from_loadout(worn);
        let count = (set.members.len() - missing.len()) as u32;
        let next = set.bonuses.iter().find(|bonus| bonus.pieces > count);
        let status = next.map_or_else(
            || "Full bonus active".to_owned(),
            |b| format!("{} more for the {}-piece bonus", b.pieces - count, b.pieces),
        );
        col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(rgb(super::LINE))
            .child(
                row_ui()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(body(set.title.clone()).text_color(rgb(GOLD)))
                    .child(caption(format!(
                        "{count}/{} pieces · {status}",
                        set.members.len()
                    ))),
            )
            .children(set.bonuses.iter().map(|bonus| {
                let active = count >= bonus.pieces;
                let prefix = if active { "✓ " } else { "" };
                caption(format!(
                    "{prefix}{}-piece bonus · {}",
                    bonus.pieces,
                    bonus.effects.join(" · ")
                ))
                .text_color(rgb(if active { JADE } else { MUTED }))
            }))
            .when(!missing.is_empty(), |section| {
                section.child(
                    row_ui()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(caption(if next.is_some() {
                            "Missing pieces"
                        } else {
                            "Other set pieces"
                        }))
                        .children(missing.into_iter().map(|(key, name)| {
                            let Some(item) = catalog.get(key) else {
                                return body(name.clone()).into_any_element();
                            };
                            let slot = item.slot;
                            let title = name.clone();
                            let reveal_all =
                                !self.equipment_filters.matches(item, character.element());
                            control(format!("find-{}-{key}", set.key), false)
                                .h_auto()
                                .py_1()
                                .child(format!("Find {name} · {}", slot_title(slot)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.slot = slot;
                                    if reveal_all {
                                        this.equipment_filters = EquipmentFilters {
                                            class: ClassFilter::All,
                                            ..Default::default()
                                        };
                                    }
                                    this.clear_search(window, cx);
                                    this.search.update(cx, |input, cx| {
                                        input.set_value(title.clone(), window, cx)
                                    });
                                    cx.notify();
                                }))
                                .into_any_element()
                        })),
                )
            })
    }
}

/// Hover card with an equipped item's stats, set bonuses and description.
#[derive(Clone)]
pub(super) struct EquipmentTooltip {
    editor: WeakEntity<Editor>,
    key: String,
    worn: BTreeMap<String, String>,
}

impl EquipmentTooltip {
    pub(super) fn new(
        editor: WeakEntity<Editor>,
        key: String,
        worn: BTreeMap<String, String>,
    ) -> Self {
        Self { editor, key, worn }
    }
}

impl Render for EquipmentTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = super::hover_card::frame();
        let Some(editor) = self.editor.upgrade() else {
            return card;
        };
        let editor = editor.read(cx);
        let Some(item) = editor
            .equipment_catalog()
            .ok()
            .and_then(|catalog| catalog.get(&self.key))
        else {
            return card;
        };
        let rarity = RARITIES.iter().find(|(key, ..)| *key == item.rarity);
        card.child(
            row_ui()
                .gap_2()
                .items_center()
                .child(div().flex_shrink_0().size(px(40.)).child(picture(
                    editor.catalog_art(item.icon_source, &item.icon),
                    "◇",
                    ObjectFit::Contain,
                )))
                .child(
                    col()
                        .min_w_0()
                        .gap_1()
                        .child(
                            body(item.title.clone())
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(PAPER)),
                        )
                        .child(
                            row_ui()
                                .gap_2()
                                .flex_wrap()
                                .child(caption(slot_title(item.slot)))
                                .when_some(item.weapon_type, |line, kind| {
                                    line.child(caption(kind.label()))
                                })
                                .when_some(rarity, |line, (_, rarity, tone)| {
                                    line.child(caption(*rarity).text_color(rgb(*tone)))
                                }),
                        ),
                ),
        )
        .child(super::equipment_stat_lines(item, None).w_full().flex_shrink_0())
        .when_some(item.armour_model_note(None), |card, note| {
            card.child(body(note).text_color(rgb(JADE)))
        })
        .children(
            item.sets
                .iter()
                .map(|set| super::equipment_set_lines(set, &self.worn)),
        )
        .when(!item.description.is_empty(), |card| {
            card.child(super::hover_card::description(&item.description))
        })
    }
}

fn equipped_sets<'a>(
    worn: &BTreeMap<String, String>,
    catalog: &'a EquipmentCatalog,
) -> Vec<&'a EquipmentSet> {
    let mut sets = BTreeMap::new();
    for key in worn.values() {
        if let Some(item) = catalog.get(key) {
            for set in &item.sets {
                sets.insert((&set.title, &set.key), set.as_ref());
            }
        }
    }
    sets.into_values().collect()
}

pub(super) fn class_weapon_guide(catalog: &EquipmentCatalog, subtype: &str) -> Div {
    let (name, tone) = CLASSES
        .iter()
        .find(|(key, ..)| *key == subtype)
        .map_or(("Character", MUTED), |&(_, name, _, tone)| (name, tone));
    let kinds = equippable_weapon_types(catalog, subtype.trim_start_matches("3k_general_"));
    let names = kinds
        .iter()
        .map(|kind| kind.label())
        .collect::<Vec<_>>()
        .join(" · ");
    row_ui()
        .items_center()
        .flex_wrap()
        .gap_2()
        .child(caption(format!("{name} can equip")).text_color(rgb(tone)))
        .child(
            body(if names.is_empty() {
                "No known weapon types".to_owned()
            } else {
                names
            })
            .flex_1()
            .min_w_0(),
        )
}

fn equippable_weapon_types(catalog: &EquipmentCatalog, element: &str) -> BTreeSet<WeaponType> {
    catalog
        .values()
        .filter(|item| item.fits(element))
        .filter_map(|item| item.weapon_type)
        .filter(|kind| *kind != WeaponType::Other)
        .collect()
}

pub(super) fn slot_title(slot: &str) -> &'static str {
    match slot {
        "weapon" => "Weapon",
        "armour" => "Armour",
        "mount" => "Mount",
        "accessory" => "Accessory",
        "follower" => "Follower",
        _ => "Item",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CharacterBuild;
    use crate::game;
    use anyhow::{Context, Result};

    #[test]
    #[ignore = "requires installed Three Kingdoms, TROM and 190 Expanded"]
    fn weapon_filters_and_pinned_loadouts_in_installed_campaigns() -> Result<()> {
        use crate::{expanded, startpos::Mode, trom};
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let workshop = game::workshop_packs();
        for (campaign, paths) in [
            ("Vanilla", vec![]),
            ("TROM", trom::packs(&workshop)?.to_vec()),
            ("190 Expanded", expanded::packs(&workshop)?.to_vec()),
        ] {
            let packs = paths
                .iter()
                .map(|path| game::open_pack(path))
                .collect::<Result<Vec<_>>>()?;
            let data = game.campaign_ceos(match packs.as_slice() {
                [a, b] => Some([a, b]),
                [] => None,
                _ => unreachable!(),
            })?;
            let items = data.equipment()?;
            let stats = data.attributes()?;
            let spear = "3k_main_ancillary_weapon_two_handed_spear_common";
            let sky_piercer = "3k_main_ancillary_weapon_trident_halberd";
            let sword = "3k_main_ancillary_weapon_double_edged_sword_common";
            for (key, expected) in [
                (spear, WeaponType::Spear),
                (sword, WeaponType::Sword),
                (sky_piercer, WeaponType::Halberd),
                (
                    "3k_main_ancillary_weapon_green_dragon_crescent_blade",
                    WeaponType::Glaive,
                ),
                ("3k_ytr_ancillary_weapon_staff_common", WeaponType::Staff),
                (
                    "3k_main_ancillary_weapon_dual_swords_common",
                    WeaponType::DualSwords,
                ),
                (
                    "3k_ytr_ancillary_weapon_2h_ball_mace_common",
                    WeaponType::Mace,
                ),
            ] {
                assert_eq!(items[key].weapon_type, Some(expected), "{campaign} {key}");
            }
            if campaign == "190 Expanded" {
                assert_eq!(
                    items["3k_main_ancillary_weapon_sword_and_shield_common"].weapon_type,
                    Some(WeaponType::SwordAndShield)
                );
            }
            let filter = EquipmentFilters {
                weapon_type: Some(WeaponType::Spear),
                ..Default::default()
            };
            assert!(
                filter.matches(&items[spear], "wood") && !filter.matches(&items[sword], "earth")
            );
            assert!(!filter.matches(&items[spear], "earth"));
            assert!(filter.matches(&items["3k_main_ancillary_mount_red_hare"], "earth"));
            let commander = equippable_weapon_types(&items, "earth");
            assert!(
                commander.contains(&WeaponType::Sword) && !commander.contains(&WeaponType::Spear),
                "{campaign} commander {commander:?}"
            );
            assert!(equippable_weapon_types(&items, "wood").contains(&WeaponType::Spear));
            for mode in Mode::ALL {
                for gender in [None, Some(false), Some(true)] {
                    let mut build = CharacterBuild {
                        subtype: "3k_general_wood".into(),
                        ..Default::default()
                    };
                    let defaults = stats.starting_equipment(&build, gender, mode)?;
                    assert!(
                        defaults
                            .get("weapon")
                            .is_some_and(|k| items.contains_key(k)),
                        "{campaign} {gender:?} default weapon"
                    );
                    if gender.is_none() {
                        assert_eq!(defaults["weapon"], spear);
                    }
                    build
                        .starting_ancillaries
                        .insert("weapon".into(), sky_piercer.into());
                    let worn = stats.starting_equipment(&build, gender, mode)?;
                    assert_eq!(worn["weapon"], sky_piercer);
                    assert_eq!(worn.get("armour"), defaults.get("armour"));
                    assert!(!filter.matches(&items[&worn["weapon"]], "wood"));
                    build.starting_ancillaries.remove("weapon");
                    assert_eq!(stats.starting_equipment(&build, gender, mode)?, defaults);
                }
            }
            eprintln!(
                "{campaign}: {} items, Commander can equip {commander:?}",
                items.len()
            );
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires installed Three Kingdoms"]
    fn combined_filters_and_equipped_sets_follow_the_edited_character() -> Result<()> {
        let game =
            game::Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let items = game.equipment(None)?;
        let mut filters = EquipmentFilters {
            mode: Some(EquipmentMode::Romance),
            rarity: RarityFilter::NonUnique,
            removable: Some(true),
            equippable_only: true,
            ..Default::default()
        };
        let spear = &items["3k_main_ancillary_weapon_two_handed_spear_common"];
        assert!(filters.matches(spear, "wood"));
        assert!(!filters.matches(spear, "earth"));
        filters.class = ClassFilter::Element("wood");
        assert!(!filters.matches(spear, "earth"));
        filters.equippable_only = false;
        assert!(filters.matches(spear, "earth"));
        assert!(!filters.matches(&items["3k_main_ancillary_weapon_halberd_unique"], "wood"));
        filters.class = ClassFilter::All;
        filters.rarity = RarityFilter::Only("unique");
        filters.removable = Some(false);
        let personal = &items["3k_main_ancillary_armour_lu_bus_armour_unique"];
        assert!(filters.matches(personal, "wood"));
        assert!(!filters.matches(&items["3k_main_ancillary_mount_red_hare"], "wood"));
        let bow = &items["3k_main_ancillary_weapon_composite_bow_common"];
        assert!(bow.modes.includes(EquipmentMode::Romance));
        assert!(!bow.modes.includes(EquipmentMode::Records));
        let mut character = CharacterBuild::default();
        for (slot, key) in [
            ("weapon", "3k_main_ancillary_weapon_halberd_unique"),
            (
                "armour",
                "3k_main_ancillary_armour_heavy_armour_wood_unique",
            ),
        ] {
            character
                .starting_ancillaries
                .insert(slot.into(), key.into());
        }
        assert_eq!(
            equipped_sets(&character.starting_ancillaries, &items)
                .iter()
                .filter(|s| s.key == "3k_main_item_set_the_fortress")
                .count(),
            1
        );
        assert!(equipped_sets(&BTreeMap::new(), &items).is_empty());
        Ok(())
    }
}
