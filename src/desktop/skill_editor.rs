use std::collections::BTreeMap;

use gpui_component::{
    IndexPath,
    button::ButtonVariants as _,
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};

use super::*;
use crate::{config::SkillTree, game::skills::SkillCatalog, startpos::Mode};

#[derive(Clone)]
struct Choice {
    key: String,
    label: String,
    search: String,
}

impl SelectItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone().into()
    }

    fn value(&self) -> &String {
        &self.key
    }

    fn matches(&self, query: &str) -> bool {
        matches_text(query, &[&self.label, &self.search])
    }
}

fn skill_variant(key: &str) -> String {
    let label = key.split('_').find_map(|part| match part {
        "wood" => Some("Champion"),
        "fire" => Some("Vanguard"),
        "earth" => Some("Commander"),
        "metal" => Some("Sentinel"),
        "water" => Some("Strategist"),
        "resolve" => Some("Resolve"),
        "instinct" => Some("Instinct"),
        "authority" => Some("Authority"),
        "expertise" => Some("Expertise"),
        "cunning" => Some("Cunning"),
        _ => None,
    });
    match (label, key.rsplit_once("_alt_")) {
        (Some(label), Some((_, variant))) => format!("{label} · Variant {variant}"),
        (Some(label), None) => label.into(),
        _ => key.trim_start_matches("3k_main_skill_").into(),
    }
}

fn choose(
    window: &mut Window,
    cx: &mut Context<Editor>,
    id: String,
    options: Vec<Choice>,
    current: &str,
    placeholder: &'static str,
    on_change: impl Fn(&mut Editor, &str, &mut Context<Editor>) + 'static,
) -> AnyElement {
    let selected = options
        .iter()
        .position(|choice| choice.key == current)
        .map(IndexPath::new);
    let editor = cx.weak_entity();
    let picker = window.use_keyed_state(SharedString::from(id), cx, move |window, cx| {
        cx.subscribe(
            &cx.entity(),
            move |_, _, event: &SelectEvent<SearchableVec<Choice>>, cx| {
                if let SelectEvent::Confirm(Some(key)) = event {
                    let _ = editor.update(cx, |this, cx| on_change(this, key, cx));
                }
            },
        )
        .detach();
        SelectState::new(SearchableVec::new(options), selected, window, cx).searchable(true)
    });
    Select::new(&picker)
        .placeholder(placeholder)
        .w_full()
        .into_any_element()
}

impl Editor {
    pub(super) fn character_starting_rank(&self) -> u8 {
        self.member().starting_rank.unwrap_or(1)
    }

    pub(super) fn skill_catalog(&self) -> Result<&SkillCatalog, &str> {
        self.character_catalog()?
            .skills
            .as_ref()
            .map_err(String::as_str)
    }

