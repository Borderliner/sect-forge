//! The Military popup: up to six units an officer brings when appointed to lead an army,
//! chosen from the selected campaign's land units.

use std::collections::BTreeSet;

use gpui::{
    AnyElement, Context, Div, ObjectFit, SharedString, Stateful, Window, div, prelude::*, px, rgb,
};
use gpui_component::{Disableable, Sizable, button::Button};

use super::{
    Catalog, Editor, GOLD, JADE, LINE, MUTED, PAPER, body, caption, catalog::filter_menu, col,
    control, matches_text, notice, panel, picture, row_ui, ui_length, unit_tooltip::UnitTooltip,
};
use crate::{
    config::{CLASSES, Seat},
    game::units::{ELEMENTS, RETINUE_SLOTS, Unit, UnitCatalog, caste_label},
};

const CASTES: [&str; 5] = [
    "melee_infantry",
    "missile_infantry",
    "melee_cavalry",
    "missile_cavalry",
    "warmachine",
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ElementFilter {
    #[default]
    All,
    Current,
    Only(&'static str),
    None,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum UnitSort {
    #[default]
    Name,
    TierHigh,
    TierLow,
    CostHigh,
    CostLow,
    Upkeep,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct UnitFilters {
    caste: Option<&'static str>,
    element: ElementFilter,
    tier: Option<i64>,
    sort: UnitSort,
}

impl UnitFilters {
    fn matches(&self, unit: &Unit, element: &str) -> bool {
        let element_matches = match self.element {
            ElementFilter::All => true,
            ElementFilter::Current => unit.element == Some(element),
            ElementFilter::Only(wanted) => unit.element == Some(wanted),
            ElementFilter::None => unit.element.is_none(),
        };
        element_matches
            && self.caste.is_none_or(|caste| unit.caste == caste)
            && self.tier.is_none_or(|tier| unit.tier == tier)
    }
}

fn element_name(element: &str) -> &'static str {
    CLASSES
        .iter()
        .find(|class| class.0.trim_start_matches("3k_general_") == element)
        .map_or("", |class| class.1)
}

pub(super) fn element_tone(element: Option<&str>) -> u32 {
    element
        .and_then(|element| {
            CLASSES
                .iter()
                .find(|class| class.0.trim_start_matches("3k_general_") == element)
        })
        .map_or(MUTED, |class| class.3)
}

impl Editor {
    pub(super) fn unit_catalog(&self) -> Result<&UnitCatalog, &str> {
        self.character_catalog()?
            .units
            .as_ref()
            .map_err(String::as_str)
    }

    /// The Military tab on the character sheet: the retinue's six unit slots, or the
    /// class's default retinue when none is chosen. Clicking a slot opens the Military
    /// popup.
    pub(super) fn retinue_overview(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let chosen = &self.character().retinue;
        let catalog = self.unit_catalog().ok();
        let default = chosen.is_empty();
        let retinue: &[String] = if default {
            catalog.map_or(&[], |catalog| {
                catalog.default_retinue(self.character().element(), self.attribute_mode)
            })
        } else {
            chosen
        };
        let factor = self.text_size.factor();
        let gap = 8. * factor;
        let slot_width =
            ((width - gap * (RETINUE_SLOTS - 1) as f32) / RETINUE_SLOTS as f32).max(46. * factor);
        let read_only = self.character_read_only();
        // The view-only sheet shows only the units; empty slots are an invitation to edit.
        let shown = if read_only {
            retinue.len().min(RETINUE_SLOTS)
        } else {
            RETINUE_SLOTS
        };
        let slots = (0..shown).map(|slot| {
            let key = retinue.get(slot);
            let unit = key.and_then(|key| catalog.and_then(|catalog| catalog.get(key)));
            let art = unit.and_then(|unit| {
                unit.card
                    .as_ref()
                    .and_then(|card| self.catalog_art(unit.card_source, card))
                    .map(|art| format!("{art}{}", super::CARD_SUFFIX))
            });
            let label: SharedString = match (key, unit) {
                (_, Some(unit)) => unit.title.clone().into(),
                (Some(key), None) => key.clone().into(),
                (None, _) => "Empty".into(),
            };
            let tooltip = unit.map(|unit| UnitTooltip::new(cx.weak_entity(), unit.key.clone()));
            col()
                .id(("sheet-retinue-slot", slot))
                .when_some(tooltip, |card, tooltip| card.tooltip(tooltip.builder()))
                .w(px(slot_width))
                .flex_shrink_0()
                .gap_1()
                .items_center()
                .p_1()
                .rounded(px(5.))
                .border_1()
                // Default units keep a plain border; chosen ones are gold.
                .border_color(rgb(if key.is_some() && !default {
                    0x806742
                } else {
                    LINE
                }))
                .when(!read_only, |card| {
                    card.cursor_pointer()
                        .hover(|style| style.border_color(rgb(GOLD)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_popup(super::Popup::Military, window, cx)
                        }))
                })
                .child(
                    div()
                        .w_full()
                        .h(px((slot_width - 10.) / super::CARD_ASPECT))
                        .overflow_hidden()
                        .child(picture(
                            art,
                            if key.is_some() { "⚔" } else { "+" },
                            ObjectFit::Contain,
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .text_size(ui_length(11.))
                        // Room for two lines on every card, so long names don't make
                        // their card taller.
                        .line_height(ui_length(14.))
                        .h(ui_length(28.))
                        .line_clamp(2)
                        .text_color(rgb(if unit.is_some() {
                            PAPER
                        } else if key.is_some() {
                            super::CINNABAR
                        } else {
                            MUTED
                        }))
                        .child(label),
                )
        });
        col()
            .w(px(width))
            .flex_shrink_0()
            .gap_2()
            .child(caption(if default {
                format!(
                    "Class default retinue · {} of {RETINUE_SLOTS} units · Edit to choose your own",
                    retinue.len()
                )
            } else {
                format!("Retinue · {} of {RETINUE_SLOTS} units", retinue.len())
            }))
            .child(
                row_ui()
                    .flex_wrap()
                    .gap(px(gap))
                    .items_start()
                    .children(slots),
            )
    }

    pub(super) fn military_picker(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.library.is_none() {
            return self.game_notice(cx);
        }
        let catalog = match self.unit_catalog() {
            Ok(catalog) => catalog,
            Err(error) => return notice(error.to_owned(), GOLD).into_any_element(),
        };
        let query = self.query(cx);
        let element = self.character().element();
        let filters = self.unit_filters;
        let mut entries: Vec<&Unit> = catalog
            .units
            .values()
            .filter(|unit| {
                filters.matches(unit, element)
                    && matches_text(
                        &query,
                        &[
                            &unit.title,
                            &unit.key,
                            &unit.class,
                            unit.caste_label(),
                            unit.element.map_or("", element_name),
                            &unit.description,
                        ],
                    )
            })
            .collect();
        entries.sort_by(|a, b| {
            let order = match filters.sort {
                UnitSort::Name => std::cmp::Ordering::Equal,
                UnitSort::TierHigh => b.tier.cmp(&a.tier),
                UnitSort::TierLow => a.tier.cmp(&b.tier),
                UnitSort::CostHigh => b.cost.cmp(&a.cost),
                UnitSort::CostLow => a.cost.cmp(&b.cost),
                UnitSort::Upkeep => a.upkeep.cmp(&b.upkeep),
            };
            order.then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        let page = self.catalog_page(Catalog::Units, entries.len());
        let factor = self.text_size.factor();
        let width = window.viewport_size().width;
        let columns = if width < px(1150. * factor) {
            2
        } else if width >= px(1600. * factor) {
            4
        } else {
            3
        };
        self.catalog_column()
            .gap_2()
            .child(self.retinue_bar(catalog, cx))
            .child(self.search_box())
            .child(self.unit_filter_bar(catalog, cx))
            .child(self.pagination(Catalog::Units, page, cx))
            .child(
                self.catalog_results(
                    Catalog::Units,
                    col()
                        .gap_2()
                        .child(
                            div()
                                .grid()
                                .grid_cols(columns)
                                .gap_2()
                                .items_start()
                                .children(
                                    entries[page.range()]
                                        .iter()
                                        .map(|unit| self.unit_card(unit, cx)),
                                ),
                        )
                        .when(entries.is_empty(), |list| {
                            list.child(notice("No units match the current filters.", MUTED))
                        }),
                ),
            )
            .into_any_element()
    }

    /// The chosen units in slot order, each removable, with a note on how they are used.
    /// With none chosen, the class's default retinue, which the first added unit replaces.
    fn retinue_bar(&self, catalog: &UnitCatalog, cx: &mut Context<Self>) -> Div {
        let chosen = &self.character().retinue;
        let default = chosen.is_empty();
        let retinue: &[String] = if default {
            catalog.default_retinue(self.character().element(), self.attribute_mode)
        } else {
            chosen
        };
        let note = match self.seat() {
            Seat::Founder => {
                "The founder's opening army deploys with these units on turn one. With none \
                 chosen, it keeps the campaign's default starting units."
            }
            Seat::Court(_) => {
                "The officer brings these units when you appoint them to lead an army. \
                 With none chosen, they bring their class's default retinue."
            }
        };
        let slots = (0..RETINUE_SLOTS).map(|slot| {
            let unit_key = retinue.get(slot);
            let unit = unit_key.and_then(|key| catalog.get(key));
            let card = unit.and_then(|unit| {
                unit.card
                    .as_ref()
                    .and_then(|card| self.catalog_art(unit.card_source, card))
                    .map(|art| format!("{art}{}", super::CARD_SUFFIX))
            });
            let label: SharedString = match (unit_key, unit) {
                (_, Some(unit)) => unit.title.clone().into(),
                (Some(key), None) => format!("{key} (not in this campaign)").into(),
                (None, None) => "Empty".into(),
            };
            let tooltip = unit.map(|unit| UnitTooltip::new(cx.weak_entity(), unit.key.clone()));
            col()
                .id(("retinue-slot", slot))
                .when_some(tooltip, |card, tooltip| card.tooltip(tooltip.builder()))
                .w(ui_length(92.))
                .flex_shrink_0()
                .gap_1()
                .items_center()
                .p_1()
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(if unit_key.is_some() && !default {
                    0x806742
                } else {
                    LINE
                }))
                .child(
                    div()
                        .w(ui_length(60.))
                        .h(ui_length(60. / super::CARD_ASPECT))
                        .overflow_hidden()
                        .child(picture(card, "+", ObjectFit::Contain)),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .text_size(ui_length(11.))
                        .line_height(ui_length(14.))
                        .h(ui_length(28.))
                        .line_clamp(2)
                        .text_color(rgb(if unit.is_some() {
                            PAPER
                        } else if unit_key.is_some() {
                            super::CINNABAR
                        } else {
                            MUTED
                        }))
                        .child(label),
                )
                // Empty slots keep the button's room, hidden, so every slot is the same height.
                .child(
                    div()
                        .when(unit_key.is_none() || default, |button| button.invisible())
                        .child(
                            Button::new(("remove-retinue-unit", slot))
                                .outline()
                                .xsmall()
                                .label("Remove")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let retinue = &mut this.character_mut().retinue;
                                    if slot < retinue.len() {
                                        retinue.remove(slot);
                                    }
                                    this.edited(cx);
                                })),
                        ),
                )
        });
        panel()
            .p_3()
            .gap_2()
            .child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .flex_wrap()
                    .child(
                        caption(if default {
                            format!(
                                "CLASS DEFAULT RETINUE · {} OF {RETINUE_SLOTS} UNITS",
                                retinue.len()
                            )
                        } else {
                            format!("RETINUE · {} OF {RETINUE_SLOTS} UNITS", retinue.len())
                        })
                        .text_color(rgb(PAPER)),
                    )
                    .when(default && !retinue.is_empty(), |row| {
                        row.child(caption("Adding a unit replaces the default retinue."))
                    })
                    .when(!default, |row| {
                        row.child(
                            control("clear-retinue", false)
                                .h(ui_length(24.))
                                .px_2()
                                .text_size(ui_length(11.))
                                .child("Use class default")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.character_mut().retinue.clear();
                                    this.edited(cx);
                                })),
                        )
                    }),
            )
            .child(body(note))
            .child(row_ui().gap_2().flex_wrap().children(slots))
    }

    fn unit_filter_bar(&self, catalog: &UnitCatalog, cx: &mut Context<Self>) -> Div {
        let filters = self.unit_filters;
        let mut castes = vec![(None, "All types")];
        castes.extend(CASTES.map(|caste| (Some(caste), caste_label(caste))));
        let mut elements = vec![
            (ElementFilter::All, "All elements"),
            (ElementFilter::Current, "This character's element"),
        ];
        elements
            .extend(ELEMENTS.map(|element| (ElementFilter::Only(element), element_name(element))));
        elements.push((ElementFilter::None, "No element"));
        let mut tiers: BTreeSet<i64> = catalog.units.values().map(|unit| unit.tier).collect();
        tiers.extend(filters.tier);
        let mut tier_choices = vec![(None, "All tiers".to_owned())];
        tier_choices.extend(
            tiers
                .into_iter()
                .map(|tier| (Some(tier), format!("Tier {tier}"))),
        );
        row_ui()
            .gap_3()
            .items_end()
            .flex_wrap()
            .child(filter_menu(
                "Type",
                castes,
                filters.caste,
                |this, v| this.unit_filters.caste = v,
                cx,
            ))
            .child(filter_menu(
                "Element",
                elements,
                filters.element,
                |this, v| this.unit_filters.element = v,
                cx,
            ))
            .child(filter_menu(
                "Tier",
                tier_choices,
                filters.tier,
                |this, v| this.unit_filters.tier = v,
                cx,
            ))
            .child(filter_menu(
                "Sort by",
                vec![
                    (UnitSort::Name, "Name"),
                    (UnitSort::TierHigh, "Highest tier"),
                    (UnitSort::TierLow, "Lowest tier"),
                    (UnitSort::CostHigh, "Highest cost"),
                    (UnitSort::CostLow, "Lowest cost"),
                    (UnitSort::Upkeep, "Lowest upkeep"),
                ],
                filters.sort,
                |this, v| this.unit_filters.sort = v,
                cx,
            ))
    }

    fn unit_card(&self, unit: &Unit, cx: &mut Context<Self>) -> Stateful<Div> {
        let retinue = &self.character().retinue;
        let chosen = retinue.iter().filter(|key| **key == unit.key).count();
        let full = retinue.len() >= RETINUE_SLOTS;
        let card = unit
            .card
            .as_ref()
            .and_then(|card| self.catalog_art(unit.card_source, card))
            .map(|art| format!("{art}{}", super::CARD_SUFFIX));
        let key = unit.key.clone();
        let tone = element_tone(unit.element);
        let stat = |label: &'static str, value: i64| {
            row_ui()
                .gap_1()
                .child(caption(label))
                .child(caption(value.to_string()).text_color(rgb(PAPER)))
        };
        panel()
            .id(SharedString::from(format!("unit-{}", unit.key)))
            .tooltip(UnitTooltip::new(cx.weak_entity(), unit.key.clone()).builder())
            .min_w_0()
            .px_3()
            .py_2()
            .gap_2()
            .when(chosen > 0, |card| card.border_color(rgb(GOLD)))
            .child(
                row_ui()
                    .min_w_0()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(ui_length(48.))
                            .h(ui_length(48. / super::CARD_ASPECT))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .child(picture(card, "⚔", ObjectFit::Contain)),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                body(unit.title.clone())
                                    .text_color(rgb(PAPER))
                                    .font_weight(gpui::FontWeight::SEMIBOLD),
                            )
                            .child(
                                row_ui()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(caption(if unit.class.is_empty() {
                                        unit.caste_label().to_owned()
                                    } else {
                                        unit.class.clone()
                                    }))
                                    .when_some(unit.element, |line, element| {
                                        line.child(
                                            caption(element_name(element)).text_color(rgb(tone)),
                                        )
                                    })
                                    .child(caption(format!("Tier {}", unit.tier))),
                            )
                            .child(
                                row_ui()
                                    .gap_3()
                                    .flex_wrap()
                                    .child(stat("Cost", unit.cost))
                                    .child(stat("Upkeep", unit.upkeep)),
                            )
                            .child(
                                row_ui()
                                    .gap_3()
                                    .flex_wrap()
                                    .child(stat("Attack", unit.melee_attack))
                                    .child(stat("Defence", unit.melee_defence))
                                    .child(stat("Charge", unit.charge))
                                    .child(stat("Morale", unit.morale)),
                            )
                            .when(chosen > 0, |details| {
                                details.child(
                                    caption(format!("In retinue × {chosen}")).text_color(rgb(JADE)),
                                )
                            }),
                    ),
            )
            .when(!unit.description.is_empty(), |card| {
                card.child(body(unit.description.clone()).w_full())
            })
            .child(
                row_ui().justify_end().child(
                    Button::new(SharedString::from(format!("add-unit-{}", unit.key)))
                        .outline()
                        .small()
                        .compact()
                        .disabled(full)
                        .label(if full {
                            "Retinue full"
                        } else {
                            "Add to retinue"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let retinue = &mut this.character_mut().retinue;
                            if retinue.len() < RETINUE_SLOTS {
                                retinue.push(key.clone());
                            }
                            this.edited(cx);
                        })),
                ),
            )
    }
}
