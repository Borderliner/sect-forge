//! The skill tree drawn on the character sheet, laid out like the game's: three rows of
//! five round skills joined by arrows, with a game-style card on hover.

use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, SharedString, Stateful, WeakEntity, Window,
    div, prelude::*, px, rgb,
};

use super::{
    CLASSES, Editor, GOLD, INK, LINE, PAPER, Popup, caption, col, picture, row_ui,
    ui_length,
};
use crate::{
    config::SkillTree,
    game::{
        field,
        skills::{Node, Preset, SkillCatalog},
    },
};

/// Node size and the gaps between columns and rows, at the default text size.
const NODE: f32 = 58.;
const ROW_GAP: f32 = 24.;
const IDLE_LINK: u32 = 0x5a5a52;
const DESCRIPTION: u32 = 0xc8a85a;

/// The tabs under the attributes on the character sheet.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum SheetTab {
    #[default]
    Skills,
    Military,
}

impl Editor {
    /// The skill tree the edited character uses in the current campaign mode, and any
    /// skills swapped into it.
    pub(super) fn current_skill_tree(
        &self,
        picker: bool,
    ) -> Option<(&SkillCatalog, &Preset, Option<&SkillTree>)> {
        let catalog = self.skill_catalog().ok()?;
        let build = self.character();
        let mode = self.attribute_mode;
        let saved = build.skill_trees.get(&mode);
        if let Some(key) = self.skill_template_preview.as_ref().filter(|_| picker) {
            let preset = if key.is_empty() {
                catalog.default_preset(&build.subtype, mode)
            } else {
                catalog.preset(key, mode)
            }?;
            return Some((catalog, preset, None));
        }
        let preset = match saved {
            Some(project) => catalog.preset(&project.preset, mode),
            None => catalog.default_preset(&build.subtype, mode),
        }?;
        Some((catalog, preset, saved))
    }