    pub(super) fn skill_editor(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let catalog = match self.skill_catalog() {
            Ok(catalog) => catalog,
            Err(error) => return notice(error.to_owned(), MUTED).into_any_element(),
        };
        let build = self.character();
        let mode = self.attribute_mode;
        let starting_rank = self.character_starting_rank();
        let saved = build.skill_trees.get(&mode);
        let preset = match saved {
            Some(project) => catalog.preset(&project.preset, mode),
            None => catalog.default_preset(&build.subtype, mode),
        };
        let editor_id = match self.seat() {
            crate::config::Seat::Founder => "founder".to_owned(),
            crate::config::Seat::Court(index) => format!("officer-{index}"),
        };
        let picker_id = format!("{editor_id}-{:p}-{}-{}", catalog, mode.key(), build.subtype);
        let mut presets = vec![Choice {
            key: String::new(),
            label: "Class default".into(),
            search: String::new(),
        }];
        presets.extend(catalog.presets(mode).map(|p| Choice {
            key: p.key().to_owned(),
            label: format!("{} · {}", p.title, p.class),
            search: p.key().to_owned(),
        }));
        let saved_key = saved.map_or("", |tree| tree.preset.as_str());
        let picker = choose(
            window,
            cx,
            format!("{picker_id}-preset-{saved_key}"),
            presets,
            saved_key,
            "Choose a base tree",
            move |this, key, cx| {
                let projects = &mut this.character_mut().skill_trees;
                if key.is_empty() {
                    projects.remove(&mode);
                } else if projects
                    .get(&mode)
                    .is_none_or(|project| project.preset != key)
                {
                    projects.insert(
                        mode,
                        SkillTree {
                            preset: key.into(),
                            replacements: BTreeMap::new(),
                            starting_points: BTreeMap::new(),
                        },
                    );
                }
                this.skill_node = None;
                this.set_results_page(0);
                this.edited(cx);
            },
        );
        let modes = row_ui()
            .gap_1()
            .children(Mode::ALL.into_iter().rev().map(|candidate| {
                control(
                    format!("skills-mode-{}", candidate.key()),
                    mode == candidate,
                )
                .child(candidate.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.attribute_mode = candidate;
                    this.skill_node = None;
                    this.set_results_page(0);
                    cx.notify();
                }))
            }));
        let mut view = self.catalog_column().gap_3().child(
            row_ui()
                .flex_shrink_0()
                .flex_wrap()
                .gap_3()
                .items_end()
                .child(col().gap_1().child(caption("Campaign mode")).child(modes))
                .child(
                    col()
                        .min_w(ui_length(220.))
                        .flex_1()
                        .gap_1()
                        .child(caption("Base skill tree"))
                        .child(picker),
                )
                .when(
                    saved.is_some_and(|tree| !tree.replacements.is_empty()),
                    |row| {
                        row.child(
                            control("reset-skill-swaps", false)
                                .child("Reset swaps")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(tree) =
                                        this.character_mut().skill_trees.get_mut(&mode)
                                    {
                                        tree.replacements.clear();
                                    }
                                    this.skill_node = None;
                                    this.edited(cx);
                                })),
                        )
                    },
                ),
        );
        let Some(preset) = preset else {
            return view
                .child(notice(
                    "Choose a skill tree available in this campaign.",
                    CINNABAR,
                ))
                .into_any_element();
        };
        if let Some(error) = saved.and_then(|tree| catalog.resolve(tree, mode, starting_rank).err())
        {
            view = view.child(notice(format!("{error:#}"), CINNABAR));
        }
        let nodes: Vec<_> = preset.nodes(mode).filter(|n| n.visible()).collect();
        let selected = self
            .skill_node
            .as_deref()
            .and_then(|key| nodes.iter().copied().find(|node| node.key() == key));
        // Which slot to change, named by its current skill and place in the tree.
        let mut rows: Vec<f64> = nodes.iter().map(|n| n.position().0).collect();
        rows.sort_by(f64::total_cmp);
        rows.dedup();
        let mut columns: Vec<f64> = nodes.iter().map(|n| n.position().1).collect();
        columns.sort_by(f64::total_cmp);
        columns.dedup();
        let title = |key: &str| {
            catalog
                .skills
                .get(key)
                .map_or_else(|| key.to_owned(), |skill| skill.title.clone())
        };
        let slot_names: Vec<(String, String)> = nodes
            .iter()
            .map(|node| {
                let (tier, indent) = node.position();
                let row = rows.iter().position(|r| *r == tier).unwrap_or_default() + 1;
                let column = columns
                    .iter()
                    .position(|c| *c == indent)
                    .unwrap_or_default()
                    + 1;
                let starting = if node.starting_points(saved) > 0 {
                    " · starting skill"
                } else {
                    ""
                };
                (
                    node.key().to_owned(),
                    format!("Row {row}, column {column}{starting}"),
                )
            })
            .collect();
        let slots: Vec<Choice> = nodes
            .iter()
            .map(|node| {
                let (tier, indent) = node.position();
                let row = rows.iter().position(|r| *r == tier).unwrap_or_default() + 1;
                let column = columns
                    .iter()
                    .position(|c| *c == indent)
                    .unwrap_or_default()
                    + 1;
                let name = title(node.chosen(saved));
                let starting = if node.starting_points(saved) > 0 {
                    " · starting"
                } else {
                    ""
                };
                Choice {
                    key: node.key().to_owned(),
                    label: format!("{name} · row {row}, column {column}{starting}"),
                    search: name,
                }
            })
            .collect();
        let slot_picker = choose(
            window,
            cx,
            format!(
                "{picker_id}-slot-{}-{}-{}",
                preset.key(),
                self.skill_node.as_deref().unwrap_or(""),
                saved.map_or(0, |tree| tree.replacements.len())
            ),
            slots,
            self.skill_node.as_deref().unwrap_or(""),
            "Choose the skill to change",
            |this, key, cx| {
                this.skill_node = Some(key.to_owned());
                this.set_results_page(0);
                this.reveal_passes = super::lazy_cards::REVEAL_PASSES;
                cx.notify();
            },
        );
        view = view.child(
            row_ui()
                .flex_shrink_0()
                .flex_wrap()
                .gap_3()
                .items_end()
                .child(
                    col()
                        .min_w(ui_length(320.))
                        .flex_1()
                        .gap_1()
                        .child(caption("Skill to change"))
                        .child(slot_picker),
                )
                .child(self.skill_filter_bar(catalog, cx)),
        );
        let Some(node) = selected else {
            return view
                .child(body(
                    "Choose a skill to change above, or click a skill in the tree on the character sheet.",
                ))
                .into_any_element();
        };
        let current = node.chosen(saved);
        let query = self.query(cx);
        let filters = self.skill_filters.clone();
        let mut entries: Vec<(&str, &crate::game::skills::Skill)> = catalog
            .choices(preset, node, saved, mode, starting_rank)
            .chain(
                [current, node.skill()]
                    .into_iter()
                    .filter_map(|key| Some((key, catalog.skills.get(key)?))),
            )
            .filter(|(key, skill)| {
                let ability = skill_ability(catalog, key);
                filters.matches(key, ability) && skill_matches(&query, catalog, key, skill)
            })
            .collect();
        // The current skill keeps its place by name; opening the popup scrolls to it. Ties
        // sort by key so dedup sees each skill's copies side by side.
        entries.sort_by_cached_key(|(key, skill)| (skill.title.to_lowercase(), *key));
        entries.dedup_by_key(|(key, _)| *key);
        let page = self.catalog_page(Catalog::Skills, entries.len());
        let current_index = entries[page.range()]
            .iter()
            .position(|(key, _)| *key == current);
        // The selected skill panel takes about a third of the width.
        let columns_count = if window.viewport_size().width < px(1150. * self.text_size.factor()) {
            1
        } else if window.viewport_size().width >= px(1600. * self.text_size.factor()) {
            3
        } else {
            2
        };
        let target = SkillTarget {
            preset: preset.key().to_owned(),
            node: node.key().to_owned(),
            original: node.skill().to_owned(),
            current: current.to_owned(),
            mode,
        };
        let grid = col()
            .gap_2()
            .when(columns_count > 1, |grid| {
                grid.grid().grid_cols(columns_count).items_start()
            })
            .children(
                entries[page.range()]
                    .iter()
                    .enumerate()
                    .map(|(index, (key, skill))| {
                        if self.skill_cards.shows(index) {
                            self.skill_card(catalog, key, skill, &target, cx)
                        } else {
                            self.skill_placeholder(key, skill)
                        }
                    }),
            )
            .on_children_prepainted(
                self.skill_cards.track_revealing(
                    entries[page.range()]
                        .iter()
                        .map(|(key, _)| (*key).to_owned())
                        .collect(),
                    |editor| &mut editor.skill_cards,
                    current_index,
                    &self.results_scroll,
                    self.reveal_passes,
                    cx,
                ),
            )
            .when(entries.is_empty(), |grid| {
                grid.child(body("No skills match this search and these filters."))
            });
        // As in the portrait popup: the choices on the left, the slot's skill on the right.
        let slot = slots_label(&slot_names, node.key());
        view.child(self.search_box())
            .child(self.pagination(Catalog::Skills, page, cx))
            .child(
                row_ui()
                    .flex_1()
                    .min_h_0()
                    .gap_4()
                    .child(self.catalog_results(Catalog::Skills, grid))
                    .child(self.selected_skill_panel(&target, slot, catalog, cx)),
            )
            .into_any_element()
    }

    /// The skill now in the chosen slot, shown in full beside the choices, with a way back
    /// to the tree's original skill.
    fn selected_skill_panel(
        &self,
        target: &SkillTarget,
        slot: String,
        catalog: &SkillCatalog,
        cx: &mut Context<Self>,
    ) -> Div {
        let swapped = target.current != target.original;
        let original = catalog
            .skills
            .get(&target.original)
            .map_or_else(|| target.original.clone(), |skill| skill.title.clone());
        let restore = {
            let target = target.clone();
            cx.listener(move |this, _, _, cx| {
                if let Some(tree) = this.character_mut().skill_trees.get_mut(&target.mode) {
                    tree.replacements.remove(&target.node);
                }
                this.edited(cx);
            })
        };
        selection_panel(
            "selected-skill",
            "SELECTED SKILL",
            Some(slot),
            super::skill_tree::skill_details(self, &target.node, true),
        )
        .when(swapped, |panel| {
            panel.footer(
                row_ui()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(caption(format!("Original skill: {original}")))
                    .child(
                        Button::new("restore-original-skill")
                            .outline()
                            .small()
                            .compact()
                            .label("Restore original")
                            .on_click(restore),
                    ),
            )
        })
        .build()
    }

    /// Kind, ability type and element filters, like the career filters.
    fn skill_filter_bar(&self, catalog: &SkillCatalog, cx: &mut Context<Self>) -> Div {
        let filters = &self.skill_filters;
        let kinds = ability_types(catalog);
        let selected_kind = filters
            .ability_type
            .as_ref()
            .and_then(|kind| kinds.iter().position(|k| k == kind));
        let mut kind_choices: Vec<(Option<usize>, SharedString)> =
            vec![(None, "Any ability type".into())];
        kind_choices.extend(
            kinds
                .iter()
                .enumerate()
                .map(|(i, kind)| (Some(i), kind.clone().into())),
        );
        row_ui()
            .gap_3()
            .items_end()
            .flex_wrap()
            .child(super::catalog::filter_menu(
                "Kind",
                vec![
                    (None, "All skills"),
                    (Some(SkillKind::Active), "Active abilities"),
                    (Some(SkillKind::Passive), "Passive abilities"),
                    (Some(SkillKind::Effects), "Effects only"),
                ],
                filters.kind,
                |this, kind| this.skill_filters.kind = kind,
                cx,
            ))
            .child(super::catalog::filter_menu(
                "Ability type",
                kind_choices,
                selected_kind,
                |this, index| {
                    let kinds = this.skill_catalog().map(ability_types).unwrap_or_default();
                    this.skill_filters.ability_type = index.and_then(|i| kinds.get(i).cloned());
                },
                cx,
            ))
            .child(super::catalog::filter_menu(
                "Element",
                vec![
                    (None, "All elements"),
                    (Some("wood"), "Wood"),
                    (Some("fire"), "Fire"),
                    (Some("earth"), "Earth"),
                    (Some("metal"), "Metal"),
                    (Some("water"), "Water"),
                ],
                filters.element,
                |this, element| this.skill_filters.element = element,
                cx,
            ))
            .when(*filters != SkillFilters::default(), |row| {
                row.child(
                    Button::new("clear-skill-filters")
                        .ghost()
                        .small()
                        .label("Reset filters")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.skill_filters = SkillFilters::default();
                            this.set_results_page(0);
                            cx.notify();
                        })),
                )
            })
    }

    /// A skill as a card: icon, name and kind, its effects, ability details and description,
    /// and a button that puts it in the chosen slot.
    fn skill_card(
        &self,
        catalog: &SkillCatalog,
        key: &str,
        skill: &crate::game::skills::Skill,
        target: &SkillTarget,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let icon = skill
            .icon
            .as_ref()
            .and_then(|(index, path)| self.catalog_art(*index, path));
        let ability = skill_ability(catalog, key);
        let chosen = target.current == key;
        let tags = match ability {
            Some(ability) => {
                let kind = if ability.passive {
                    "Passive ability"
                } else {
                    "Active ability"
                };
                if ability.kind.is_empty() {
                    kind.to_owned()
                } else {
                    format!("{kind} · {}", ability.kind)
                }
            }
            None => "Effects".to_owned(),
        };
        // Several skills share a name; the class or attribute and variant tell them apart.
        let tags = format!("{tags} · {}", skill_variant(key));
        let select = {
            let target = target.clone();
            let key = key.to_owned();
            cx.listener(move |this, _, _, cx| {
                let tree = this
                    .character_mut()
                    .skill_trees
                    .entry(target.mode)
                    .or_insert_with(|| SkillTree {
                        preset: target.preset.clone(),
                        replacements: BTreeMap::new(),
                        starting_points: BTreeMap::new(),
                    });
                if key == target.original {
                    tree.replacements.remove(&target.node);
                } else {
                    tree.replacements.insert(target.node.clone(), key.clone());
                }
                this.edited(cx);
            })
        };
        panel()
            .id(SharedString::from(format!("skill-choice-{key}")))
            .min_w_0()
            .px_3()
            .py_2()
            .gap_2()
            .when(chosen, |card| card.border_color(rgb(GOLD)))
            .child(
                row_ui()
                    .gap_3()
                    .items_start()
                    .child(div().size(ui_length(40.)).flex_shrink_0().child(picture(
                        icon,
                        "◇",
                        ObjectFit::Contain,
                    )))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                body(skill.title.clone())
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(PAPER)),
                            )
                            .child(caption(tags))
                            .when(key == target.original && !chosen, |title| {
                                title.child(caption("Original skill"))
                            }),
                    )
                    .child(
                        Button::new("select-skill")
                            .outline()
                            .small()
                            .compact()
                            .selected(chosen)
                            .label(if chosen { "Selected" } else { "Select" })
                            .on_click(select),
                    ),
            )
            .children(catalog.effects_at(key, 1).iter().map(|effect| {
                super::hover_card::effect_row(
                    self,
                    effect.icon.as_ref(),
                    &effect.label,
                    effect.scope.as_deref(),
                )
            }))
            .when_some(ability, |card, ability| {
                card.when(!ability.conditions.is_empty(), |card| {
                    card.child(caption(format!(
                        "Can use if: {}",
                        ability.conditions.join(" · ")
                    )))
                })
                .when(!ability.stats.is_empty(), |card| {
                    card.child(caption(
                        ability
                            .stats
                            .iter()
                            .map(|(value, label)| format!("{value} {label}"))
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ))
                })
            })
            .when(!skill.description.trim().is_empty(), |card| {
                card.child(
                    super::hover_card::description(&skill.description)
                        .italic()
                        .text_color(rgb(super::hover_card::FLAVOUR)),
                )
            })
    }

    /// An empty card with the measured (or estimated) height of a skill card out of view.
    fn skill_placeholder(&self, key: &str, skill: &crate::game::skills::Skill) -> Stateful<Div> {
        let height = self.skill_cards.height(key).unwrap_or_else(|| {
            let factor = self.text_size.factor();
            let width = self.skill_cards.width().unwrap_or(300. * factor);
            let lines = super::lazy_cards::lines(&skill.description, width, factor);
            (110. + lines * 20.) * factor
        });
        panel()
            .id(SharedString::from(format!("skill-choice-{key}")))
            .min_w_0()
            .p_0()
            .h(px(height))
    }
}

