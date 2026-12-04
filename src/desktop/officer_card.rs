//! The officer card shared by the Roster's Court list and the Officer Library.

use gpui::prelude::*;

use super::{
    CLASSES, Context, Div, Editor, GOLD, INK, LINE, MUTED, PAPER, SharedString, Stateful, Window,
    body, caption, col, dot, panel, px, rgb, row_ui, ui_length,
};
use crate::config::{Officer, Seat};

/// The officer a card opens: one in this project (founder or court), or a saved library
/// copy.
#[derive(Clone, Copy)]
pub(super) enum CardOpens {
    Project(Seat),
    Library(uuid::Uuid),
}

/// Width of the card's action column; buttons and badges share it.
const ACTIONS_WIDTH: f32 = 116.;

/// The faction leader's badge, in the action column where Make founder would be.
pub(super) fn founder_badge() -> gpui::AnyElement {
    row_ui()
        .items_center()
        .justify_center()
        .gap_1()
        .w_full()
        .h(ui_length(24.))
        .rounded(px(4.))
        .bg(rgb(GOLD))
        .text_color(rgb(INK))
        .text_size(ui_length(12.))
        .font_weight(gpui::FontWeight::BOLD)
        .child("♛")
        .child("Founder")
        .into_any_element()
}

/// A quieter badge for a library character already in this project's court.
pub(super) fn in_court_badge() -> gpui::AnyElement {
    row_ui()
        .items_center()
        .justify_center()
        .gap_1()
        .w_full()
        .h(ui_length(24.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(LINE))
        .text_color(rgb(MUTED))
        .text_size(ui_length(12.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child("✓")
        .child("In court")
        .into_any_element()
}

impl Editor {
    /// The officer's career over a Roster card's attributes. Hovering it shows the
    /// career's details, as on the character screen.
    fn roster_career(&self, scope: &str, o: &Officer, cx: &mut Context<Self>) -> Stateful<Div> {
        let found = o.starting_career.as_ref().and_then(|key| {
            self.available_careers()
                .and_then(|careers| careers.as_ref().ok())
                .and_then(|careers| careers.iter().find(|career| &career.key == key))
        });
        let title = match (&o.starting_career, found) {
            (None, _) => "Class default background".to_owned(),
            (Some(_), Some(career)) => career.title.clone(),
            (Some(_), None) => "Unavailable career".to_owned(),
        };
        let subject = found.map(|career| super::hover_card::Subject::OfficerCareer {
            key: career.key.clone(),
            subtype: o.subtype.clone(),
            legendary: o.legendary,
        });
        gpui::div()
            .id(SharedString::from(format!("{scope}-career")))
            .child(
                body(title.to_uppercase())
                    .text_size(ui_length(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(PAPER))
                    .truncate(),
            )
            .when_some(subject, |text, subject| {
                text.tooltip(super::hover_card::HoverCard::new(cx.weak_entity(), subject).builder())
            })
    }

    /// One card for the Court and the Officer Library: portrait on the left, then
    /// attributes, traits and equipment, with the actions (buttons and badges) on the right.
    pub(super) fn roster_card(
        &self,
        scope: &str,
        o: &Officer,
        opens: Option<CardOpens>,
        buttons: Vec<gpui::AnyElement>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let class = CLASSES
            .iter()
            .find(|c| c.0 == o.subtype)
            .unwrap_or(&CLASSES[0]);
        let founder = matches!(opens, Some(CardOpens::Project(Seat::Founder)));
        let age = o
            .age
            .map_or_else(|| "Random age".to_owned(), |age| format!("Age {age}"));
        let portrait_column = col()
            .w(ui_length(136.))
            .flex_shrink_0()
            .items_center()
            .gap_0p5()
            .child(self.officer_portrait(scope, o))
            .child(
                row_ui()
                    .items_center()
                    .gap_1()
                    .child(dot(class.3, 8.))
                    .child(caption(class.1)),
            )
            .child(caption(age));
        // Actions sit on the card's right edge, stacked from the top. The same top padding
        // as the column titles puts the first one level with EQUIPMENT.
        let actions = (!buttons.is_empty()).then(|| {
            col()
                .w(ui_length(ACTIONS_WIDTH))
                .flex_shrink_0()
                .pt_1()
                .gap_1()
                .children(buttons)
        });
        // Packed to the left with an equal gap either side of Traits, which takes only the
        // width its names need.
        let attributes = self.officer_attributes(o, founder);
        let rolled = attributes.as_ref().is_ok_and(|stats| stats.rolled_traits);
        let columns = row_ui()
            .flex_1()
            .min_w_0()
            .items_start()
            .flex_wrap()
            .gap_x_10()
            .gap_y_2()
            .child(
                self.attribute_block(attributes, false, scope, cx)
                    .w(ui_length(280.))
                    .max_w_full(),
            )
            .child(
                self.trait_list(&o.starting_traits, rolled, false, scope, cx)
                    .map(|mut traits| {
                        traits.style().size.width = Some(gpui::Length::Auto);
                        traits
                    })
                    .max_w(ui_length(176.)),
            )
            .child(self.equipment_list(o, scope, cx));
        panel()
            .id(SharedString::from(format!("{scope}-card")))
            .py_2()
            .px_3()
            .when(founder, |card| {
                card.border_3().border_color(rgb(GOLD)).bg(rgb(0x2a2418))
            })
            .when_some(opens, |card, open| {
                card.cursor_pointer()
                    .tab_index(0)
                    .hover(|card| card.border_color(rgb(GOLD)))
                    .focus(|card| card.border_color(rgb(GOLD)))
                    .on_click(cx.listener(move |s, _, window, cx| s.open_card(open, window, cx)))
                    .on_key_down(
                        cx.listener(move |s, event: &gpui::KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter" {
                                s.open_card(open, window, cx);
                            }
                        }),
                    )
            })
            .child(
                row_ui().items_start().gap_2().child(portrait_column).child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            row_ui()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    body(o.name())
                                        .max_w_full()
                                        .text_size(ui_length(17.))
                                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                        .text_color(rgb(if o.legendary { GOLD } else { PAPER }))
                                        .truncate(),
                                )
                                .when(!o.title.is_empty(), |row| {
                                    row.child(caption(o.title.clone()))
                                }),
                        )
                        .child(self.roster_career(scope, o, cx))
                        .child(
                            row_ui()
                                .items_start()
                                .gap_2()
                                .child(columns)
                                .children(actions),
                        ),
                ),
            )
    }

    /// What clicking an officer card opens on the character screen.
    pub(super) fn open_card(
        &mut self,
        opens: CardOpens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Going back returns to this spot in the list.
        self.remember_list_place(cx);
        // A list card opens Character Details itself, never a popup left open earlier.
        if self.popup.is_some() {
            self.close_popup(window, cx);
        }
        match opens {
            CardOpens::Project(seat) => self.edit_officer(seat, window, cx),
            CardOpens::Library(id) => self.edit_saved_officer(id, window, cx),
        }
    }

    /// An officer's portrait. It is part of the card: clicking it opens the officer on the
    /// character screen like the rest of the card, never the portrait picker.
    fn officer_portrait(&self, scope: &str, officer: &Officer) -> Stateful<Div> {
        let armour = officer
            .starting_ancillaries
            .get("armour")
            .map(String::as_str);
        let art = self
            .assigned_portrait(&officer.character)
            .and_then(|(portrait, gallery)| gallery.image(portrait, armour));
        let factor = self.text_size.factor();
        // No frame, like the character sheet's portrait.
        gpui::div()
            .id(SharedString::from(format!("{scope}-portrait")))
            .w(px(120. * factor))
            .h(px(150. * factor))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(match art {
                Some(art) => gpui::div().size_full().flex().child(super::picture(
                    Some(art),
                    "◇",
                    gpui::ObjectFit::Contain,
                )),
                None => col()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(caption("◇"))
                    .child(caption(if officer.art_set.is_empty() {
                        "Campaign default"
                    } else {
                        "No portrait preview"
                    })),
            })
    }
}