    /// The Skills and Military tabs on the character sheet, each half the sheet's width.
    /// There is no Edit button: clicking a skill or a unit slot opens its picker.
    fn sheet_tabs(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let read_only = self.character_read_only();
        let tab = |kind: SheetTab, title: &'static str, cx: &mut Context<Self>| {
            let active = self.sheet_tab == kind;
            row_ui()
                .id(SharedString::from(format!("sheet-tab-{title}")))
                .when(read_only, |header| {
                    header.tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new(
                            "To change, click the Edit button to enter Edit mode",
                        )
                        .build(window, cx)
                    })
                })
                .flex_1()
                .min_w_0()
                .h(ui_length(34.))
                .gap_2()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded_t(px(4.))
                .border_b_2()
                .map(|header| {
                    if active {
                        header.bg(rgb(super::LIFT)).border_color(rgb(GOLD))
                    } else {
                        header
                            .border_color(rgb(LINE))
                            .hover(|style| style.bg(rgb(super::CARD)))
                    }
                })
                .child(
                    div()
                        .text_size(ui_length(13.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(if active { GOLD } else { super::MUTED }))
                        .child(title.to_uppercase()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sheet_tab = kind;
                    cx.notify();
                }))
        };
        row_ui()
            .w(px(width))
            .max_w_full()
            .gap(px(20. * self.text_size.factor()))
            .items_end()
            .child(tab(SheetTab::Skills, "Skills", cx))
            .child(tab(SheetTab::Military, "Military", cx))
    }

    /// The tabbed panel under the attributes: the skill tree or the retinue. Both keep at
    /// least the tree's height so switching tabs doesn't move the sheet.
    pub(super) fn skill_tree_panel(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let factor = self.text_size.factor();
        let sheet_width =
            width.clamp(1., super::attribute_preview::SHEET_DETAILS_WIDTH * factor);
        let tree_height = (3. * NODE + 2. * ROW_GAP) * factor;
        let content = match self.sheet_tab {
            SheetTab::Skills => self.skill_board(width, false, cx),
            SheetTab::Military => self.retinue_overview(sheet_width, cx).into_any_element(),
        };
        col()
            .pt_2()
            .gap_3()
            .child(self.sheet_tabs(sheet_width, cx))
            .child(div().min_h(px(tree_height)).child(content))
    }

    pub(super) fn picker_node<'a>(
        &self,
        preset: &'a Preset,
        saved: Option<&SkillTree>,
    ) -> Option<&'a Node> {
        let nodes = || preset.nodes(self.attribute_mode).filter(|n| n.visible());
        nodes()
            .find(|n| Some(n.key()) == self.skill_node.as_deref())
            .or_else(|| nodes().find(|n| n.starting_points(saved) > 0))
            .or_else(|| nodes().next())
    }

    pub(super) fn skill_board(
        &self,
        available_width: f32,
        picker: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((catalog, preset, saved)) = self.current_skill_tree(picker) else {
            return col()
                .pt_2()
                .gap_2()
                .child(caption("No skill tree in the selected campaign mode."))
                .into_any_element();
        };
        let mode = self.attribute_mode;
        let nodes: Vec<&Node> = preset.nodes(mode).filter(|node| node.visible()).collect();
        let mut columns: Vec<f64> = nodes.iter().map(|node| node.position().1).collect();
        columns.sort_by(f64::total_cmp);
        columns.dedup();
        let mut rows: Vec<f64> = nodes.iter().map(|node| node.position().0).collect();
        rows.sort_by(f64::total_cmp);
        rows.dedup();
        let factor = self.text_size.factor();
        let count = columns.len().max(1) as f32;
        let (size, column_gap) = if picker {
            let gap = 10. * factor;
            // Keep rare wide trees scrollable instead of shrinking nodes below a usable target.
            let node_size =
                ((available_width - (count - 1.) * gap) / count).clamp(44., 72. * factor);
            (node_size, gap)
        } else {
            let node_size = NODE * factor;
            let width = available_width.min(super::attribute_preview::SHEET_DETAILS_WIDTH * factor);
            let gap = ((width - count * node_size) / (count - 1.).max(1.)).max(8. * factor);
            (node_size, gap)
        };
        let row_gap = if picker { 14. } else { ROW_GAP } * factor;
        let cell = |node: &Node| {
            let (tier, indent) = node.position();
            let column = columns
                .iter()
                .position(|c| *c == indent)
                .unwrap_or_default();
            let row = rows.iter().position(|r| *r == tier).unwrap_or_default();
            (
                column as f32 * (size + column_gap),
                row as f32 * (size + row_gap),
            )
        };
        let tone = CLASSES
            .iter()
            .find(|class| class.0 == self.character().subtype)
            .map_or(GOLD, |class| class.3);
        let mut board = div()
            .relative()
            .flex_shrink_0()
            .w(px(
                columns.len().max(1) as f32 * (size + column_gap) - column_gap
            ))
            .h(px(rows.len().max(1) as f32 * (size + row_gap) - row_gap));
        // Links first, so the skills draw over them.
        for link in preset.links(mode) {
            let (Some(parent), Some(child)) = (
                nodes.iter().find(|n| n.key() == field(link, "parent_key")),
                nodes.iter().find(|n| n.key() == field(link, "child_key")),
            ) else {
                continue;
            };
            let (from, to) = (cell(parent), cell(child));
            let colour = if parent.starting_points(saved) > 0 && child.starting_points(saved) > 0 {
                tone
            } else {
                IDLE_LINK
            };
            board = board.child(connector(from, to, size, colour));
        }
        let editor = cx.weak_entity();
        let selected = picker
            .then(|| self.picker_node(preset, saved))
            .flatten()
            .map(Node::key);
        for node in &nodes {
            let (x, y) = cell(node);
            board = board.child(
                self.skill_node(
                    catalog,
                    node,
                    saved,
                    tone,
                    size,
                    picker,
                    selected == Some(node.key()),
                    editor.clone(),
                    cx,
                )
                .absolute()
                .left(px(x))
                .top(px(y)),
            );
        }
        div()
            .id(if picker {
                "picker-tree-board"
            } else {
                "sheet-tree-board"
            })
            .w_full()
            .min_w_0()
            .overflow_x_scroll()
            .child(board)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn skill_node(
        &self,
        catalog: &SkillCatalog,
        node: &Node,
        project: Option<&SkillTree>,
        tone: u32,
        size: f32,
        picker: bool,
        selected: bool,
        editor: WeakEntity<Editor>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let current = node.chosen(project);
        let icon = catalog
            .skills
            .get(current)
            .and_then(|skill| skill.icon.as_ref())
            .and_then(|(index, path)| self.catalog_art(*index, path));
        let starting = node.starting_points(project) > 0;
        let swapped = node.skill() != current;
        let key = node.key().to_owned();
        div()
            .id(gpui::SharedString::from(format!(
                "{}-skill-{key}",
                if picker { "picker" } else { "sheet" }
            )))
            .size(px(size))
            .rounded_full()
            .border_2()
            .border_color(rgb(if swapped {
                GOLD
            } else if starting {
                tone
            } else {
                LINE
            }))
            .when(selected, |n| n.border(px(3.)).border_color(rgb(PAPER)))
            .bg(rgb(INK))
            .overflow_hidden()
            .when(!self.character_read_only(), |circle| {
                circle.cursor_pointer()
            })
            .child(
                div()
                    .size_full()
                    .flex()
                    .when(!starting, |art| art.opacity(0.45))
                    .child(picture(icon, "◇", ObjectFit::Contain)),
            )
            .when(!starting, |circle| {
                circle.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .text_size(px(size * 0.26))
                        .child("🔒"),
                )
            })
            .tooltip(
                SkillCard {
                    editor,
                    node: key.clone(),
                    picker,
                }
                .builder(),
            )
            .when(!self.character_read_only(), |button| {
                let activate =
                    move |this: &mut Editor, window: &mut Window, cx: &mut Context<Editor>| {
                        if !picker {
                            this.open_popup(Popup::Skills, window, cx);
                        }
                        this.skill_node = Some(key.clone());
                        this.skill_candidate = None;
                        this.set_results_page(0);
                        this.reveal_passes = super::lazy_cards::REVEAL_PASSES;
                        cx.notify();
                    };
                let click = activate.clone();
                button
                    .tab_index(0)
                    .focus(|s| s.border_color(rgb(PAPER)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        click(s, w, cx);
                    }))
                    .on_key_down(cx.listener(move |s, event: &gpui::KeyDownEvent, w, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            activate(s, w, cx);
                        }
                    }))
            })
    }
}