/// The panel beside a popup's cards with the current choice shown in full, as the portrait
/// popup shows the selected portrait. It scrolls within the room the cards take, so a long
/// card never stretches the popup, at any text size.
pub(super) struct SelectionPanel {
    id: &'static str,
    heading: &'static str,
    detail: Option<String>,
    contents: AnyElement,
    footer: Option<AnyElement>,
}

pub(super) fn selection_panel(
    id: &'static str,
    heading: &'static str,
    detail: Option<String>,
    contents: impl IntoElement,
) -> SelectionPanel {
    SelectionPanel {
        id,
        heading,
        detail,
        contents: contents.into_any_element(),
        footer: None,
    }
}

impl SelectionPanel {
    pub(super) fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    pub(super) fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    pub(super) fn build(self) -> Div {
        panel()
            .w(relative(0.32))
            .min_w(ui_length(300.))
            .max_w(ui_length(440.))
            .flex_shrink_0()
            .p_0()
            .relative()
            .overflow_hidden()
            .child(
                col()
                    .id(self.id)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .overflow_y_scroll()
                    .p_3()
                    .gap_3()
                    .child(
                        col()
                            .gap_1()
                            .child(caption(self.heading).text_color(rgb(GOLD)))
                            .when_some(self.detail, |title, detail| title.child(caption(detail))),
                    )
                    .child(self.contents)
                    .children(self.footer),
            )
    }
}

