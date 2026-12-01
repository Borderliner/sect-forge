use super::CourtView;
use super::catalog::filter_menu;
use super::ui_length;
use super::{
    Attribute, Button, CINNABAR, CLASSES, Career, Catalog, CatalogView, CharacterTab, Context, Div,
    Editor, Entity, GOLD, Gender, Input, InputEvent, InputState, PAPER, SharedString,
    Stateful, Window, body, caption, col, control, dot, name_generator, notice, panel, px,
    rgb, row_ui,
};
use crate::game::career_search::{self, CareerMatch, Direction, Scope, Sort};
use crate::{
    config::{DEFAULT_OFFICER_AGE, MAX_ATTRIBUTE, MAX_OFFICERS, MIN_ATTRIBUTE, Officer},
    portraits::words,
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
        let (current, tone) = match selected {
            None => ("Class default", PAPER),
            Some(key) => careers
                .iter()
                .find(|career| career.key == key)
                .map_or(("Unavailable in this campaign", CINNABAR), |career| {
                    (career.title.as_str(), GOLD)
                }),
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
                        gpui::div()
                            .id("current-career")
                            .child(body(current.to_owned()).text_color(rgb(tone)))
                            .when_some(
                                selected.filter(|key| careers.iter().any(|c| c.key == *key)),
                                |text, key| {
                                    text.tooltip(
                                        super::hover_card::HoverCard::new(
                                            cx.weak_entity(),
                                            super::hover_card::Subject::Career(key.to_owned()),
                                        )
                                        .builder(),
                                    )
                                },
                            ),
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
                        .children(entries[page.range()].iter().enumerate().map(
                            |(index, career)| {
                                if self.career_cards.shows(index) {
                                    self.career_entry(career, grid, cx)
                                } else {
                                    self.career_placeholder(career.career, grid)
                                }
                            },
                        ))
                        .on_children_prepainted(self.career_cards.track(
                            entries[page.range()]
                                .iter()
                                .map(|entry| entry.career.key.clone())
                                .collect(),
                            |editor| &mut editor.career_cards,
                            cx,
                        ))
                        .when(entries.is_empty(), |sheet| {
                            sheet.child(body("No careers match this search and these filters."))
                        }),
                ),
            )
            .into_any_element()
    }

    /// An empty card with the measured (or estimated) height of a career card out of view.
    fn career_placeholder(&self, career: &Career, grid: bool) -> Stateful<Div> {
        let height = self.career_cards.height(&career.key).unwrap_or_else(|| {
            // Rough estimate from text length until the card has been measured.
            let factor = self.text_size.factor();
            let width = self.career_cards.width().unwrap_or(300. * factor);
            let lines = |text: &str| super::lazy_cards::lines(text, width, factor);
            let description = if career.description.is_empty() {
                0.
            } else {
                lines(&career.description) * 20.
            };
            let effects = career
                .effects
                .iter()
                .map(|effect| lines(&effect.label) * 17.)
                .sum::<f32>()
                .max(17.);
            (if grid { 64. } else { 52. }) * factor + (description + effects) * factor
        });
        panel()
            .id(SharedString::from(career.key.clone()))
            .min_w_0()
            .p_0()
            .h(px(height))
    }

    /// A career card showing its description and every effect, like the trait cards.
    /// Effects that match the current search or effect filter are highlighted.
    fn career_entry(
        &self,
        entry: &CareerMatch,
        grid: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let career = entry.career;
        let key = &career.key;
        let chosen = self.character().starting_career.as_ref() == Some(key);
        let historical_name = key
            .split_once("_career_historical_")
            .map(|(_, name)| words(name));
        let narrowed = entry.effects.len() < career.effects.len();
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
                    .items_start()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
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
                    .child(
                        Button::new("select-career")
                            .outline()
                            .small()
                            .compact()
                            .selected(chosen)
                            .label(if chosen { "Selected" } else { "Select" })
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                editor.character_mut().starting_career = Some(select_key.clone());
                                editor.edited(cx);
                            })),
                    ),
            )
            .when(!career.description.is_empty(), |details| {
                details.child(body(career.description.clone()))
            })
            .child(
                col()
                    .gap_1()
                    .when(!grid, |effects| effects.pl_1())
                    .children(career.effects.iter().map(|effect| {
                        let matched = narrowed
                            && entry.effects.iter().any(|m| std::ptr::eq(*m, effect));
                        row_ui()
                            .gap_2()
                            .items_start()
                            .child(caption("•").text_color(rgb(GOLD)).flex_shrink_0())
                            .child(
                                body(effect.label.clone())
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(ui_length(12.))
                                    .text_color(rgb(if matched { GOLD } else { PAPER })),
                            )
                    }))
                    .when(career.effects.is_empty(), |details| {
                        details.child(caption("No listed gameplay modifiers"))
                    }),
            )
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
        if self.court_view == CourtView::Historical {
            let mut picker = self.catalog_column().gap_2().child(
                row_ui().gap_3().items_center().flex_wrap()
                    .child(control("back-to-roster", false).child("← Starting officers")
                        .on_click(cx.listener(|s, _, window, cx| {
                            s.return_to_officers(window, cx);
                        })))
                    .child(self.heading("Recruit historical officers", 28.).flex_1())
                    .child(caption(format!("{} / {MAX_OFFICERS} places filled", self.config.officer_count()))))
                .child(body("Serving officers transfer to your court. Absent and deceased characters are summoned as adults. Living children keep their age."));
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
                    let status = roster.recruit_status(key);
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
                                    let selected = self.config.historical_officers.contains(&key);
                                    row_ui()
                                        .gap_2()
                                        .items_center()
                                        .px_2()
                                        .py_1()
                                        .child(
                                            col()
                                                .flex_1()
                                                .min_w_0()
                                                .child(caption((*name).clone()))
                                                .child(body(format!("{class} · {status}"))),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "recruit-{key}"
                                            )))
                                            .label(if selected { "Remove" } else { "Recruit" })
                                            .tooltip(key.clone())
                                            .disabled(
                                                !selected
                                                    && self.config.officer_count() >= MAX_OFFICERS,
                                            )
                                            .on_click(cx.listener(move |s, _, _, cx| {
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
                        Button::new("add-officer")
                            .label("Create officer")
                            .disabled(self.config.officer_count() >= MAX_OFFICERS)
                            .on_click(cx.listener(|s, _, window, cx| {
                                if s.config.officer_count() >= MAX_OFFICERS {
                                    return;
                                }
                                let i = s.config.officers.len();
                                s.config.officers.push(Officer {
                                    surname: name_generator::family_name("").into(),
                                    forename: name_generator::given_name(Gender::Male, "").into(),
                                    title: String::new(),
                                    female: false,
                                    age: Some(DEFAULT_OFFICER_AGE),
                                    attributes: Default::default(),
                                    legendary: false,
                                    character: Default::default(),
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
                    (Some(r), Some(_)) => r.recruit_status(key),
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
                // Clicking anywhere on the card edits the officer; its buttons stop the click.
                panel()
                    .id(SharedString::from(format!("officer-card-{index}")))
                    .cursor_pointer()
                    .hover(|card| card.border_color(rgb(0x806742)))
                    .on_click(cx.listener(move |s, _, window, cx| {
                        s.edit_officer(index, window, cx)
                    }))
                    .child(
                    row_ui()
                        .gap_4()
                        .items_start()
                        .flex_wrap()
                        .child(
                            col()
                                .gap_2()
                                .w(ui_length(170.))
                                .child(self.officer_portrait(index, o, cx))
                                .child(
                                    body(format!("{} {}", o.surname, o.forename))
                                        .text_color(rgb(PAPER))
                                        .font_weight(gpui::FontWeight::SEMIBOLD),
                                )
                                .child(
                                    row_ui()
                                        .gap_2()
                                        .items_center()
                                        .child(dot(class.3, 9.))
                                        .child(caption(class.1)),
                                )
                                .child(caption(format!(
                                    "{} traits · {} equipped",
                                    o.starting_traits.len(),
                                    o.starting_ancillaries.len()
                                ))),
                        )
                        .child(self.officer_stats(o))
                        .child(
                            col()
                                .gap_2()
                                .items_start()
                                .child(
                            control(format!("edit-officer-{index}"), false)
                                .child("Edit character")
                                .on_click(cx.listener(move |s, _, window, cx| {
                                    cx.stop_propagation();
                                    s.edit_officer(index, window, cx)
                                })),
                        )
                        .child(
                            control(format!("save-officer-{index}"), false)
                                .child("Save to library")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.save_to_officer_library(Some(index), cx);
                                })),
                        )
                        .child(
                            control(format!("promote-officer-{index}"), false)
                                .child("Make founder")
                                .on_click(cx.listener(move |s, _, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(officer) = s.config.officers.get(index).cloned() {
                                        s.promote_officer(officer, Some(index), window, cx);
                                    }
                                })),
                        )
                        .child(
                            control(format!("remove-officer-{index}"), false)
                                .child("Remove")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.config.officers.remove(index);
                                    crate::relationships::remove_officer(
                                        &mut s.config.relationships,
                                        index,
                                    );
                                    s.relationship_editor.clear_selection();
                                    s.edited(cx);
                                })),
                        ),
                        ),
                )
            }))
            .into_any_element()
    }

    /// An officer's portrait. Clicking it opens their Portrait tab.
    fn officer_portrait(
        &self,
        index: usize,
        officer: &Officer,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let armour = officer
            .starting_ancillaries
            .get("armour")
            .map(String::as_str);
        let art = self
            .assigned_portrait(&officer.character)
            .and_then(|(portrait, gallery)| gallery.image(portrait, armour));
        let factor = self.text_size.factor();
        control(format!("officer-portrait-{index}"), false)
            .w(px(120. * factor))
            .h(px(150. * factor))
            .p_0()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(super::INK))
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
                        "Loading portrait"
                    })),
            })
            .on_click(cx.listener(move |s, _, window, cx| {
                cx.stop_propagation();
                s.edit_officer(index, window, cx);
                if let Some(editor) = s.officer_editor.as_mut() {
                    editor.tab = CharacterTab::Portrait;
                }
                cx.notify();
            }))
    }

    /// The officer's starting attributes and their total.
    fn officer_stats(&self, officer: &Officer) -> Div {
        let stats = col().flex_1().min_w(ui_length(220.)).gap_1();
        let preview = match self.officer_attributes(officer) {
            Ok(preview) => preview,
            Err(why) => return stats.child(caption("Starting attributes")).child(caption(why)),
        };
        let total: f64 = preview.total.iter().sum();
        stats
            .child(caption("Starting attributes"))
            .children(Attribute::ALL.into_iter().enumerate().map(|(i, attribute)| {
                row_ui()
                    .justify_between()
                    .gap_3()
                    .child(
                        caption(words(attribute.db_key("romance")))
                            .text_color(rgb(super::attribute_preview::ATTRIBUTE_COLOURS[i])),
                    )
                    .child(
                        body(format!("{}", preview.total[i]))
                            .text_color(rgb(PAPER))
                            .font_weight(gpui::FontWeight::BOLD),
                    )
            }))
            .child(
                row_ui()
                    .justify_between()
                    .gap_3()
                    .pt_1()
                    .border_t_1()
                    .border_color(rgb(super::LINE))
                    .child(caption("Total"))
                    .child(
                        body(format!("{total}"))
                            .text_color(rgb(GOLD))
                            .font_weight(gpui::FontWeight::BOLD),
                    ),
            )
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