/// A line between two skills with an arrow at the child's end. Links in the game's trees
/// join neighbours in the same row or column.
fn connector(from: (f32, f32), to: (f32, f32), size: f32, colour: u32) -> Div {
    let half = size / 2.;
    let arrow = |glyph: &'static str| {
        div()
            .absolute()
            .text_size(px(10.))
            .line_height(px(10.))
            .text_color(rgb(colour))
            .child(glyph)
    };
    if (from.1 - to.1).abs() < 0.5 {
        // Same row.
        let (left, right) = (from.0.min(to.0) + size, from.0.max(to.0));
        let y = from.1 + half;
        let toward_left = to.0 < from.0;
        div()
            .absolute()
            .left(px(left))
            .top(px(y - 1.))
            .w(px((right - left).max(0.)))
            .h(px(2.))
            .bg(rgb(colour))
            .child(if toward_left {
                arrow("◀").left(px(-1.)).top(px(-4.))
            } else {
                arrow("▶").right(px(-1.)).top(px(-4.))
            })
    } else {
        // Same column.
        let (top, bottom) = (from.1.min(to.1) + size, from.1.max(to.1));
        let x = from.0 + half;
        let toward_top = to.1 < from.1;
        div()
            .absolute()
            .left(px(x - 1.))
            .top(px(top))
            .w(px(2.))
            .h(px((bottom - top).max(0.)))
            .bg(rgb(colour))
            .child(if toward_top {
                arrow("▲").left(px(-4.)).top(px(-2.))
            } else {
                arrow("▼").left(px(-4.)).bottom(px(-2.))
            })
    }
}