fn slots_label(slots: &[(String, String)], node: &str) -> String {
    slots
        .iter()
        .find(|(key, _)| key == node)
        .map_or_else(String::new, |(_, label)| label.clone())
}

/// The battle ability types in the catalog, such as "Melee Attack", sorted.
fn ability_types(catalog: &SkillCatalog) -> Vec<String> {
    let mut kinds: Vec<String> = catalog
        .abilities
        .values()
        .map(|ability| ability.kind.clone())
        .filter(|kind| !kind.is_empty())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// Where a chosen skill goes.
#[derive(Clone)]
struct SkillTarget {
    preset: String,
    node: String,
    original: String,
    current: String,
    mode: Mode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SkillKind {
    Active,
    Passive,
    Effects,
}

/// The skill popup's filters.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct SkillFilters {
    kind: Option<SkillKind>,
    ability_type: Option<String>,
    element: Option<&'static str>,
}

impl SkillFilters {
    fn matches(&self, key: &str, ability: Option<&crate::game::skills::Ability>) -> bool {
        let kind = match ability {
            Some(ability) if ability.passive => SkillKind::Passive,
            Some(_) => SkillKind::Active,
            None => SkillKind::Effects,
        };
        self.kind.is_none_or(|wanted| wanted == kind)
            && self
                .ability_type
                .as_ref()
                .is_none_or(|wanted| ability.is_some_and(|a| &a.kind == wanted))
            && self
                .element
                .is_none_or(|element| key.split('_').any(|part| part == element))
    }
}

/// The battle ability a skill grants, if any.
fn skill_ability<'a>(
    catalog: &'a SkillCatalog,
    key: &str,
) -> Option<&'a crate::game::skills::Ability> {
    catalog
        .effects_at(key, 1)
        .iter()
        .find_map(|effect| catalog.abilities.get(effect.ability.as_ref()?))
}

