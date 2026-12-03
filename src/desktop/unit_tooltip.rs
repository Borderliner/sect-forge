//! The unit tooltip, laid out like the game's: portrait and class, cost, role and
//! strengths, abilities, and the battle stats from the selected campaign's data.

use gpui::{
    Context, Div, FontWeight, ObjectFit, Render, WeakEntity, Window, div, prelude::*, px, relative,
    rgb,
};

use super::{Editor, GOLD, LINE, MUTED, PAPER, col, picture, row_ui, ui_length};
use crate::game::units::{AbilityKind, Stat, Unit};

const WIDTH: f32 = 300.;
const GOOD: u32 = 0x3fbf3f;
const FAIR: u32 = 0xe8a020;
const POOR: u32 = 0xd8401c;
const TRACK: u32 = 0x4a4844;
const BAD_BULLET: u32 = 0xd8401c;
const PANEL: u32 = 0x0d0b10;
const ABILITY_BACKDROP: u32 = 0x1c1a20;
/// The game tints the soldier at runtime, so the untinted art needs a dark backdrop.
const PORTRAIT_BACKDROP: u32 = 0x45423c;

/// A tooltip for the unit with `key`, for `StatefulInteractiveElement::tooltip`.
#[derive(Clone)]
pub(super) struct UnitTooltip {
    editor: WeakEntity<Editor>,
    key: String,
}

impl UnitTooltip {
    pub(super) fn new(editor: WeakEntity<Editor>, key: String) -> Self {
        Self { editor, key }
    }

    pub(super) fn builder(self) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
        move |_, cx| cx.new(|_| self.clone()).into()
    }
}

impl Render for UnitTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = frame();
        let Some(editor) = self.editor.upgrade() else {
            return frame;
        };
        let editor = editor.read(cx);
        let Some(unit) = editor
            .unit_catalog()
            .ok()
            .and_then(|catalog| catalog.get(&self.key))
        else {
            return frame;
        };
        unit_details(editor, unit, frame)
    }
}

fn frame() -> Div {
    col()
        .w(ui_length(WIDTH))
        .p_3()
        .gap_3()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .rounded(px(6.))
        .shadow_lg()
}

