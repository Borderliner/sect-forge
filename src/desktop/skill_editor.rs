use std::collections::BTreeMap;

use gpui_component::{
    IndexPath,
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};

use super::*;
use crate::{
    config::SkillTree,
    game::skills::{Node, SkillCatalog},
    startpos::Mode,
};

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
        self.officer_editor
            .as_ref()
            .and_then(|editor| self.config.officers[editor.index].starting_rank)
            .unwrap_or(1)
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
        let editor_id = self.officer_editor.as_ref().map_or_else(
            || "founder".to_owned(),
            |officer| format!("officer-{}", officer.index),
        );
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
        let mut details = panel().p_3().gap_2();
        if let Some(node) = selected {
            let current = node.chosen(saved);
            let name = |key| {
                catalog
                    .skills
                    .get(key)
                    .map(|skill| skill.title.as_str())
                    .unwrap_or(key)
            };
            let mut candidates: Vec<_> = catalog
                .choices(preset, node, saved, mode, starting_rank)
                .map(|(key, skill)| Choice {
                    key: key.to_owned(),
                    label: skill.title.clone(),
                    search: format!("{key} {}", skill.description),
                })
                .collect();
            let has_replacement = candidates.iter().any(|choice| choice.key != current);
            let mut titles = BTreeMap::new();
            for choice in &candidates {
                *titles.entry(choice.label.clone()).or_insert(0) += 1;
            }
            for choice in &mut candidates {
                if titles[&choice.label] > 1 {
                    choice.label = format!("{} · {}", choice.label, skill_variant(&choice.key));
                }
                let rank = catalog.skills[&choice.key].rank;
                if rank > 0 {
                    choice.label.push_str(&format!(" · Rank {}", rank + 1));
                }
            }
            candidates.sort_by_cached_key(|choice| choice.label.to_lowercase());
            let preset_key = preset.key().to_owned();
            let node_key = node.key().to_owned();
            let original = node.skill().to_owned();
            let replacement = choose(
                window,
                cx,
                format!(
                    "{picker_id}-{}-{node_key}-{current}-{starting_rank}-{:?}",
                    preset.key(),
                    saved
                ),
                candidates,
                current,
                "Search replacement skills",
                move |this, skill, cx| {
                    let tree = this
                        .character_mut()
                        .skill_trees
                        .entry(mode)
                        .or_insert_with(|| SkillTree {
                            starting_points: BTreeMap::new(),
                            preset: preset_key.clone(),
                            replacements: BTreeMap::new(),
                        });
                    if skill == original {
                        tree.replacements.remove(&node_key);
                    } else {
                        tree.replacements.insert(node_key.clone(), skill.into());
                    }
                    this.edited(cx);
                },
            );
            let description = catalog
                .skills
                .get(current)
                .map(|skill| skill.description.as_str())
                .unwrap_or("");
            let rules = preset.prerequisites(mode);
            details = details.child(
                row_ui()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        col()
                            .gap_1()
                            .flex_1()
                            .min_w(ui_length(200.))
                            .child(self.heading(name(current).to_owned(), 19.))
                            .when(node.skill() != current, |details| {
                                details.child(caption(format!(
                                    "Original skill · {}",
                                    name(node.skill())
                                )))
                            })
                            .when(!description.is_empty(), |details| {
                                details.child(caption(description.to_owned()))
                            }),
                    )
                    .child(
                        col()
                            .gap_1()
                            .w(ui_length(300.))
                            .max_w_full()
                            .child(caption("Replace this skill"))
                            .child(replacement)
                            .when(!has_replacement, |picker| {
                                picker.child(caption("No compatible replacements for this slot."))
                            }),
                    ),
            );
            let parent_names = |keys: &std::collections::BTreeSet<&str>| {
                preset
                    .nodes(mode)
                    .filter(|n| keys.contains(n.key()))
                    .map(|n| name(n.chosen(saved)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if node.starting_points(saved) > 0 {
                details =
                    details.child(caption(format!("Learned at starting rank {starting_rank}")));
            } else if let Some(rule) = rules.get(node.key()) {
                if !rule.required.is_empty() {
                    details = details.child(caption(format!(
                        "Learn all of {}",
                        parent_names(&rule.required)
                    )));
                }
                if rule.minimum > 0 {
                    details = details.child(caption(format!(
                        "Learn {} of these linked skills · {}",
                        rule.minimum,
                        parent_names(&rule.alternatives)
                    )));
                }
            }
            if let Some(skill) = catalog.skills.get(current).filter(|skill| skill.rank > 0) {
                details = details.child(caption(format!("Requires rank {}", skill.rank + 1)));
            }
        } else {
            details = details.child(caption("Select a skill to preview it or choose a replacement. Starting skills are learned when the campaign opens."));
        }
        let mut columns = nodes.iter().map(|n| n.position().1).collect::<Vec<_>>();
        columns.sort_by(f64::total_cmp);
        columns.dedup();
        let mut tiers = nodes.iter().map(|n| n.position().0).collect::<Vec<_>>();
        tiers.sort_by(f64::total_cmp);
        tiers.dedup();
        let mut grid = col().gap_2().pb_2();
        for tier in tiers {
            grid = grid.child(row_ui().items_start().gap_2().children(columns.iter().map(
                |&indent| {
                    let mut cell = col().gap_1().flex_1().min_w_0();
                    for node in nodes.iter().filter(|n| n.position() == (tier, indent)) {
                        cell = cell.child(self.skill_tile(catalog, node, saved, selected, cx));
                    }
                    cell
                },
            )));
        }
        view.child(details)
            .child(self.catalog_results(Catalog::Skills, grid))
            .into_any_element()
    }

    fn skill_tile(
        &self,
        catalog: &SkillCatalog,
        node: &Node,
        project: Option<&SkillTree>,
        selected: Option<&Node>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let key = node.key().to_owned();
        let current = node.chosen(project);
        let skill = catalog.skills.get(current);
        let title = skill.map(|s| s.title.as_str()).unwrap_or(current);
        let icon = skill
            .and_then(|s| s.icon.as_ref())
            .and_then(|(index, path)| self.catalog_art(*index, path));
        let status = match (node.starting_points(project), node.skill() != current) {
            (1.., false) => Some("Starting skill"),
            (1.., true) => Some("Starting · replaced"),
            (_, true) => Some("Replaced"),
            (_, false) => None,
        };
        control(key.clone(), selected.is_some_and(|n| n.key() == key))
            .min_h(ui_length(57.))
            .h_auto()
            .w_full()
            .min_w_0()
            .py_2()
            .px_2()
            .gap_2()
            .when_some(icon, |tile, url| {
                tile.child(
                    img(url)
                        .size(ui_length(24.))
                        .flex_shrink_0()
                        .object_fit(ObjectFit::Contain),
                )
            })
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(body(title.to_owned()).truncate())
                    .when_some(status, |tile, status| {
                        tile.child(caption(status).truncate())
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.skill_node = Some(key.clone());
                cx.notify();
            }))
    }
}
