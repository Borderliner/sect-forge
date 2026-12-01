//! Hover cards with the full details of a selected career or trait.

use gpui::{Context, Div, ObjectFit, WeakEntity, Window, div, prelude::*, px, rgb};

use super::{
    CARD, Editor, GOLD, LINE, PAPER, TRAIT_CATEGORIES, body, caption, col, picture, row_ui,
    ui_length,
};

/// The frame shared by every hover card. Tooltips are laid out at their minimum content
/// size, so the card needs a definite width for long text to wrap to a consistent height.
pub(super) fn frame() -> Div {
    col()
        .w(ui_length(360.))
        .p_3()
        .gap_2()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(LINE))
        .rounded(px(6.))
        .shadow_lg()
}

pub(super) fn description(text: &str) -> Div {
    body(text.to_owned()).w_full().flex_shrink_0()
}

fn effect_lines<'a>(effects: impl Iterator<Item = &'a str>) -> Div {
    let mut any = false;
    let lines: Vec<_> = effects
        .map(|effect| {
            any = true;
            row_ui()
                .gap_2()
                .items_start()
                .child(caption("•").text_color(rgb(GOLD)).flex_shrink_0())
                .child(
                    body(effect.to_owned())
                        .flex_1()
                        .min_w_0()
                        .text_size(ui_length(12.))
                        .text_color(rgb(PAPER)),
                )
        })
        .collect();
    col()
        .w_full()
        .flex_shrink_0()
        .gap_1()
        .children(lines)
        .when(!any, |details| {
            details.child(caption("No listed gameplay modifiers"))
        })
}

#[derive(Clone)]
pub(super) enum Subject {
    Career(String),
    Trait(String),
}

#[derive(Clone)]
pub(super) struct HoverCard {
    editor: WeakEntity<Editor>,
    subject: Subject,
}

impl HoverCard {
    pub(super) fn new(editor: WeakEntity<Editor>, subject: Subject) -> Self {
        Self { editor, subject }
    }

    /// A tooltip builder for `StatefulInteractiveElement::tooltip`.
    pub(super) fn builder(self) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
        move |_, cx| cx.new(|_| self.clone()).into()
    }
}

impl Render for HoverCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = frame();
        let Some(editor) = self.editor.upgrade() else {
            return card;
        };
        let editor = editor.read(cx);
        match &self.subject {
            Subject::Career(key) => {
                let Some(career) = editor
                    .available_careers()
                    .and_then(|careers| careers.as_ref().ok())
                    .and_then(|careers| careers.iter().find(|career| &career.key == key))
                else {
                    return card;
                };
                card.child(
                    col()
                        .gap_1()
                        .child(caption("In-game background"))
                        .child(
                            body(career.title.clone())
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(GOLD)),
                        ),
                )
                .when(!career.description.is_empty(), |card| {
                    card.child(description(&career.description))
                })
                .child(effect_lines(
                    career.effects.iter().map(|effect| effect.label.as_str()),
                ))
            }
            Subject::Trait(key) => {
                let Some(item) = editor
                    .character_catalog()
                    .ok()
                    .and_then(|catalog| catalog.traits.as_ref().ok())
                    .and_then(|traits| traits.iter().find(|item| &item.key == key))
                else {
                    return card;
                };
                let category = TRAIT_CATEGORIES
                    .iter()
                    .find(|(category, ..)| Some(*category) == item.category);
                let icon = item
                    .icon
                    .as_deref()
                    .and_then(|path| editor.catalog_art(item.icon_source, path));
                card.child(
                    row_ui()
                        .gap_2()
                        .items_center()
                        .child(div().flex_shrink_0().size(px(40.)).child(picture(
                            icon,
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
                                        .child(caption(if item.physical {
                                            "Physical"
                                        } else {
                                            "Personality"
                                        }))
                                        .when_some(category, |line, (_, label, tone)| {
                                            line.child(caption(*label).text_color(rgb(*tone)))
                                        }),
                                ),
                        ),
                )
                .when(!item.description.is_empty(), |card| {
                    card.child(description(&item.description))
                })
                .child(effect_lines(item.effects.iter().map(String::as_str)))
            }
        }
    }
}

/// A titled list of labelled values, such as where an attribute's points come from.
#[derive(Clone)]
pub(super) struct Breakdown {
    title: String,
    lines: Vec<(String, String)>,
    total: String,
}

impl Breakdown {
    pub(super) fn new(title: String, lines: Vec<(String, String)>, total: String) -> Self {
        Self { title, lines, total }
    }

    pub(super) fn builder(self) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
        move |_, cx| cx.new(|_| self.clone()).into()
    }
}

impl Render for Breakdown {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let line = |label: String, value: String| {
            row_ui()
                .w_full()
                .justify_between()
                .gap_3()
                .child(caption(label))
                .child(body(value).text_color(rgb(PAPER)))
        };
        frame()
            .w(ui_length(220.))
            .gap_1()
            .child(
                body(self.title.clone())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(PAPER)),
            )
            .children(
                self.lines
                    .iter()
                    .map(|(label, value)| line(label.clone(), value.clone())),
            )
            .child(
                row_ui()
                    .w_full()
                    .justify_between()
                    .pt_1()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(caption("Total"))
                    .child(body(self.total.clone()).text_color(rgb(GOLD))),
            )
    }
}

/// A short wrapped explanation, such as what a setting does.
#[derive(Clone)]
pub(super) struct Note {
    text: String,
}

impl Note {
    pub(super) fn new(text: String) -> Self {
        Self { text }
    }

    pub(super) fn builder(self) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
        move |_, cx| cx.new(|_| self.clone()).into()
    }
}

impl Render for Note {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        frame()
            .w(ui_length(280.))
            .child(description(&self.text).text_color(rgb(PAPER)))
    }
}