fn unit_details(editor: &Editor, unit: &Unit, frame: Div) -> Div {
    // The game's colour for the unit group, such as green for wood units.
    let tone = unit
        .group_colour
        .unwrap_or_else(|| super::military_picker::element_tone(unit.element));
    let catalog = editor.unit_catalog().ok();
    let art = |icon: Option<&(usize, String)>| {
        icon.and_then(|(source, path)| editor.catalog_art(*source, path))
    };
    let class_line = [capitalise(&unit.weight), unit.group.clone()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let class_line = if class_line.is_empty() {
        unit.class.clone()
    } else {
        class_line
    };
    let portrait_size = 72.;
    let badge_size = 30.;
    let header = row_ui()
        .gap_3()
        .items_center()
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .size(ui_length(portrait_size))
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(PORTRAIT_BACKDROP))
                        .border_1()
                        .border_color(rgb(LINE))
                        .p(ui_length(4.))
                        // The portrait art sits in a corner of a larger transparent image;
                        // it is trimmed and shown whole inside the circle.
                        .child(picture(
                            art(unit.portrait.as_ref())
                                .map(|art| format!("{art}{}", super::TRIM_SUFFIX))
                                .or_else(|| {
                                    unit.card
                                        .as_ref()
                                        .and_then(|card| editor.catalog_art(unit.card_source, card))
                                }),
                            "?",
                            ObjectFit::Contain,
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .right(ui_length(-4.))
                        .bottom(ui_length(-4.))
                        .size(ui_length(badge_size))
                        .rounded_full()
                        .bg(rgb(tone))
                        .border_2()
                        .border_color(rgb(PANEL))
                        .p(ui_length(3.))
                        .child(picture(
                            art(unit.group_icon.as_ref()),
                            "",
                            ObjectFit::Contain,
                        )),
                ),
        )
        .child(
            col()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_size(ui_length(11.))
                        .text_color(rgb(PAPER))
                        .child(class_line.to_uppercase()),
                )
                .child(
                    div()
                        .text_size(ui_length(15.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(PAPER))
                        .child(unit.title.to_uppercase()),
                ),
        );
    let price = |icon: Option<String>, value: i64, label: &'static str| {
        row_ui()
            .gap_1()
            .items_center()
            .child(
                div()
                    .size(ui_length(22.))
                    .child(picture(icon, label, ObjectFit::Contain)),
            )
            .child(
                div()
                    .text_size(ui_length(14.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(PAPER))
                    .child(value.to_string()),
            )
    };
    let costs = row_ui()
        .gap_4()
        .items_center()
        .child(
            row_ui()
                .size(ui_length(24.))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgb(tone))
                .text_size(ui_length(12.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(PAPER))
                .child(unit.tier.to_string()),
        )
        .child(price(
            art(catalog.and_then(|catalog| catalog.upkeep_icon.as_ref())),
            unit.upkeep,
            "Upkeep",
        ))
        .child(price(
            art(catalog.and_then(|catalog| catalog.cost_icon.as_ref())),
            unit.cost,
            "Cost",
        ));
    let bullets = col().gap_1p5().children(unit.bullets.iter().map(|bullet| {
        row_ui()
            .gap_2()
            .items_center()
            .child(
                div()
                    .size(ui_length(12.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(if bullet.positive { GOOD } else { BAD_BULLET })),
            )
            .child(
                div()
                    .text_size(ui_length(13.))
                    .text_color(rgb(PAPER))
                    .child(bullet.text.clone()),
            )
    }));
    let abilities = row_ui()
        .flex_wrap()
        .gap_1p5()
        .children(unit.abilities.iter().map(|ability| {
            let icon = div()
                .size(ui_length(34.))
                .flex_shrink_0()
                .rounded_full()
                .overflow_hidden();
            let icon = match ability.kind {
                // Attribute art is already a gold medallion.
                AbilityKind::Attribute => icon,
                AbilityKind::Formation => icon
                    .bg(rgb(ABILITY_BACKDROP))
                    .border_2()
                    .border_color(rgb(GOLD)),
                AbilityKind::Ability => icon
                    .bg(rgb(ability.colour.unwrap_or(ABILITY_BACKDROP)))
                    .border_2()
                    .border_color(rgb(0x55524c)),
            };
            icon.child(picture(art(ability.icon.as_ref()), "•", ObjectFit::Contain))
        }));
    // Two columns, filled row by row as the game lists them.
    let stats = col()
        .gap(ui_length(10.))
        .children(unit.stats.chunks(2).map(|pair| {
            row_ui()
                .gap(ui_length(18.))
                .children(
                    pair.iter()
                        .map(|stat| stat_cell(stat, art(stat.icon.as_ref()))),
                )
                .when(pair.len() == 1, |row| row.child(div().flex_1()))
        }));
    frame
        .child(header)
        .child(div().h(px(1.)).w_full().bg(rgb(0x4a4844)))
        .child(costs)
        .when(!unit.bullets.is_empty(), |frame| frame.child(bullets))
        .when(!unit.abilities.is_empty(), |frame| frame.child(abilities))
        .child(stats)
        .child(
            div()
                .text_size(ui_length(11.))
                .text_color(rgb(MUTED))
                .child(
                    "Base values from the campaign's data. Commanders, skills and research \
                     change them in game, and can unlock more abilities.",
                ),
        )
}

fn stat_cell(stat: &Stat, icon: Option<String>) -> Div {
    let ratio = if stat.max > 0. {
        (stat.value / stat.max).clamp(0., 1.) as f32
    } else {
        0.
    };
    let empty = stat.value == 0.;
    let tone = if ratio >= 0.5 {
        GOOD
    } else if ratio >= 0.25 {
        FAIR
    } else {
        POOR
    };
    let tick = |colour: u32| div().w(px(2.)).h(px(7.)).flex_shrink_0().bg(rgb(colour));
    col()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            row_ui()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .size(ui_length(20.))
                        .flex_shrink_0()
                        .when(empty, |icon| icon.opacity(0.4))
                        .child(picture(icon, "•", ObjectFit::Contain)),
                )
                .child(
                    div()
                        .text_size(ui_length(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if empty { 0x6e6b66 } else { PAPER }))
                        .child(format_value(stat)),
                ),
        )
        // The game's bar: a thin track between two upturned ends.
        .child(
            row_ui()
                .w_full()
                .items_end()
                .child(tick(if empty { TRACK } else { tone }))
                .child(
                    div()
                        .flex_1()
                        .h(px(2.))
                        .bg(rgb(TRACK))
                        .child(div().h_full().w(relative(ratio)).bg(rgb(tone))),
                )
                .child(tick(if ratio >= 1. { tone } else { TRACK })),
        )
}

fn format_value(stat: &Stat) -> String {
    let value = stat.value.round();
    if stat.percent {
        format!("{value}%")
    } else if value >= 10_000. {
        format!("{}K", (value / 1000.).round())
    } else {
        format!("{value}")
    }
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
