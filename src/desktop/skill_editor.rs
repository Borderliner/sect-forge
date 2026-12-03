use std::collections::BTreeMap;

use gpui_component::button::ButtonVariants as _;

use super::*;
use crate::{config::SkillTree, game::skills::SkillCatalog, startpos::Mode};

use super::catalog::{Choice, choose};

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
        let displayed = self.current_skill_tree(true);
        let saved_key = saved.map_or("", |tree| tree.preset.as_str());
        let shown_key = self.skill_template_preview.as_deref().unwrap_or(saved_key);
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
        let picker = choose(
            window,
            cx,
            format!("{picker_id}-preset-{shown_key}"),
            presets,
            shown_key,
            "Choose a base tree",
            move |this, key, cx| {
                let current = this
                    .character()
                    .skill_trees
                    .get(&mode)
                    .map_or("", |t| t.preset.as_str());
                this.skill_template_preview = (key != current).then(|| key.into());
                this.skill_node = None;
                this.skill_candidate = None;
                this.set_results_page(0);
                cx.notify();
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
                    this.skill_template_preview = None;
                    this.skill_candidate = None;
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
                        .child(caption("Tree template"))
                        .child(picker),
                )
                .when(
                    self.skill_template_preview.is_none()
                        && saved.is_some_and(|tree| !tree.replacements.is_empty()),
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
                                    this.skill_candidate = None;
                                    this.edited(cx);
                                })),
                        )
                    },
                ),
        );
        let Some((_, preset, saved)) = displayed else {
            return view
                .child(notice(
                    "Choose a tree available in this campaign.",
                    CINNABAR,
                ))
                .into_any_element();
        };
        let factor = self.text_size.factor();
        let content_width = f32::from(self.popup_size(window).width) - 24. * factor - 2.;
        let inspector_width = (content_width * 0.37).min(440. * factor);
        let board_panel_width = if self.skill_template_preview.is_some() {
            (content_width - 12. * factor) / 2.
        } else {
            inspector_width
        };
        let board = self.skill_board(board_panel_width - 24. * factor - 2., true, cx);
        if self.skill_template_preview.is_some() {
            let existing = build.skill_trees.get(&mode);
            let mut resets = Vec::new();
            if existing.is_some_and(|tree| !tree.replacements.is_empty()) {
                resets.push("skill swaps");
            }
            if existing.is_some_and(|tree| !tree.starting_points.is_empty()) {
                resets.push("custom starting skills");
            }
            let node = self.picker_node(preset, None);
            return view
                .child(
                    row_ui()
                        .flex_1()
                        .min_h_0()
                        .gap_3()
                        .child(
                            panel()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .child(self.heading(preset.title.clone(), 22.))
                                .child(caption(format!(
                                    "{} · {} visible skills",
                                    mode.label(),
                                    preset.nodes(mode).filter(|n| n.visible()).count()
                                )))
                                .child(board)
                                .when(!resets.is_empty(), |p| {
                                    p.child(body(format!(
                                        "Applying this tree resets {} for {}.",
                                        resets.join(" and "),
                                        mode.label()
                                    )))
                                })
                                .child(
                                    row_ui()
                                        .gap_2()
                                        .child(
                                            Button::new("use-template")
                                                .label("Use this tree")
                                                .on_click(cx.listener(move |s, _, _, cx| {
                                                    let Some(key) = s.skill_template_preview.take()
                                                    else {
                                                        return;
                                                    };
                                                    let trees = &mut s.character_mut().skill_trees;
                                                    if key.is_empty() {
                                                        trees.remove(&mode);
                                                    } else {
                                                        trees.insert(
                                                            mode,
                                                            SkillTree {
                                                                preset: key,
                                                                replacements: BTreeMap::new(),
                                                                starting_points: BTreeMap::new(),
                                                            },
                                                        );
                                                    }
                                                    s.skill_node = None;
                                                    s.skill_candidate = None;
                                                    s.set_results_page(0);
                                                    s.edited(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("keep-template")
                                                .outline()
                                                .label("Keep current tree")
                                                .on_click(cx.listener(|s, _, _, cx| {
                                                    s.skill_template_preview = None;
                                                    s.skill_node = None;
                                                    s.skill_candidate = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .when_some(node, |row, node| {
                            row.child(
                                col()
                                    .id("template-node-details")
                                    .min_w_0()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(super::skill_tree::skill_details(
                                        self,
                                        node.key(),
                                        None,
                                        true,
                                        true,
                                    )),
                            )
                        }),
                )
                .into_any_element();
        }
        if let Some(error) = saved.and_then(|tree| catalog.resolve(tree, mode, starting_rank).err())
        {
            view = view.child(notice(format!("{error:#}"), CINNABAR));
        }
        let Some(node) = self.picker_node(preset, saved) else {
            return view
                .child(board)
                .child(body("This tree has no visible skills in this mode."))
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
        let columns_count = self.choice_columns(window);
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
                            self.skill_placeholder(key)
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
        let preview = self
            .skill_candidate
            .as_deref()
            .filter(|key| *key != current && catalog.skills.contains_key(*key));
        let current_name = catalog
            .skills
            .get(current)
            .map_or(current, |skill| skill.title.as_str());
        let mut detail = col()
            .gap_2()
            .child(caption(format!("{} · {}", preset.title, mode.label())).text_color(rgb(GOLD)))
            .child(board)
            .child(caption(format!("Current skill · {current_name}")));
        if let Some(key) = preview {
            let target = target.clone();
            let key = key.to_owned();
            detail = detail.child(
                Button::new("apply-skill")
                    .label(format!("Use {}", catalog.skills[&key].title))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let mut tree = s
                            .character()
                            .skill_trees
                            .get(&target.mode)
                            .cloned()
                            .unwrap_or_else(|| SkillTree {
                                preset: target.preset.clone(),
                                replacements: BTreeMap::new(),
                                starting_points: BTreeMap::new(),
                            });
                        if key == target.original {
                            tree.replacements.remove(&target.node);
                        } else {
                            tree.replacements.insert(target.node.clone(), key.clone());
                        }
                        if s.skill_catalog().is_ok_and(|c| {
                            c.resolve(&tree, target.mode, s.character_starting_rank())
                                .is_ok()
                        }) {
                            s.character_mut().skill_trees.insert(target.mode, tree);
                            s.skill_candidate = None;
                            s.edited(cx);
                        }
                    })),
            );
        } else if current != node.skill() {
            let original = catalog
                .skills
                .get(node.skill())
                .map_or(node.skill(), |skill| skill.title.as_str());
            let key = node.skill().to_owned();
            detail = detail.child(
                Button::new("compare-original")
                    .small()
                    .outline()
                    .label(format!("Compare original · {original}"))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.skill_candidate = Some(key.clone());
                        cx.notify();
                    })),
            );
        }
        detail = detail.child(super::skill_tree::skill_details(
            self,
            node.key(),
            preview,
            true,
            true,
        ));
        let inspector = selection_panel("selected-skill", "Choose a node", None, detail)
            .build()
            .w(px(inspector_width))
            .min_w_0();
        let results = col()
            .min_w_0()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(self.search_box())
            .child(self.skill_filter_bar(catalog, cx))
            .child(self.pagination(Catalog::Skills, page, cx))
            .child(self.catalog_results(Catalog::Skills, grid));
        view.child(
            row_ui()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(inspector)
                .child(results),
        )
        .into_any_element()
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

    /// Compact candidate summary. Selecting it opens the complete effects in the inspector.
    fn skill_card(
        &self,
        catalog: &SkillCatalog,
        key: &str,
        skill: &crate::game::skills::Skill,
        target: &SkillTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let key_owned = key.to_owned();
        let summary = catalog
            .effects_at(key, 1)
            .first()
            .map(|e| e.label.as_str())
            .unwrap_or(&skill.description);
        let inspected = self.skill_candidate.as_deref() == Some(key);
        Button::new(SharedString::from(format!("skill-choice-{key}")))
            .outline()
            .w_full()
            .h(ui_length(72.))
            .justify_start()
            .px_2()
            .overflow_hidden()
            .selected(inspected || (self.skill_candidate.is_none() && chosen))
            .child(
                row_ui()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(div().size(ui_length(30.)).flex_shrink_0().child(picture(
                        icon,
                        "◇",
                        ObjectFit::Contain,
                    )))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .child(
                                body(skill.title.clone())
                                    .w_full()
                                    .truncate()
                                    .text_color(rgb(PAPER)),
                            )
                            .child(
                                caption(if chosen {
                                    format!("Current · {tags}")
                                } else {
                                    tags
                                })
                                .w_full()
                                .truncate(),
                            )
                            .child(caption(summary.to_owned()).w_full().truncate()),
                    ),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.skill_candidate = Some(key_owned.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    fn skill_placeholder(&self, key: &str) -> AnyElement {
        panel()
            .id(SharedString::from(format!("skill-choice-{key}")))
            .min_w_0()
            .p_0()
            .h(ui_length(72.))
            .into_any_element()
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
            .min_w(ui_length(170.))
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