/// Related words, so "heal", "healer" and "mending" all find healing skills, and
/// "splash damage" finds splash attacks. Stems match the start of words.
const SYNONYMS: &[&[&str]] = &[
    &[
        "heal",
        "mend",
        "restor",
        "recover",
        "replenish",
        "regenerat",
        "cure",
        "hit point",
        "health",
    ],
    &["damage", "attack", "power", "strike", "hit"],
    &["splash", "area", "cleave", "sweep"],
    &["speed", "movement", "fast", "quick", "haste", "march"],
    &[
        "morale",
        "rally",
        "inspir",
        "leadership",
        "fear",
        "scare",
        "terror",
    ],
    &[
        "defen", "armour", "armor", "block", "evasion", "protect", "shield", "parry",
    ],
    &[
        "ranged",
        "missile",
        "archer",
        "bow",
        "arrow",
        "projectile",
        "reload",
    ],
    &["charge", "impact"],
    &["fire", "burn", "flame", "ignit"],
    &["cooldown", "recharge"],
];
const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "that", "does", "do", "with", "for", "skill", "skills", "and", "of",
];

/// Whether every word of the search finds the skill: in its name, description,
/// effects or ability details, directly or through a related word.
fn skill_matches(
    query: &str,
    catalog: &SkillCatalog,
    key: &str,
    skill: &crate::game::skills::Skill,
) -> bool {
    let words: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() > 1 && !STOP_WORDS.contains(word))
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        return true;
    }
    let mut text = format!(
        "{} {} {}",
        skill.title,
        skill.description,
        key.replace('_', " ")
    );
    for effect in catalog.effects_at(key, 1) {
        text.push(' ');
        text.push_str(&effect.label);
        if let Some(scope) = &effect.scope {
            text.push(' ');
            text.push_str(scope);
        }
    }
    if let Some(ability) = skill_ability(catalog, key) {
        text.push(' ');
        text.push_str(&ability.title);
        text.push(' ');
        text.push_str(&ability.kind);
        for condition in &ability.conditions {
            text.push(' ');
            text.push_str(condition);
        }
        for (_, label) in &ability.stats {
            text.push(' ');
            text.push_str(label);
        }
    }
    let text = text.to_lowercase();
    words.iter().all(|word| {
        let related = SYNONYMS.iter().find(|group| {
            group.iter().any(|stem| {
                (word.len() >= 3 && stem.starts_with(word.as_str())) || word.starts_with(stem)
            })
        });
        match related {
            Some(group) => {
                group.iter().any(|stem| text.contains(stem)) || text.contains(word.as_str())
            }
            None => text.contains(word.as_str()),
        }
    })
}
