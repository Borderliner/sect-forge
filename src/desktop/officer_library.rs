use std::{fs, io::ErrorKind, path::Path};

use anyhow::{Context as _, Result, ensure};
use gpui::{AnyElement, Context, Div, SharedString, Window, prelude::*};
use gpui_component::{Disableable, button::Button};
use sha2::{Digest, Sha256};

use super::{
    CINNABAR, CLASSES, Catalog, CharacterTab, Editor, Gender, JADE, Page, body, caption, col,
    control, dot, folders, matches_text, panel, row_ui, ui_length,
};
use crate::config::{BASE_ART, DEFAULT_OFFICER_AGE, MAX_OFFICERS, Officer, app_dir};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CourtView {
    Roster,
    Historical,
    Library,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Attribute, Config};

    #[test]
    fn saves_full_builds_and_deduplicates_unchanged_copies() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let directory = temp.path().join("officers");
        let mut officer = Config::default().founder_as_officer(false);
        officer.title = "Jade Seal".into();
        officer.age = Some(68);
        officer.legendary = true;
        officer.attributes.insert(Attribute::Authority, 103);
        officer.portrait_pack = Some("Workshop art.pack".into());
        officer.starting_career = Some("career".into());
        officer.starting_traits = vec!["loyal".into()];
        officer
            .starting_ancillaries
            .insert("weapon".into(), "sword".into());
        assert!(SavedOfficers::read(&directory)?.entries.is_empty());
        assert!(SavedOfficers::save(&directory, officer.clone())?);
        assert!(!SavedOfficers::save(&directory, officer.clone())?);

        let mut variant = officer.clone();
        variant.age = Some(69);
        assert!(SavedOfficers::save(&directory, variant.clone())?);
        let reopened = SavedOfficers::read(&directory)?;
        assert_eq!(reopened.entries.len(), 2);
        assert!(reopened.entries.iter().any(|(_, saved)| saved == &officer));
        assert!(reopened.entries.iter().any(|(_, saved)| saved == &variant));
        assert_eq!(
            reopened.get(&hex::encode(Sha256::digest(serde_json::to_vec(&officer)?))),
            Some(&officer)
        );
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct SavedOfficers {
    entries: Vec<(String, Officer)>,
}

impl SavedOfficers {
    fn read(directory: &Path) -> Result<Self> {
        let paths = match fs::read_dir(directory) {
            Ok(paths) => paths,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        };
        let mut entries = Vec::new();
        for entry in paths {
            let path = entry?.path();
            let Some(id) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().and_then(|ext| ext.to_str()) != Some("json")
                || id.len() != 64
                || !id.bytes().all(|b| b.is_ascii_hexdigit())
            {
                continue;
            }
            let mut officer: Officer = serde_json::from_slice(&fs::read(&path)?)
                .with_context(|| format!("Read {}", path.display()))?;
            officer.character.resolve_pack_paths();
            officer
                .validate()
                .with_context(|| format!("Read {}", path.display()))?;
            entries.push((id.to_owned(), officer));
        }
        entries.sort_by(|(a_id, a), (b_id, b)| {
            a.surname
                .cmp(&b.surname)
                .then(a.forename.cmp(&b.forename))
                .then(a_id.cmp(b_id))
        });
        Ok(Self { entries })
    }

    fn save(directory: &Path, mut officer: Officer) -> Result<bool> {
        officer.validate()?;
        let id = hex::encode(Sha256::digest(serde_json::to_vec(&officer)?));
        let path = directory.join(format!("{id}.json"));
        if path.try_exists()? {
            return Ok(false);
        }
        fs::create_dir_all(directory)?;
        folders::write_json(&path, &officer)?;
        Ok(true)
    }

    fn get(&self, id: &str) -> Option<&Officer> {
        self.entries
            .iter()
            .find_map(|(key, o)| (key == id).then_some(o))
    }
}