/// The game-style card for a skill: its icon and name, each effect with its icon, and the
/// skill's description.
#[derive(Clone)]
struct SkillCard {
    editor: WeakEntity<Editor>,
    node: String,
    picker: bool,
}

impl SkillCard {
    fn builder(self) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
        move |_, cx| cx.new(|_| self.clone()).into()
    }
}

impl Render for SkillCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(editor) = self.editor.upgrade() else {
            return col();
        };
        skill_details(editor.read(cx), &self.node, None, self.picker, false)
    }
}

/// The skill in a tree slot as the game shows it: the skill's card, then a card for each
/// battle ability it grants. `wide` fills the container instead of a hover card's width.
pub(super) fn skill_details(
    editor: &Editor,
    node_key: &str,
    candidate: Option<&str>,
    picker: bool,
    wide: bool,
) -> Div {
    let cards = col().gap_2();
    let card = super::hover_card::frame().gap_3();
    let card = if wide {
        card.w_full()
    } else {
        card.w(ui_length(380.))
    };
    {
        let Some((catalog, preset, saved)) = editor.current_skill_tree(picker) else {
            return cards;
        };
        let Some(node) = preset
            .nodes(editor.attribute_mode)
            .find(|node| node.key() == node_key)
        else {
            return cards;
        };
        let current = candidate.unwrap_or_else(|| node.chosen(saved));
        let Some(skill) = catalog.skills.get(current) else {
            return cards;
        };
        let starting_points = node.starting_points(saved);
        let effects = catalog.effects_at(current, starting_points);
        let abilities: Vec<_> = effects
            .iter()
            .filter_map(|effect| catalog.abilities.get(effect.ability.as_ref()?))
            .collect();
        let icon = skill
            .icon
            .as_ref()
            .and_then(|(index, path)| editor.catalog_art(*index, path));
        let mode = editor.attribute_mode;
        let parent_names = |keys: &std::collections::BTreeSet<&str>| {
            preset
                .nodes(mode)
                .filter(|n| keys.contains(n.key()))
                .map(|n| {
                    let key = n.chosen(saved);
                    catalog
                        .skills
                        .get(key)
                        .map_or_else(|| key.to_owned(), |skill| skill.title.clone())
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut requirements = Vec::new();
        if starting_points > 0 {
            requirements.push(format!(
                "Learned at starting rank {}",
                editor.character_starting_rank()
            ));
        } else if let Some(rule) = preset.prerequisites(mode).get(node.key()) {
            if !rule.required.is_empty() {
                requirements.push(format!("Learn all of {}", parent_names(&rule.required)));
            }
            if rule.minimum > 0 {
                requirements.push(format!(
                    "Learn {} of these linked skills · {}",
                    rule.minimum,
                    parent_names(&rule.alternatives)
                ));
            }
        }
        if skill.rank > 0 {
            requirements.push(format!("Requires rank {}", skill.rank + 1));
        }
        let status = if candidate.is_some() {
            Some("Replacement preview")
        } else {
            match (starting_points > 0, node.skill() != current) {
                (true, false) => Some("Starting skill"),
                (true, true) => Some("Starting skill · swapped in"),
                (false, true) => Some("Swapped in"),
                (false, false) => None,
            }
        };
        let card = card
            .child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .size(ui_length(52.))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(PAPER))
                            .bg(rgb(INK))
                            .overflow_hidden()
                            .child(picture(icon, "◇", ObjectFit::Contain)),
                    )
                    .child(
                        col()
                            .gap_1()
                            .child(
                                super::body(skill.title.to_uppercase())
                                    .text_size(ui_length(16.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(PAPER)),
                            )
                            .when_some(status, |title, status| title.child(caption(status))),
                    ),
            )
            .children(requirements.into_iter().map(caption))
            .children(effects.iter().map(|effect| {
                super::hover_card::effect_row(
                    editor,
                    effect.icon.as_ref(),
                    &effect.label,
                    effect.scope.as_deref(),
                )
            }))
            .when(!skill.description.trim().is_empty(), |card| {
                card.child(
                    div().pt_2().border_t_1().border_color(rgb(LINE)).child(
                        super::hover_card::description(&skill.description)
                            .italic()
                            .text_color(rgb(DESCRIPTION)),
                    ),
                )
            });
        cards.child(card).children(
            abilities
                .into_iter()
                .map(|ability| ability_card(editor, ability, wide)),
        )
    }
}

/// The game's ability card: icon, name and type, when it can be used, its stat changes,
/// and its duration and cooldown.
fn ability_card(editor: &Editor, ability: &crate::game::skills::Ability, wide: bool) -> Div {
    let icon = ability
        .icon
        .as_ref()
        .and_then(|(index, path)| editor.catalog_art(*index, path));
    let divider = || div().h(px(1.)).bg(rgb(LINE));
    let figure = |value: String, label: String, tone: u32| {
        row_ui()
            .gap_3()
            .child(
                super::body(value)
                    .w(ui_length(64.))
                    .flex_shrink_0()
                    .text_color(rgb(tone))
                    .font_weight(gpui::FontWeight::BOLD),
            )
            .child(super::body(label).text_color(rgb(PAPER)))
    };
    let mut timing = Vec::new();
    if let Some(duration) = ability.duration {
        timing.push((format!("{duration}s"), "Duration".to_owned()));
    }
    if let Some(cooldown) = ability.cooldown {
        timing.push((format!("{cooldown}s"), "Cooldown".to_owned()));
    }
    if let Some(uses) = ability.uses {
        timing.push((uses.to_string(), "Uses per battle".to_owned()));
    }
    let frame = super::hover_card::frame();
    if wide {
        frame.w_full()
    } else {
        frame.w(ui_length(380.))
    }
    .gap_3()
    .child(
        row_ui()
            .gap_3()
            .items_center()
            .child(
                div()
                    .size(ui_length(52.))
                    .flex_shrink_0()
                    .rounded_full()
                    .overflow_hidden()
                    .child(picture(icon, "◇", ObjectFit::Contain)),
            )
            .child(
                col()
                    .gap_1()
                    .child(
                        super::body(ability.title.to_uppercase())
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(PAPER)),
                    )
                    .when(!ability.kind.is_empty(), |title| {
                        title.child(super::body(ability.kind.clone()).text_color(rgb(PAPER)))
                    }),
            ),
    )
    .when(!ability.conditions.is_empty(), |card| {
        card.child(
            col()
                .gap_1()
                .child(
                    super::body("Can use if:")
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(PAPER)),
                )
                .children(
                    ability
                        .conditions
                        .iter()
                        .map(|condition| super::body(condition.clone()).text_color(rgb(PAPER))),
                ),
        )
    })
    .when(!ability.stats.is_empty(), |card| {
        card.child(divider())
            .child(
                col()
                    .gap_1()
                    .children(ability.stats.iter().map(|(value, label)| {
                        let tone = if value.starts_with('-') {
                            0xd05a4e
                        } else {
                            PAPER
                        };
                        figure(value.clone(), label.clone(), tone)
                    })),
            )
    })
    .when(!timing.is_empty(), |card| {
        card.child(divider()).child(
            col().gap_1().children(
                timing
                    .into_iter()
                    .map(|(value, label)| figure(value, label, super::MUTED)),
            ),
        )
    })
}
