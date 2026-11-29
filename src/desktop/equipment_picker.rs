use super::ui_length;
use std::collections::BTreeMap;

use gpui::{Context, Div, ObjectFit, div, prelude::*, px, rgb};
use gpui_component::{
    Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};

use crate::{
    config::{CLASSES, CharacterBuild, SLOTS},
    game::{Equipment, EquipmentCatalog, EquipmentMode, EquipmentSet},
};

use super::{
    Editor, GOLD, JADE, MUTED, PAPER, RARITIES, body, caption, col, control, panel, picture, row_ui,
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
    pub(super) mode: Option<EquipmentMode>,
    rarity: RarityFilter,
    removable: Option<bool>,
    equippable_only: bool,
}

impl EquipmentFilters {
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
            && self.mode.is_none_or(|mode| item.modes.includes(mode))
            && self
                .removable
                .is_none_or(|removable| item.removable == removable)
            && (!self.equippable_only || item.fits(current_class))
    }
}

fn filter_menu<T: Copy + Eq + 'static>(
    title: &'static str,
    choices: Vec<(T, &'static str)>,
    selected: T,
    select: fn(&mut EquipmentFilters, T),
    cx: &Context<Editor>,
) -> Div {
    let current = choices
        .iter()
        .find(|(value, _)| *value == selected)
        .unwrap()
        .1;
    let editor = cx.weak_entity();
    col().gap_1().child(caption(title)).child(
        Button::new(title)
            .small()
            .outline()
            .label(current)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for &(value, label) in &choices {
                    let editor = editor.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(value == selected)
                            .on_click(move |_, _, cx| {
                                let _ = editor.update(cx, |this, cx| {
                                    select(&mut this.equipment_filters, value);
                                    this.set_results_page(0);
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            }),
    )
}

impl Editor {
    pub(super) fn equipment_filter_bar(&self, cx: &mut Context<Self>) -> Div {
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
                |f, v| f.class = v,
                cx,
            ))
            .child(filter_menu(
                "Game mode",
                vec![
                    (None, "All modes"),
                    (Some(EquipmentMode::Romance), "Romance"),
                    (Some(EquipmentMode::Records), "Records"),
                    (Some(EquipmentMode::Dynasty), "Dynasty"),
                ],
                filters.mode,
                |f, v| f.mode = v,
                cx,
            ))
            .child(filter_menu(
                "Rarity",
                rarities,
                filters.rarity,
                |f, v| f.rarity = v,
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
                |f, v| f.removable = v,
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
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let character = self.character();
        let (surname, given) = if let Some(editor) = &self.officer_editor {
            let officer = &self.config.officers[editor.index];
            (&officer.surname, &officer.forename)
        } else {
            (&self.config.surname, &self.config.forename)
        };
        panel()
            .p_3()
            .gap_2()
            .when(compact, |panel| panel.p_1())
            .when(!compact, |panel| {
                panel.child(
                    row_ui()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(self.heading(format!("{surname} {given} · Starting equipment"), 20.))
                        .child(caption(format!(
                            "{} / {} selected",
                            character.starting_ancillaries.len(),
                            SLOTS.len()
                        ))),
                )
            })
            .child(
                row_ui()
                    .gap_2()
                    .flex_wrap()
                    .children(SLOTS.map(|(slot, _)| {
                        let selected = character.starting_ancillaries.get(slot);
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
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.slot = slot;
                                this.clear_search(window, cx);
                                cx.notify();
                            }))
                    })),
            )
    }

    pub(super) fn equipped_set_summaries(
        &self,
        catalog: &EquipmentCatalog,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        equipped_sets(self.character(), catalog)
            .into_iter()
            .map(|set| self.equipped_set(set, catalog, cx))
            .collect()
    }

    fn equipped_set(
        &self,
        set: &EquipmentSet,
        catalog: &EquipmentCatalog,
        cx: &mut Context<Self>,
    ) -> Div {
        let character = self.character();
        let missing = set.missing_members(character);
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

fn equipped_sets<'a>(
    character: &CharacterBuild,
    catalog: &'a EquipmentCatalog,
) -> Vec<&'a EquipmentSet> {
    let mut sets = BTreeMap::new();
    for key in character.starting_ancillaries.values() {
        if let Some(item) = catalog.get(key) {
            for set in &item.sets {
                sets.insert((&set.title, &set.key), set.as_ref());
            }
        }
    }
    sets.into_values().collect()
}

fn slot_title(slot: &str) -> &'static str {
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
    use crate::game;
    use anyhow::{Context, Result};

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
            equipped_sets(&character, &items)
                .iter()
                .filter(|s| s.key == "3k_main_item_set_the_fortress")
                .count(),
            1
        );
        assert!(equipped_sets(&CharacterBuild::default(), &items).is_empty());
        Ok(())
    }
}