impl Editor {
    fn founder_snapshot(&self) -> Result<Officer> {
        let female = match self.config.art_set.as_str() {
            "" | BASE_ART if self.config.portrait_pack.is_none() => false,
            _ => self.founder_gender().context(
                "Load the current founder’s portrait in the selected campaign before saving or changing the founder.",
            )? == Gender::Female,
        };
        Ok(self.config.founder_as_officer(female))
    }

    pub(super) fn save_to_officer_library(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let result = (|| -> Result<String> {
            let officer = match index {
                Some(i) => self
                    .config
                    .officers
                    .get(i)
                    .context("The selected officer is missing.")?
                    .clone(),
                None => self.founder_snapshot()?,
            };
            let name = officer.name();
            if SavedOfficers::save(&app_dir().join("officers"), officer)? {
                Ok(format!("{name} was saved to the officer library."))
            } else {
                Ok(format!(
                    "This version of {name} is already in the officer library."
                ))
            }
        })();
        self.report_officer_action(result, cx);
    }

    pub(super) fn open_officer_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.court_view = CourtView::Library;
        self.officer_notice = None;
        match SavedOfficers::read(&app_dir().join("officers")) {
            Ok(saved) => self.saved_officers = saved,
            Err(error) => {
                self.saved_officers = SavedOfficers::default();
                self.report_officer_action(
                    Err(error.context("Could not open the officer library")),
                    cx,
                );
            }
        }
        self.clear_search(window, cx);
        cx.notify();
    }

    pub(super) fn promote_officer(
        &mut self,
        officer: Officer,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = (|| -> Result<String> {
            let founder = self.founder_snapshot()?;
            let name = officer.name();
            let random_age = officer.age.is_none();
            let default_portrait = officer.art_set.is_empty();
            self.config.make_founder(officer, index, founder.female)?;
            self.sync_founder_fields(&self.config, window, cx);
            self.relationship_editor.clear_selection();
            self.founder_tab = CharacterTab::Identity;
            self.change_page(Page::Founder, window, cx);
            self.restore_portrait_source(cx);
            self.edited(cx);
            let mut message = format!(
                "{name} is now founder. {} joined the court.",
                founder.name()
            );
            if random_age {
                message.push_str(&format!(" Starting age set to {DEFAULT_OFFICER_AGE}."));
            }
            if default_portrait {
                message.push_str(" A default portrait was assigned.");
            }
            Ok(message)
        })();
        self.report_officer_action(result, cx);
    }

    fn report_officer_action(&mut self, result: Result<String>, cx: &mut Context<Self>) {
        self.officer_notice = Some(match result {
            Ok(message) => (message, JADE),
            Err(error) => (format!("{error:#}"), CINNABAR),
        });
        cx.notify();
    }

    fn add_saved_officer(&mut self, id: &str, cx: &mut Context<Self>) {
        let result = (|| {
            let officer = self
                .saved_officers
                .get(id)
                .context("The saved officer is missing.")?;
            ensure!(
                self.config.officer_count() < MAX_OFFICERS,
                "Choose up to {MAX_OFFICERS} starting officers."
            );
            ensure!(
                !self.config.officers.contains(officer)
                    && self.founder_snapshot().ok()
                        != Some(officer.clone().with_founder_defaults()),
                "This officer is already in the project."
            );
            let name = officer.name();
            self.config.officers.push(officer.clone());
            self.edited(cx);
            Ok(format!("{name} joined the starting court."))
        })();
        self.report_officer_action(result, cx);
    }

    fn delete_saved_officer(&mut self, id: &str, cx: &mut Context<Self>) {
        let result = (|| {
            let index = self
                .saved_officers
                .entries
                .iter()
                .position(|(key, _)| key == id)
                .context("The saved officer is missing.")?;
            let path = app_dir().join("officers").join(format!("{id}.json"));
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(error).context("Could not delete the saved copy");
            }
            let (_, officer) = self.saved_officers.entries.remove(index);
            Ok(format!("Deleted the saved copy of {}.", officer.name()))
        })();
        self.report_officer_action(result, cx);
    }

    pub(super) fn officer_library(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query(cx);
        let founder = self.founder_snapshot().ok();
        let entries = self
            .saved_officers
            .entries
            .iter()
            .filter_map(|(id, officer)| {
                let class = CLASSES
                    .iter()
                    .find(|c| c.0 == officer.subtype)
                    .unwrap_or(&CLASSES[0]);
                let name = officer.name();
                matches_text(&query, &[&name, class.1, &officer.title])
                    .then_some((id, officer, class))
            })
            .collect::<Vec<_>>();
        let page = self.catalog_page(Catalog::Characters, entries.len());
        self.catalog_column()
            .gap_2()
            .child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .flex_wrap()
                    .child(
                        control("back-from-officer-library", false)
                            .child("← Starting officers")
                            .on_click(cx.listener(|s, _, window, cx| s.return_to_officers(window, cx))),
                    )
                    .child(self.heading("Officer library", 28.).flex_1())
                    .child(caption(format!("{} / {MAX_OFFICERS} court slots", self.config.officer_count()))),
            )
            .child(body("Saved characters are available across projects. Add a copy to your court or make one your founder."))
            .child(self.search_box())
            .child(self.pagination(Catalog::Characters, page, cx))
            .child(self.catalog_results(
                Catalog::Characters,
                col()
                    .gap_2()
                    .when(entries.is_empty(), |c| {
                        c.child(body(if self.saved_officers.entries.is_empty() {
                            "Save a custom officer from Starting officers or save your founder under Personal details."
                        } else {
                            "No saved officers match your search."
                        }))
                    })
                    .children(entries[page.range()].iter().map(|&(id, officer, class)| {
                        let is_founder = founder.as_ref()
                            .is_some_and(|founder| *founder == officer.clone().with_founder_defaults());
                        self.saved_officer_row(id, officer, class.1, class.3, is_founder, cx)
                    })),
            ))
            .into_any_element()
    }

    fn saved_officer_row(
        &self,
        id: &str,
        officer: &Officer,
        class: &str,
        tone: u32,
        is_founder: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let in_court = self.config.officers.contains(officer);
        let full = self.config.officer_count() >= MAX_OFFICERS;
        let full_for_promotion = full && !in_court;
        let add_label = if is_founder {
            "Current founder"
        } else if in_court {
            "In court"
        } else {
            "Add to court"
        };
        let age = officer
            .age
            .map_or_else(|| "Random age".into(), |age| format!("Age {age}"));
        let [add_id, promote_id, delete_id] = std::array::from_fn(|_| id.to_owned());
        panel().child(
            row_ui()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(dot(tone, 9.))
                .child(
                    col()
                        .flex_1()
                        .min_w(ui_length(170.))
                        .child(caption(officer.name()))
                        .child(body(format!(
                            "{class} · {age} · {} traits · {} equipped",
                            officer.starting_traits.len(),
                            officer.starting_ancillaries.len()
                        )))
                        .when(!officer.title.is_empty(), |c| {
                            c.child(body(officer.title.clone()))
                        }),
                )
                .child(
                    Button::new(SharedString::from(format!("add-saved-{id}")))
                        .label(add_label)
                        .disabled(full || is_founder || in_court)
                        .on_click(cx.listener(move |s, _, _, cx| s.add_saved_officer(&add_id, cx))),
                )
                .child(
                    Button::new(SharedString::from(format!("promote-saved-{id}")))
                        .label("Make founder")
                        .tooltip(if full_for_promotion {
                            "Free a court slot for the current founder first."
                        } else {
                            "The current founder moves to the starting court."
                        })
                        .disabled(is_founder || full_for_promotion)
                        .on_click(cx.listener(move |s, _, window, cx| {
                            if let Some(officer) = s.saved_officers.get(&promote_id).cloned() {
                                let index = s.config.officers.iter().position(|o| o == &officer);
                                s.promote_officer(officer, index, window, cx);
                            }
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("delete-saved-{id}")))
                        .label("Delete saved copy")
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.delete_saved_officer(&delete_id, cx)),
                        ),
                ),
        )
    }
}
