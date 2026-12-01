use super::CourtView;
use super::catalog::filter_menu;
use super::ui_length;
use super::{
    Attribute, Button, CINNABAR, CLASSES, Career, Catalog, CatalogView, CharacterTab, Context, Div,
    Editor, Entity, GOLD, Gender, Input, InputEvent, InputState, LINE, PAPER, SharedString,
    Stateful, Window, body, caption, col, control, dot, name_generator, notice, panel, px,
    relative, rgb, row_ui, stats_tooltip,
};
use crate::game::career_search::{self, CareerMatch, Direction, Scope, Sort};
use crate::{
    config::{DEFAULT_OFFICER_AGE, MAX_ATTRIBUTE, MAX_OFFICERS, MIN_ATTRIBUTE, Officer},
    portraits::words,
    startpos::Mode,
};
use gpui::prelude::*;
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_component::{Disableable, Selectable, Sizable, button::ButtonVariants};

pub(super) struct OfficerEditor {
    pub(super) index: usize,
    pub(super) tab: CharacterTab,
    pub(super) names: [Entity<InputState>; 2],
    age: Entity<InputState>,
    attributes: [Entity<InputState>; 5],
    _subscriptions: Vec<gpui::Subscription>,
}
impl Editor {
    pub(super) fn attribute_inputs(
        window: &mut Window,
        cx: &mut Context<Self>,
        subscriptions: &mut Vec<gpui::Subscription>,
        officer: Option<(usize, &Officer)>,
    ) -> [Entity<InputState>; 5] {
        Attribute::ALL.map(|attribute| {
            let value = officer
                .and_then(|(_, o)| o.attributes.get(&attribute))
                .map_or_else(String::new, u16::to_string);
            let index = officer.map(|(i, _)| i);
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .placeholder("Auto")
                    .validate(|value, _| {
                        value.is_empty()
                            || value.bytes().all(|byte| byte.is_ascii_digit())
                                && value
                                    .parse::<u16>()
                                    .is_ok_and(|value| value <= MAX_ATTRIBUTE)
                    })
            });
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |editor, input, event: &InputEvent, window, cx| {
                    let attributes = match index {
                        Some(i) if editor.officer_editor.as_ref().is_some_and(|e| e.index == i) => {
                            &mut editor.config.officers[i].attributes
                        }
                        Some(_) => return,
                        None => &mut editor.config.founder_attributes,
                    };
                    let value = input.read(cx).value();
                    let parsed = value
                        .parse::<u16>()
                        .ok()
                        .filter(|value| *value >= MIN_ATTRIBUTE);
                    match event {
                        InputEvent::Change if value.is_empty() => {
                            attributes.remove(&attribute);
                            editor.edited(cx);
                        }
                        InputEvent::Change if parsed.is_some() => {
                            attributes.insert(attribute, parsed.unwrap());
                            editor.edited(cx);
                        }
                        InputEvent::Blur | InputEvent::PressEnter { .. }
                            if !value.is_empty() && parsed.is_none() =>
                        {
                            let previous = attributes
                                .get(&attribute)
                                .map_or_else(String::new, u16::to_string);
                            input.update(cx, |input, cx| input.set_value(previous, window, cx));
                        }
                        _ => {}
                    }
                },
            ));
            input
        })
    }

    pub(super) fn attribute_fields(
        &self,
        inputs: &[Entity<InputState>; 5],
        officer_gender: Option<bool>,
        legendary: bool,
    ) -> Div {
        let defaults = self
            .character_catalog()
            .and_then(|catalog| catalog.attributes.as_ref().map_err(String::as_str))
            .map_err(str::to_owned)
            .and_then(|stats| {
                stats
                    .class_defaults(
                        self.character().element(),
                        officer_gender,
                        legendary,
                        self.attribute_mode,
                    )
                    .map_err(|error| error.to_string())
            });
        let fields =
            inputs
                .iter()
                .zip(Attribute::ALL)
                .enumerate()
                .map(|(i, (input, attribute))| {
                    let tone = match attribute {
                        Attribute::Authority => CLASSES[2].3,
                        Attribute::Expertise => CLASSES[3].3,
                        Attribute::Resolve => CLASSES[0].3,
                        Attribute::Instinct => CLASSES[1].3,
                        Attribute::Cunning => CLASSES[4].3,
                    };
                    let reference = match &defaults {
                        Ok(values) => format!("Default {}", values[i]),
                        Err(_) => "Default —".into(),
                    };
                    col()
                        .gap_1()
                        .flex_1()
                        .min_w(ui_length(135.))
                        .child(
                            row_ui()
                                .gap_2()
                                .items_center()
                                .child(dot(tone, 8.))
                                .child(caption(words(attribute.db_key("romance")))),
                        )
                        .child(
                            row_ui()
                                .gap_2()
                                .items_center()
                                .child(col().flex_1().min_w_0().child(Input::new(input).w_full()))
                                .child(caption(reference).flex_shrink_0()),
                        )
                });
        col()
            .gap_2()
            .child(caption("Base attributes"))
            .child(body(format!(
                "Enter {MIN_ATTRIBUTE} to {MAX_ATTRIBUTE} to override a class default. Clear the field to remove the override."
            )))
            .when_some(defaults.as_ref().err(), |section, reason| section.child(caption(reason.clone())))
            .child(row_ui().gap_3().flex_wrap().children(fields))
    }

    pub(super) fn available_careers(&self) -> Option<&Result<Vec<Career>, String>> {
        let library = self.library.as_ref()?;
        if self.config.expanded_compat {
            self.expanded_map
                .as_ref()?
                .as_ref()
                .ok()
                .map(|expanded| &expanded.careers)
        } else if self.config.trom_compat {
            library.trom_careers.as_ref()
        } else {
            Some(&library.careers)
        }
    }

    pub(super) fn career_picker(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let selected = self.character().starting_career.as_deref();
        let careers = match self.available_careers() {
            Some(Ok(items)) => items,
            Some(Err(error)) => return notice(error.clone(), CINNABAR).into_any_element(),
            None => {
                return body("Waiting for the selected campaign’s character data.")
                    .into_any_element();
            }
        };
        let chosen = selected.and_then(|key| careers.iter().find(|career| career.key == key));
        let (current, tone) = match (chosen, selected) {
            (Some(career), _) => (career.title.as_str(), GOLD),
            (_, Some(_)) => ("Unavailable in this campaign", CINNABAR),
            (_, None) => ("Class default", PAPER),
        };
        let query = self.query(cx);
        let editor = cx.weak_entity();
        let effect_picker = window.use_keyed_state(
            ("career-effect", careers.as_ptr() as usize),
            cx,
            |window, cx| {
                cx.subscribe(
                    &cx.entity(),
                    move |_, _, _: &SelectEvent<SearchableVec<String>>, cx| {
                        let _ = editor.update(cx, |this, cx| {
                            this.set_results_page(0);
                            cx.notify();
                        });
                    },
                )
                .detach();
                SelectState::new(
                    SearchableVec::new(career_search::topics(careers)),
                    None,
                    window,
                    cx,
                )
                .searchable(true)
            },
        );
        let topic = effect_picker.read(cx).selected_value().map(String::as_str);
        let filters = self.career_filters;
        let filtered = topic.is_some() || filters != Default::default();
        let entries = filters.results(careers, &query, topic);
        let page = self.catalog_page(Catalog::Careers, entries.len());
        let grid = self.career_view == CatalogView::Grid;
        let columns = if window.viewport_size().width < px(900. * self.text_size.factor()) {
            1
        } else if window.viewport_size().width >= px(1200. * self.text_size.factor()) {
            3
        } else {
            2
        };
        self.catalog_column()
            .gap_2()
            .child(
                row_ui()
                    .items_center()
                    .gap_2()
                    .min_h(ui_length(26.))
                    .flex_wrap()
                    .child(caption("In-game background"))
                    .child(
                        body(current.to_owned())
                            .text_color(rgb(tone))
                            .id("selected-career-name")
                            .when_some(chosen, |name, career| {
                                let key = career.key.clone();
                                name.hover(|style| style.underline()).tooltip(stats_tooltip(
                                    cx,
                                    move |editor| {
                                        let career = editor
                                            .available_careers()?
                                            .as_ref()
                                            .ok()?
                                            .iter()
                                            .find(|career| career.key == key)?;
                                        Some((career.title.as_str(), career_effect_lines(career)))
                                    },
                                ))
                            }),
                    )
                    .when(selected.is_some(), |row| {
                        row.child(
                            Button::new("default-career")
                                .ghost()
                                .small()
                                .compact()
                                .label("Use class default")
                                .on_click(cx.listener(|editor, _, _, cx| {
                                    editor.character_mut().starting_career = None;
                                    editor.edited(cx);
                                })),
                        )
                    }),
            )
            .child(self.catalog_search(Catalog::Careers, cx))
            .child(
                row_ui()
                    .gap_3()
                    .flex_wrap()
                    .items_end()
                    .child(
                        col()
                            .w(ui_length(190.))
                            .gap_1()
                            .child(caption("Stat or effect"))
                            .child(
                                Select::new(&effect_picker)
                                    .small()
                                    .w_full()
                                    .menu_width(ui_length(340.))
                                    .placeholder("Any stat or effect")
                                    .search_placeholder("Find a stat or effect")
                                    .cleanable(true),
                            ),
                    )
                    .child(filter_menu(
                        "Scope",
                        vec![
                            (Scope::Any, "Any scope"),
                            (Scope::Personal, "Character"),
                            (Scope::Army, "Own army or retinue"),
                            (Scope::Commandery, "Administered commandery"),
                            (Scope::Faction, "Faction-wide"),
                            (Scope::Minister, "As minister"),
                        ],
                        filters.scope,
                        |this, v| this.career_filters.scope = v,
                        cx,
                    ))
                    .child(filter_menu(
                        "Modifier",
                        vec![
                            (Direction::Any, "Any modifier"),
                            (Direction::Decrease, "Decrease"),
                            (Direction::Increase, "Increase"),
                        ],
                        filters.direction,
                        |this, v| this.career_filters.direction = v,
                        cx,
                    ))
                    .child(filter_menu(
                        "Sort by",
                        vec![
                            (Sort::Name, "Career name"),
                            (Sort::Lowest, "Lowest matching value"),
                            (Sort::Highest, "Highest matching value"),
                        ],
                        filters.sort,
                        |this, v| this.career_filters.sort = v,
                        cx,
                    ))
                    .when(filtered, |row| {
                        row.child(
                            Button::new("clear-career-filters")
                                .ghost()
                                .small()
                                .label("Reset filters")
                                .on_click(cx.listener(move |editor, _, window, cx| {
                                    effect_picker.update(cx, |picker, cx| {
                                        picker.set_selected_index(None, window, cx)
                                    });
                                    editor.career_filters = Default::default();
                                    editor.set_results_page(0);
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(self.pagination(Catalog::Careers, page, cx))
            .child(
                self.catalog_results(
                    Catalog::Careers,
                    col()
                        .gap_2()
                        .when(grid, |results| {
                            results.grid().grid_cols(columns).items_start()
                        })
                        .children(
                            entries[page.range()]
                                .iter()
                                .map(|career| self.career_entry(career, grid, cx)),
                        )
                        .when(entries.is_empty(), |sheet| {
                            sheet.child(body("No careers match this search and these filters."))
                        }),
                ),
            )
            .into_any_element()
    }

    fn career_entry(
        &self,
        entry: &CareerMatch,
        grid: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let career = entry.career;
        let key = &career.key;
        let chosen = self.character().starting_career.as_ref() == Some(key);
        let expanded = self.inspecting.as_ref() == Some(key);
        let historical_name = key
            .split_once("_career_historical_")
            .map(|(_, name)| words(name));
        let effects: Vec<_> = entry
            .effects
            .iter()
            .take(2)
            .map(|e| e.label.clone())
            .collect();
        let remaining = career.effects.len() - effects.len();
        let modifiers = if effects.is_empty() {
            vec!["No listed gameplay modifiers".into()]
        } else if grid {
            effects
        } else {
            vec![effects.join("  •  ")]
        };
        let preview = col()
            .flex_1()
            .min_w_0()
            .when(grid, |preview| preview.min_h(ui_length(32.)))
            .children(modifiers.into_iter().map(|effect| {
                body(effect)
                    .text_size(ui_length(12.))
                    .line_height(ui_length(16.))
                    .truncate()
            }));
        let details_key = key.clone();
        let select_key = key.clone();
        panel()
            .id(SharedString::from(key.clone()))
            .min_w_0()
            .px_3()
            .py_2()
            .gap_2()
            .when(chosen, |entry| entry.border_color(rgb(GOLD)))
            .child(
                row_ui()
                    .min_w_0()
                    .gap_2()
                    .when(grid, |entry| entry.flex_col().gap_1())
                    .when(!grid, |entry| entry.items_center())
                    .child(
                        col()
                            .min_w_0()
                            .when(grid, |name| name.min_h(ui_length(34.)))
                            .when(!grid, |name| name.w(relative(0.28)).flex_shrink_0())
                            .child(
                                body(career.title.clone())
                                    .text_color(rgb(PAPER))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .line_height(ui_length(17.)),
                            )
                            .when_some(historical_name, |name, donor| {
                                name.child(caption(donor).line_height(ui_length(17.)))
                            }),
                    )
                    .when(!expanded, |entry| {
                        entry.child(
                            row_ui()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .flex_1()
                                .child(preview)
                                .when(remaining > 0 && !grid, |row| {
                                    row.child(caption(format!("+{remaining} more")).flex_shrink_0())
                                }),
                        )
                    })
                    .when(expanded && !grid, |entry| entry.child(gpui::div().flex_1()))
                    .child(
                        row_ui()
                            .gap_1()
                            .justify_end()
                            .items_center()
                            .flex_shrink_0()
                            .when(grid && !expanded && remaining > 0, |actions| {
                                actions.child(caption(format!("+{remaining} more")).flex_1())
                            })
                            .child(
                                Button::new("career-details")
                                    .ghost()
                                    .small()
                                    .compact()
                                    .label(if expanded { "Hide details" } else { "Details" })
                                    .on_click(cx.listener(move |editor, _, _, cx| {
                                        editor.inspecting = if expanded {
                                            None
                                        } else {
                                            Some(details_key.clone())
                                        };
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("select-career")
                                    .outline()
                                    .small()
                                    .compact()
                                    .selected(chosen)
                                    .label(if chosen { "Selected" } else { "Select" })
                                    .on_click(cx.listener(move |editor, _, _, cx| {
                                        editor.character_mut().starting_career =
                                            Some(select_key.clone());
                                        editor.edited(cx);
                                    })),
                            ),
                    ),
            )
            .when(expanded, |entry| {
                entry.child(
                    col()
                        .gap_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .when(!career.description.is_empty(), |details| {
                            details.child(body(career.description.clone()).pb_1())
                        })
                        .child(career_effect_lines(career)),
                )
            })
    }

    pub(super) fn edit_officer(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let o = &self.config.officers[index];
        let mut subscriptions = Vec::new();
        let names = [&o.surname, &o.forename].map(|name| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(name.clone())
                    .validate(|s, _| s.chars().count() <= 64)
            })
        });
        for (n, input) in names.iter().enumerate() {
            subscriptions.push(cx.subscribe(
                input,
                move |editor, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change)
                        && editor
                            .officer_editor
                            .as_ref()
                            .is_some_and(|e| e.index == index)
                    {
                        let officer = &mut editor.config.officers[index];
                        let name = if n == 0 {
                            &mut officer.surname
                        } else {
                            &mut officer.forename
                        };
                        *name = input.read(cx).value().to_string();
                        editor.edited(cx);
                    }
                },
            ));
        }
        let age = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Random")
                .default_value(o.age.map_or_else(String::new, |a| a.to_string()))
                .validate(|s, _| s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
        });
        subscriptions.push(cx.subscribe_in(
            &age,
            window,
            move |editor, input, event: &InputEvent, window, cx| {
                if !editor
                    .officer_editor
                    .as_ref()
                    .is_some_and(|e| e.index == index)
                {
                    return;
                }
                let value = input.read(cx).value();
                let age = value.parse::<u8>().ok().filter(|a| (18..=80).contains(a));
                match event {
                    InputEvent::Change if value.is_empty() || age.is_some() => {
                        editor.config.officers[index].age = age;
                        editor.edited(cx);
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. }
                        if !value.is_empty() && age.is_none() =>
                    {
                        let previous = editor.config.officers[index]
                            .age
                            .map_or_else(String::new, |a| a.to_string());
                        input.update(cx, |input, cx| input.set_value(previous, window, cx));
                    }
                    _ => {}
                }
            },
        ));
        let attributes = Self::attribute_inputs(window, cx, &mut subscriptions, Some((index, o)));
        self.officer_editor = Some(OfficerEditor {
            index,
            tab: CharacterTab::Identity,
            names,
            age,
            attributes,
            _subscriptions: subscriptions,
        });
        self.restore_portrait_source(cx);
        self.clear_search(window, cx);
        self.motion += 1;
        cx.notify();
    }

    pub(super) fn officer_details(&self, editor: &OfficerEditor, cx: &mut Context<Self>) -> Div {
        let index = editor.index;
        let o = &self.config.officers[index];
        panel()
            .gap_4()
            .child(
                row_ui().gap_3().children(
                    editor
                        .names
                        .iter()
                        .zip(["Family name", "Given name"])
                        .enumerate()
                        .map(|(n, (input, label))| {
                            col().flex_1().gap_1().child(caption(label)).child(
                                row_ui()
                                    .gap_2()
                                    .child(gpui::div().flex_1().child(Input::new(input)))
                                    .child(
                                        control(format!("roll-officer-name-{n}"), false)
                                            .child("Roll")
                                            .on_click(cx.listener(move |s, _, window, cx| {
                                                let Some(editor) = &s.officer_editor else {
                                                    return;
                                                };
                                                let o = &s.config.officers[editor.index];
                                                let name = if n == 0 {
                                                    name_generator::family_name(&o.surname)
                                                } else {
                                                    name_generator::given_name(
                                                        if o.female {
                                                            Gender::Female
                                                        } else {
                                                            Gender::Male
                                                        },
                                                        &o.forename,
                                                    )
                                                };
                                                editor.names[n].update(cx, |input, cx| {
                                                    input.set_value(name, window, cx)
                                                });
                                            })),
                                    ),
                            )
                        }),
                ),
            )
            .child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .child(caption("Starting age · 18–80"))
                    .child(gpui::div().w(px(90.)).child(Input::new(&editor.age)))
                    .children([(false, "Male"), (true, "Female")].map(|(female, label)| {
                        control(label, o.female == female)
                            .child(label)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                let o = &mut s.config.officers[index];
                                if o.female != female {
                                    o.female = female;
                                    o.art_set.clear();
                                    o.portrait_pack = None;
                                    o.portrait_model = None;
                                    s.restore_portrait_source(cx);
                                    s.edited(cx);
                                }
                            }))
                    })),
            )
            .when_some(o.starting_rank, |panel, rank| {
                panel.child(row_ui().items_center().gap_2()
                    .child(caption(format!("Starting rank · {rank}")))
                    .children([("officer-rank-down", -1, "−"), ("officer-rank-up", 1, "+")].map(|(id, step, label)| {
                        Button::new(id)
                            .label(label)
                            .disabled(!(1..=10).contains(&(i16::from(rank) + step)))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                let rank = &mut s.config.officers[index].starting_rank;
                                *rank = Some((i16::from(rank.unwrap_or(1)) + step).clamp(1, 10) as u8);
                                s.edited(cx);
                            }))
                    })))
            })
            .child(self.class_picker(cx))
            .child(self.toggle(
                "legendary-officer",
                "Legendary officer",
                "Marks this officer as unique and boosts their default primary attribute. The game grants the Legendary badge at a current attribute of 100 or more.",
                o.legendary,
                move |s, _| {
                    let o = &mut s.config.officers[index];
                    o.legendary = !o.legendary;
                },
                cx,
            ))
            .child(self.attribute_fields(&editor.attributes, Some(o.female), o.legendary))
    }

    pub(super) fn officers(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.court_view == CourtView::Library {
            return self.officer_library(cx);
        }
        let base = (self.config.trom_compat, self.config.expanded_compat);
        let catalog = self
            .relationship_editor
            .rosters
            .get(&base)
            .and_then(Option::as_ref);
        let copying = self.court_view == CourtView::HistoricalTemplate;
        if copying || self.court_view == CourtView::Historical {
            let mut picker = self.catalog_column().gap_2().child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .flex_wrap()
                    .child(
                        control("back-to-roster", false)
                            .child("← Starting officers")
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.return_to_officers(window, cx);
                            })),
                    )
                    .child(
                        self.heading(
                            if copying {
                                "Copy a historical officer"
                            } else {
                                "Recruit historical officers"
                            },
                            28.,
                        )
                        .flex_1(),
                    )
                    .child(caption(format!(
                        "{} / {MAX_OFFICERS} places filled",
                        self.config.officer_count()
                    ))),
            );
            let builds = if copying {
                picker = picker
                    .child(body("Create a new editable officer from a historical build. The original character keeps their place in the campaign."))
                    .child(row_ui().items_center().gap_2().child(caption("Copy loadout from"))
                        .children(Mode::ALL.into_iter().rev().map(|mode| {
                            control(format!("historical-copy-{}", mode.key()), self.attribute_mode == mode)
                                .child(mode.label())
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.attribute_mode = mode;
                                    s.set_results_page(0);
                                    cx.notify();
                                }))
                        })));
                match self
                    .character_catalog()
                    .and_then(|c| c.historical.as_ref().map_err(String::as_str))
                {
                    Ok(builds) => Some(builds),
                    Err(error) => {
                        return picker
                            .child(notice(error.to_owned(), CINNABAR))
                            .into_any_element();
                    }
                }
            } else {
                picker = picker
                    .child(body("Serving officers transfer to your court. Absent and deceased characters are summoned as adults."))
                    .child(self.toggle(
                    "adult-historical-recruits",
                    "Start underage recruits as adults",
                    "Selected historical children start at age 18 and can serve on turn one.",
                    self.config.adult_historical_recruits,
                    |s, _| s.config.adult_historical_recruits = !s.config.adult_historical_recruits,
                    cx,
                    ));
                None
            };
            if self.library.is_none() {
                return picker.child(self.game_notice(cx)).into_any_element();
            }
            let roster = match catalog {
                Some(Ok(r)) => r,
                Some(Err(error)) => {
                    return picker
                        .child(notice(error.clone(), CINNABAR))
                        .into_any_element();
                }
                None => {
                    return picker
                        .child(body(
                            "Reading historical characters from the selected campaign…",
                        ))
                        .into_any_element();
                }
            };
            let query = self.query(cx);
            let mut entries = roster
                .recruits
                .iter()
                .filter_map(|(key, candidate)| {
                    let class = CLASSES
                        .iter()
                        .find(|c| c.0 == candidate.subtype)
                        .map(|c| c.1)
                        .unwrap_or(candidate.subtype.trim_start_matches("3k_general_"));
                    let status = match builds {
                        Some(builds) => builds.source(key, self.attribute_mode)?.to_owned(),
                        None => roster.recruit_status(key, self.config.adult_historical_recruits),
                    };
                    super::matches_text(&query, &[&candidate.name, key, &status, class])
                        .then_some((key, &candidate.name, class, status))
                })
                .collect::<Vec<_>>();
            entries.sort_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(b.0)));
            let page = self.catalog_page(Catalog::Characters, entries.len());
            picker = picker
                .child(self.search_box())
                .child(self.pagination(Catalog::Characters, page, cx))
                .child(
                    self.catalog_results(
                        Catalog::Characters,
                        col()
                            .gap_1()
                            .when(entries.is_empty(), |c| {
                                c.child(body("No matching historical characters."))
                            })
                            .children(entries[page.range()].iter().map(
                                |(key, name, class, status)| {
                                    let key = (*key).clone();
                                    let name = (*name).clone();
                                    let selected =
                                        !copying && self.config.historical_officers.contains(&key);
                                    row_ui()
                                        .gap_2()
                                        .items_center()
                                        .px_2()
                                        .py_1()
                                        .child(
                                            col()
                                                .flex_1()
                                                .min_w_0()
                                                .child(caption(name.clone()))
                                                .child(body(format!("{class} · {status}"))),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "recruit-{key}"
                                            )))
                                            .label(if copying {
                                                "Use as template"
                                            } else if selected {
                                                "Remove"
                                            } else {
                                                "Recruit"
                                            })
                                            .tooltip(key.clone())
                                            .disabled(
                                                !selected
                                                    && self.config.officer_count() >= MAX_OFFICERS,
                                            )
                                            .on_click(cx.listener(move |s, _, window, cx| {
                                                if copying {
                                                    s.copy_historical_officer(
                                                        &key, &name, window, cx,
                                                    );
                                                    return;
                                                }
                                                if selected {
                                                    s.remove_historical_officer(&key);
                                                } else if s.config.officer_count() < MAX_OFFICERS {
                                                    s.config
                                                        .historical_officers
                                                        .insert(key.clone());
                                                }
                                                s.edited(cx);
                                            })),
                                        )
                                },
                            )),
                    ),
                );
            return picker.into_any_element();
        }
        col()
            .gap_3()
            .child(self.header(
                "Starting officers",
                "These officers join your court on turn one.",
            ))
            .child(
                row_ui()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        caption(format!(
                            "{} / {MAX_OFFICERS} places filled",
                            self.config.officer_count()
                        ))
                        .flex_1()
                        .min_w(ui_length(150.)),
                    )
                    .child(
                        Button::new("open-officer-library")
                            .label("Officer library")
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.open_officer_library(window, cx);
                            })),
                    )
                    .child(
                        Button::new("add-historical-officer")
                            .label("Recruit historical")
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.court_view = CourtView::Historical;
                                s.officer_notice = None;
                                s.clear_search(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("copy-historical-officer")
                            .label("Copy historical")
                            .disabled(self.config.officer_count() >= MAX_OFFICERS)
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.court_view = CourtView::HistoricalTemplate;
                                s.officer_notice = None;
                                s.clear_search(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("add-officer")
                            .label("Create officer")
                            .disabled(self.config.officer_count() >= MAX_OFFICERS)
                            .on_click(cx.listener(|s, _, window, cx| {
                                if s.config.officer_count() >= MAX_OFFICERS {
                                    return;
                                }
                                let i = s.config.officers.len();
                                s.config.officers.push(Officer {
                                    starting_rank: None,
                                    surname: name_generator::family_name("").into(),
                                    forename: name_generator::given_name(Gender::Male, "").into(),
                                    title: String::new(),
                                    female: false,
                                    age: Some(DEFAULT_OFFICER_AGE),
                                    attributes: Default::default(),
                                    legendary: false,
                                    character: crate::config::CharacterBuild {
                                        library_id: Some(uuid::Uuid::new_v4()),
                                        ..Default::default()
                                    },
                                });
                                s.edit_officer(i, window, cx);
                                s.edited(cx);
                            })),
                    ),
            )
            .children(self.config.historical_officers.iter().map(|key| {
                let roster = catalog.and_then(|r| r.as_ref().ok());
                let person = roster.and_then(|r| r.recruits.get(key));
                let name = person
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| crate::relationships::display_key(key));
                let status = match (roster, person) {
                    (Some(r), Some(_)) => {
                        r.recruit_status(key, self.config.adult_historical_recruits)
                    }
                    (Some(_), None) => "Unavailable in the selected campaign".into(),
                    _ => "Historical officer".into(),
                };
                let key = key.clone();
                panel().child(
                    row_ui()
                        .gap_3()
                        .items_center()
                        .child(col().flex_1().child(caption(name)).child(body(status)))
                        .child(
                            control(format!("remove-historical-{key}"), false)
                                .child("Remove")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.remove_historical_officer(&key);
                                    s.edited(cx);
                                })),
                        ),
                )
            }))
            .children(self.config.officers.iter().enumerate().map(|(index, o)| {
                let class = CLASSES
                    .iter()
                    .find(|c| c.0 == o.subtype)
                    .unwrap_or(&CLASSES[0]);
                panel().child(
                    row_ui()
                        .gap_3()
                        .items_center()
                        .flex_wrap()
                        .child(dot(class.3, 9.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(ui_length(150.))
                                .child(caption(format!("{} {}", o.surname, o.forename)))
                                .child(body(format!(
                                    "{} · {} traits · {} equipped",
                                    class.1,
                                    o.starting_traits.len(),
                                    o.starting_ancillaries.len()
                                ))),
                        )
                        .child(
                            control(format!("edit-officer-{index}"), false)
                                .child("Edit character")
                                .on_click(cx.listener(move |s, _, window, cx| {
                                    s.edit_officer(index, window, cx)
                                })),
                        )
                        .child(
                            control(format!("save-officer-{index}"), false)
                                .child("Save to library")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.save_to_officer_library(Some(index), cx);
                                })),
                        )
                        .child(
                            control(format!("promote-officer-{index}"), false)
                                .child("Make founder")
                                .on_click(cx.listener(move |s, _, window, cx| {
                                    if let Some(officer) = s.config.officers.get(index).cloned() {
                                        s.promote_officer(officer, Some(index), window, cx);
                                    }
                                })),
                        )
                        .child(
                            control(format!("remove-officer-{index}"), false)
                                .child("Remove")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.config.officers.remove(index);
                                    crate::relationships::remove_officer(
                                        &mut s.config.relationships,
                                        index,
                                    );
                                    s.relationship_editor.clear_selection();
                                    s.edited(cx);
                                })),
                        ),
                )
            }))
            .into_any_element()
    }

    fn copy_historical_officer(
        &mut self,
        key: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.officer_count() >= MAX_OFFICERS {
            return;
        }
        let result = (|| {
            let error = |e: &String| anyhow::anyhow!("{e}");
            let catalog = self
                .character_catalog()
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let (mut officer, omitted) = catalog.historical.as_ref().map_err(error)?.officer(
                key,
                self.attribute_mode,
                catalog.attributes.as_ref().map_err(error)?,
                catalog.equipment.as_ref().map_err(error)?,
                catalog.traits.as_ref().map_err(error)?,
                self.config.character_family(),
            )?;
            let (family, given) = name.split_once(' ').unwrap_or((name, ""));
            officer.surname = name_generator::family_name(family).into();
            officer.forename = name_generator::given_name(
                if officer.female {
                    Gender::Female
                } else {
                    Gender::Male
                },
                given,
            )
            .into();
            officer.library_id = Some(uuid::Uuid::new_v4());
            officer.validate()?;
            let message = if omitted.is_empty() {
                format!("Created {} from {name}.", officer.name())
            } else {
                format!(
                    "Created {} from {name}. Unavailable for this custom officer: {}.",
                    officer.name(),
                    omitted.join(", "),
                )
            };
            let index = self.config.officers.len();
            self.config.officers.push(officer);
            self.court_view = CourtView::Roster;
            self.edit_officer(index, window, cx);
            self.edited(cx);
            Ok(message)
        })();
        self.report_officer_action(result, cx);
    }

    fn remove_historical_officer(&mut self, key: &str) {
        self.config.historical_officers.remove(key);
        let base = (self.config.trom_compat, self.config.expanded_compat);
        let only_available_as_summon = self
            .relationship_editor
            .rosters
            .get(&base)
            .and_then(Option::as_ref)
            .and_then(|r| r.as_ref().ok())
            .is_some_and(|r| !r.people.contains_key(key));
        if only_available_as_summon {
            let person = crate::relationships::Person::Historical(key.to_owned());
            self.config
                .relationships
                .retain(|r| r.first != person && r.second != person);
            self.relationship_editor.clear_selection();
        }
    }
}

fn career_effect_lines(career: &Career) -> Div {
    col()
        .gap_1()
        .children(career.effects.iter().map(|effect| {
            row_ui()
                .gap_2()
                .items_start()
                .child(caption("•").text_color(rgb(GOLD)).flex_shrink_0())
                .child(
                    body(effect.label.clone())
                        .flex_1()
                        .min_w_0()
                        .text_size(ui_length(12.))
                        .text_color(rgb(PAPER)),
                )
        }))
        .when(career.effects.is_empty(), |details| {
            details.child(caption("No listed gameplay modifiers"))
        })
}
