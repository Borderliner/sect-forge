use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path, time::UNIX_EPOCH};

use anyhow::{Context as _, Result, ensure};
use gpui::{AnyElement, Context, Div, SharedString, Window, prelude::*};
use gpui_component::{Disableable, WindowExt as _, button::Button};
use uuid::Uuid;

use super::{
    CINNABAR, CLASSES, Catalog, Editor, Gender, JADE, Page, body, caption, col,
    control, folders, matches_text, row_ui,
};
use crate::config::{
    Attribute, BASE_ART, DEFAULT_OFFICER_AGE, MAX_OFFICERS, Officer, app_dir,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CourtView {
    Roster,
    Historical,
    HistoricalTemplate,
    Library,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Attribute, Config};

    #[test]
    fn replaces_a_linked_build_after_project_reopens() -> Result<()> {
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
        let (id, changed) = SavedOfficers::save(&directory, officer.clone())?;
        assert!(changed);
        officer.library_id = Some(id);
        assert_eq!(
            SavedOfficers::save(&directory, officer.clone())?,
            (id, false)
        );

        let mut project = Config::default();
        project.officers.push(officer);
        let project_path = temp.path().join("project.json");
        folders::write_project(&project_path, project)?;
        let mut reopened_project = folders::read_project(&project_path)?;
        let officer = &mut reopened_project.officers[0];
        officer.forename = "Yanyu".into();
        officer.age = Some(69);
        officer
            .starting_ancillaries
            .insert("weapon".into(), "spear".into());
        assert_eq!(
            SavedOfficers::save(&directory, officer.clone())?,
            (id, true)
        );
        let reopened = SavedOfficers::read(&directory)?;
        assert_eq!(reopened.entries.len(), 1);
        assert_eq!(reopened.get(id), Some(&*officer));
        Ok(())
    }

    #[test]
    fn legacy_snapshots_keep_the_newest_build_and_archive_the_originals() -> Result<()> {
        use std::{fs::OpenOptions, time::Duration};

        let temp = tempfile::tempdir()?;
        let directory = temp.path();
        let mut original = Config::default().founder_as_officer(false);
        original.age = Some(25);
        let mut latest = original.clone();
        latest.age = Some(32);
        let old_name = format!("{}.json", "a".repeat(64));
        let latest_name = format!("{}.json", "b".repeat(64));
        for (name, officer, modified) in [
            (&old_name, &original, 1_000),
            (&latest_name, &latest, 2_000),
        ] {
            let path = directory.join(name);
            folders::write_json(&path, officer)?;
            OpenOptions::new()
                .write(true)
                .open(path)?
                .set_modified(UNIX_EPOCH + Duration::from_secs(modified))?;
        }

        let migrated = SavedOfficers::read(directory)?;
        let id = legacy_id(&latest);
        latest.library_id = Some(id);
        assert_eq!(migrated.entries.len(), 1);
        assert_eq!(migrated.get(id), Some(&latest));
        for name in [&old_name, &latest_name] {
            assert!(!directory.join(name).exists());
            assert!(directory.join("archive").join(name).is_file());
        }
        assert!(matches_saved_officer(&original, id));

        original.age = Some(35);
        assert_eq!(
            SavedOfficers::save(directory, original.clone())?,
            (id, true)
        );
        original.library_id = Some(id);
        let reopened = SavedOfficers::read(directory)?;
        assert_eq!(reopened.entries.len(), 1);
        assert_eq!(reopened.get(id), Some(&original));
        Ok(())
    }

    #[test]
    fn independent_new_officers_can_share_a_name() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut officer = Config::default().founder_as_officer(false);
        let (first, _) = SavedOfficers::save(temp.path(), officer.clone())?;
        officer.age = Some(40);
        let (second, _) = SavedOfficers::save(temp.path(), officer.clone())?;
        officer.library_id = Some(second);
        let reopened = SavedOfficers::read(temp.path())?;
        assert_eq!(reopened.entries.len(), 2);
        assert_ne!(first, second);
        assert_eq!(reopened.get(second), Some(&officer));
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct SavedOfficers {
    entries: Vec<(Uuid, Officer)>,
}

impl SavedOfficers {
    /// Every saved officer with its library id.
    pub(super) fn entries(&self) -> impl Iterator<Item = &(Uuid, Officer)> {
        self.entries.iter()
    }

    fn read(directory: &Path) -> Result<Self> {
        let paths = match fs::read_dir(directory) {
            Ok(paths) => paths,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        };
        let mut entries = Vec::new();
        let mut legacy = BTreeMap::<_, Vec<_>>::new();
        for entry in paths {
            let entry = entry?;
            let path = entry.path();
            let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let id = Uuid::try_parse(stem)
                .ok()
                .filter(|id| id.to_string() == stem);
            if id.is_none() && !(stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit())) {
                continue;
            }
            let mut officer: Officer = serde_json::from_slice(&fs::read(&path)?)
                .with_context(|| format!("Read {}", path.display()))?;
            // Saves from the Windows build store C:\ paths; point them at this machine.
            officer.character.resolve_pack_paths();
            officer
                .validate()
                .with_context(|| format!("Read {}", path.display()))?;
            if let Some(id) = id {
                officer.library_id = Some(id);
                entries.push((id, officer));
            } else {
                let modified = entry.metadata()?.modified().unwrap_or(UNIX_EPOCH);
                legacy.entry(legacy_id(&officer)).or_default().push((
                    modified,
                    entry.file_name(),
                    officer,
                ));
            }
        }
        for (id, snapshots) in legacy {
            if !entries.iter().any(|(key, _)| *key == id)
                && let Some((_, _, latest)) = snapshots
                    .iter()
                    .max_by_key(|(modified, name, _)| (*modified, name))
            {
                let mut officer = latest.clone();
                officer.library_id = Some(id);
                folders::write_json(&directory.join(format!("{id}.json")), &officer)?;
                entries.push((id, officer));
            }
            // Archive only after the current build has been saved. A retry keeps that build.
            let archive = directory.join("archive");
            fs::create_dir_all(&archive)?;
            for (_, name, _) in snapshots {
                fs::rename(directory.join(&name), archive.join(&name))
                    .with_context(|| format!("Archive {}", name.to_string_lossy()))?;
            }
        }
        entries.sort_by(|(a_id, a), (b_id, b)| {
            a.surname
                .cmp(&b.surname)
                .then(a.forename.cmp(&b.forename))
                .then(a_id.cmp(b_id))
        });
        Ok(Self { entries })
    }

    #[cfg(test)]
    fn save(directory: &Path, mut officer: Officer) -> Result<(Uuid, bool)> {
        officer.validate()?;
        let saved = Self::read(directory)?;
        let id = officer.library_id.unwrap_or_else(|| {
            let legacy_id = legacy_id(&officer);
            saved
                .get(legacy_id)
                .map_or_else(Uuid::new_v4, |_| legacy_id)
        });
        officer.library_id = Some(id);
        if saved.get(id) == Some(&officer) {
            return Ok((id, false));
        }
        fs::create_dir_all(directory)?;
        folders::write_json(&directory.join(format!("{id}.json")), &officer)?;
        Ok((id, true))
    }

    /// Stores `officer` under its library id, in memory and on disk. Returns whether it
    /// changed. A character that isn't valid yet, such as one with an empty name while it
    /// is typed, is left as last stored.
    fn put(&mut self, directory: &Path, mut officer: Officer) -> Result<bool> {
        let id = officer.library_id.context("The character has no library id.")?;
        officer.validate()?;
        if self.get(id) == Some(&officer) {
            return Ok(false);
        }
        fs::create_dir_all(directory)?;
        folders::write_json(&directory.join(format!("{id}.json")), &officer)?;
        match self.entries.iter_mut().find(|(key, _)| *key == id) {
            Some((_, entry)) => *entry = officer,
            None => self.entries.push((id, officer)),
        }
        Ok(true)
    }

    pub(super) fn get(&self, id: Uuid) -> Option<&Officer> {
        self.entries
            .iter()
            .find_map(|(key, officer)| (*key == id).then_some(officer))
    }
}

fn legacy_id(officer: &Officer) -> Uuid {
    let key = format!(
        "sect-forge-officer\0{}\0{}\0{}",
        officer.surname.trim().to_lowercase(),
        officer.forename.trim().to_lowercase(),
        officer.female,
    );
    Uuid::new_v5(&Uuid::NAMESPACE_OID, key.as_bytes())
}

fn matches_saved_officer(officer: &Officer, id: Uuid) -> bool {
    officer.library_id.unwrap_or_else(|| legacy_id(officer)) == id
}

/// Where the officer library keeps its characters, one file each.
fn library_dir() -> std::path::PathBuf {
    app_dir().join("officers")
}

impl Editor {
    pub(super) fn founder_snapshot(&self) -> Result<Officer> {
        let female = match self.config.art_set.as_str() {
            "" | BASE_ART if self.config.portrait_pack.is_none() => false,
            _ => self.founder_gender().context(
                "Load the current founder’s portrait in the selected campaign before saving or changing the founder.",
            )? == Gender::Female,
        };
        Ok(self.config.founder_as_officer(female))
    }

    /// The founder as the library stores them. Gender comes from the portrait when its
    /// gallery is loaded, else from the stored copy.
    fn founder_for_library(&self) -> Officer {
        let female = match self.founder_snapshot() {
            Ok(founder) => founder.female,
            Err(_) => self
                .config
                .library_id
                .and_then(|id| self.saved_officers.get(id))
                .is_some_and(|saved| saved.female),
        };
        self.config.founder_as_officer(female)
    }

    /// Loads the officer library, the one store of characters every project uses.
    pub(super) fn load_library(&mut self) {
        match SavedOfficers::read(&library_dir()) {
            Ok(saved) => self.saved_officers = saved,
            Err(error) => eprintln!("Could not read the officer library: {error:#}"),
        }
    }

    /// Writes this project's characters to the library, so an edit shows in every project
    /// that uses the character.
    pub(super) fn sync_library(&mut self) {
        let directory = library_dir();
        let mut characters: Vec<Officer> = self.config.officers.clone();
        // A library edit borrows the project's founder; only its one officer is edited.
        if self.library_edit.is_none() {
            characters.push(self.founder_for_library());
        }
        for officer in characters {
            if officer.library_id.is_none() {
                continue;
            }
            if let Err(error) = self.saved_officers.put(&directory, officer) {
                // Usually a character mid-edit, such as an empty name; the next edit retries.
                eprintln!("Officer library: {error:#}");
            }
        }
    }

    /// Links the open project to the library. Each character takes the library's copy;
    /// one missing from the library (deleted, or from another computer) is added back from
    /// the project's own copy; one without a library id gets one.
    pub(super) fn link_project_to_library(&mut self) {
        let mut used = std::collections::BTreeSet::new();
        // Gives a character its record; true when it already had one to take the copy of.
        let mut claim = |library_id: &mut Option<Uuid>, legacy: Uuid, saved: &SavedOfficers| {
            let had_id = library_id.is_some();
            let id = match *library_id {
                Some(id) => id,
                // Older projects: the library matched characters by name.
                None if saved.get(legacy).is_some() && !used.contains(&legacy) => legacy,
                None => Uuid::new_v4(),
            };
            // Two characters in one project never share a record.
            let (id, had_id) = if used.insert(id) {
                (id, had_id)
            } else {
                let fresh = Uuid::new_v4();
                used.insert(fresh);
                (fresh, false)
            };
            *library_id = Some(id);
            had_id
        };
        let founder = self.founder_for_library();
        let mut founder_id = founder.library_id;
        let linked = claim(&mut founder_id, legacy_id(&founder), &self.saved_officers);
        self.config.character.library_id = founder_id;
        if linked && let Some(saved) = founder_id.and_then(|id| self.saved_officers.get(id)) {
            self.config.set_founder(saved.clone().with_founder_defaults());
        }
        for index in 0..self.config.officers.len() {
            let officer = &mut self.config.officers[index];
            let legacy = legacy_id(officer);
            let linked = claim(&mut officer.character.library_id, legacy, &self.saved_officers);
            if linked
                && let Some(saved) = officer.library_id.and_then(|id| self.saved_officers.get(id))
            {
                *officer = saved.clone();
            }
        }
        self.sync_library();
    }

    pub(super) fn open_officer_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.court_view = CourtView::Library;
        self.officer_notice = None;
        match SavedOfficers::read(&library_dir()) {
            Ok(saved) => self.saved_officers = saved,
            Err(error) => {
                self.report_officer_action(
                    Err(error.context("Could not open the officer library")),
                    cx,
                );
            }
        }
        self.clear_search(window, cx);
        // Load the saved officers' portraits.
        self.refresh_galleries(cx);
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
            // Stay on this page: the Faction leader card shows the new founder at once.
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

    pub(super) fn report_officer_action(&mut self, result: Result<String>, cx: &mut Context<Self>) {
        self.officer_notice = Some(match result {
            Ok(message) => (message, JADE),
            Err(error) => (format!("{error:#}"), CINNABAR),
        });
        cx.notify();
    }

    fn saved_officer_position(&self, id: Uuid) -> Option<usize> {
        self.config
            .officers
            .iter()
            .position(|officer| matches_saved_officer(officer, id))
    }

    fn founder_library_id(&self) -> Option<Uuid> {
        self.config.library_id.or_else(|| {
            self.founder_snapshot()
                .ok()
                .map(|founder| legacy_id(&founder))
        })
    }

    fn add_saved_officer(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let result = (|| {
            let officer = self
                .saved_officers
                .get(id)
                .context("The saved officer is missing.")?;
            ensure!(
                self.config.officer_count() < MAX_OFFICERS,
                "Choose up to {MAX_OFFICERS} roster officers."
            );
            ensure!(
                self.saved_officer_position(id).is_none() && self.founder_library_id() != Some(id),
                "This officer is already in the project."
            );
            let name = officer.name();
            self.config.officers.push(officer.clone());
            self.edited(cx);
            Ok(format!("{name} joined the starting court."))
        })();
        self.report_officer_action(result, cx);
    }

    /// Asks before deleting a saved officer from the library.
    fn confirm_delete_saved_officer(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_component::WindowExt as _;
        let name = self
            .saved_officers
            .get(id)
            .map_or_else(|| "this officer".to_owned(), Officer::name);
        // The Roster shares the library's characters, so one in use can't be deleted.
        let project = self.project_config();
        let founder = project.library_id == Some(id);
        if founder || project.officers.iter().any(|officer| officer.library_id == Some(id)) {
            let role = if founder { "the faction leader of" } else { "in the Roster of" };
            self.report_officer_action(
                Err(anyhow::anyhow!(
                    "{name} is {role} this project. Remove them from the Roster first."
                )),
                cx,
            );
            return;
        }
        let editor = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let editor = editor.clone();
            dialog
                .title("Delete saved officer?")
                .child(body(format!(
                    "Delete {name} from the officer library? This can't be undone. Another \
                     project that still has {name} adds them back when it opens."
                )))
                .confirm()
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default()
                        .ok_text("Delete")
                        .ok_variant(gpui_component::button::ButtonVariant::Danger)
                        .cancel_text("Cancel"),
                )
                .on_ok(move |_, _, cx| {
                    let _ = editor.update(cx, |this, cx| this.delete_saved_officer(id, cx));
                    true
                })
        });
    }

    fn delete_saved_officer(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let result = (|| {
            let index = self
                .saved_officers
                .entries
                .iter()
                .position(|(key, _)| *key == id)
                .context("The saved officer is missing.")?;
            let path = library_dir().join(format!("{id}.json"));
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(error).context("Could not delete the saved copy");
            }
            let (_, officer) = self.saved_officers.entries.remove(index);
            Ok(format!("Deleted {} from the officer library.", officer.name()))
        })();
        self.report_officer_action(result, cx);
    }

    /// Sort buttons for an officer list, shared by the Officer Library and Starting
    /// officers. A first click sorts ascending; clicking the active button again flips the
    /// direction. `current` is the list's sort and `set` stores a new one.
    pub(super) fn officer_sort_buttons(
        &self,
        scope: &str,
        current: Option<(Option<Attribute>, bool)>,
        set: fn(&mut Editor, Option<(Option<Attribute>, bool)>),
        cx: &mut Context<Self>,
    ) -> Div {
        let keys = [
            ("Total", None),
            ("Expertise", Some(Attribute::Expertise)),
            ("Resolve", Some(Attribute::Resolve)),
            ("Cunning", Some(Attribute::Cunning)),
            ("Instinct", Some(Attribute::Instinct)),
            ("Authority", Some(Attribute::Authority)),
        ];
        row_ui()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(caption("Sort:"))
            .children(keys.into_iter().map(|(label, stat)| {
                let active = current.filter(|(key, _)| *key == stat);
                let text = match active {
                    Some((_, true)) => format!("{label} ▲"),
                    Some((_, false)) => format!("{label} ▼"),
                    None => label.to_owned(),
                };
                // Each button takes its attribute's colour, as on the attribute bars; the
                // total is white.
                let accent = stat
                    .and_then(|attribute| Attribute::ALL.iter().position(|a| *a == attribute))
                    .map_or(0xf2efe6, |index| super::attribute_preview::BAR_COLOURS[index]);
                control(format!("{scope}-sort-{label}"), active.is_some())
                    .border_color(gpui::rgb(accent))
                    .when(active.is_some(), |button| {
                        button
                            .bg(gpui::rgb(accent))
                            .text_color(gpui::rgb(if stat.is_none() { 0x1a1a1a } else { 0xffffff }))
                    })
                    .child(text)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let next = match current {
                            Some((key, ascending)) if key == stat => Some((stat, !ascending)),
                            _ => Some((stat, true)),
                        };
                        set(s, next);
                        s.set_results_page(0);
                        cx.notify();
                    }))
            }))
    }

    /// Orders an officer list by `sort` (an attribute or the total, and direction), as the
    /// sort buttons choose. Equal values keep their order; officers without stats go last.
    pub(super) fn sort_officers<T>(
        &self,
        entries: Vec<T>,
        officer: impl Fn(&T) -> &Officer,
        sort: Option<(Option<Attribute>, bool)>,
    ) -> Vec<T> {
        let Some((stat, ascending)) = sort else {
            return entries;
        };
        let value = |officer: &Officer| {
            self.officer_attributes(officer).ok().map(|preview| match stat {
                Some(attribute) => {
                    let index = Attribute::ALL.iter().position(|a| *a == attribute).unwrap_or(0);
                    preview.total[index]
                }
                None => preview.total.iter().sum(),
            })
        };
        let mut keyed: Vec<_> = entries
            .into_iter()
            .map(|entry| (value(officer(&entry)), entry))
            .collect();
        keyed.sort_by(|(a, _), (b, _)| match (a, b) {
            (Some(a), Some(b)) if ascending => a.total_cmp(b),
            (Some(a), Some(b)) => b.total_cmp(a),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
        keyed.into_iter().map(|(_, entry)| entry).collect()
    }

    pub(super) fn officer_library(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query(cx);
        let founder_id = self.founder_library_id();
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
        let entries = self.sort_officers(entries, |entry| entry.1, self.library_sort);
        let page = self.catalog_page(Catalog::Characters, entries.len());
        self.catalog_column()
            .gap_2()
            .child(
                row_ui()
                    .gap_3()
                    .items_center()
                    .flex_wrap()
                    .child(self.heading("Officer Library", 28.).flex_1())
                    // The library is unlimited; only a project's court has a size limit.
                    .child(caption(match self.saved_officers.entries().count() {
                        1 => "1 saved officer".to_owned(),
                        count => format!("{count} saved officers"),
                    }))
                    .child(
                        Button::new("create-saved-officer")
                            .label("Create new officer")
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.create_saved_officer(window, cx)
                            })),
                    ),
            )
            .child(body("Every character from every project. The Roster uses these same characters, so an edit shows wherever a character is used."))
            .child(self.search_box())
            .child(self.officer_sort_buttons(
                "library",
                self.library_sort,
                |s, sort| s.library_sort = sort,
                cx,
            ))
            .child(self.pagination(Catalog::Characters, page, cx))
            .child(self.catalog_results(
                Catalog::Characters,
                col()
                    .gap_2()
                    .when(entries.is_empty(), |c| {
                        c.child(body(if self.saved_officers.entries.is_empty() {
                            "Create a new officer to start the library."
                        } else {
                            "No saved officers match your search."
                        }))
                    })
                    .children(entries[page.range()].iter().map(|&(id, officer, _)| {
                        let is_founder = founder_id == Some(*id);
                        self.saved_officer_row(*id, officer, is_founder, cx)
                    })),
            ))
            .into_any_element()
    }

    fn saved_officer_row(
        &self,
        id: Uuid,
        officer: &Officer,
        is_founder: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let in_court = self.saved_officer_position(id).is_some();
        let full = self.config.officer_count() >= MAX_OFFICERS;
        let full_for_promotion = full && !in_court;
        let add_label = if is_founder {
            "Current founder"
        } else if in_court {
            "In court"
        } else {
            "Add to court"
        };
        let buttons = vec![
            Button::new(SharedString::from(format!("add-saved-{id}")))
                .label(add_label)
                .disabled(full || is_founder || in_court)
                .when(full && !is_founder && !in_court, |button| {
                    button.tooltip(format!(
                        "This project's starting court is full ({MAX_OFFICERS} officers)."
                    ))
                })
                .on_click(cx.listener(move |s, _, _, cx| {
                    cx.stop_propagation();
                    s.add_saved_officer(id, cx)
                }))
                .into_any_element(),
            Button::new(SharedString::from(format!("promote-saved-{id}")))
                .label("Make founder")
                .tooltip(if full_for_promotion {
                    "Free a court slot for the current founder first."
                } else {
                    "The current founder moves to the starting court."
                })
                .disabled(is_founder || full_for_promotion)
                .on_click(cx.listener(move |s, _, window, cx| {
                    cx.stop_propagation();
                    if let Some(saved) = s.saved_officers.get(id) {
                        let index = s.saved_officer_position(id);
                        let mut officer = index.map_or(saved, |i| &s.config.officers[i]).clone();
                        officer.library_id = Some(id);
                        s.promote_officer(officer, index, window, cx);
                    }
                }))
                .into_any_element(),
            Button::new(SharedString::from(format!("delete-saved-{id}")))
                .label("Delete")
                .on_click(cx.listener(move |s, _, window, cx| {
                    cx.stop_propagation();
                    s.confirm_delete_saved_officer(id, window, cx)
                }))
                .into_any_element(),
        ];
        // The same card as Starting officers, with the library's own buttons.
        self.officer_card(
            &format!("saved-{id}"),
            officer,
            super::founder_options::CardOpens::Library(id),
            buttons,
            cx,
        )
    }
}

/// Leaving the character screen. Edits go to the officer library as they are made, so
/// leaving with changes asks whether to keep them; Don't save puts the character back.
impl Editor {
    /// The edited character as the officer library stores it, for spotting changes.
    fn character_state(&self) -> Option<(Option<usize>, String)> {
        let (index, mut officer) = match &self.officer_editor {
            Some(editor) => (
                Some(editor.index),
                self.config.officers.get(editor.index)?.clone(),
            ),
            // Gender comes from the portrait, which the state already includes, so this
            // needs no loaded gallery.
            None => (None, self.config.founder_as_officer(false)),
        };
        officer.character.library_id = None;
        Some((index, serde_json::to_string(&officer).ok()?))
    }

    /// Remembers the edited character as it is now, so leaving only asks after changes.
    pub(super) fn mark_character_unchanged(&mut self) {
        self.character_baseline = self.character_state();
        self.character_snapshot = Some(self.config.clone());
    }

    fn character_changed(&self) -> bool {
        match (&self.character_baseline, self.character_state()) {
            (Some(baseline), Some(now)) => *baseline != now,
            _ => false,
        }
    }

    /// Puts the character on the character screen back as it was at the baseline, in the
    /// library too.
    fn discard_character_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.character_snapshot.clone() else {
            return;
        };
        match self.officer_editor.as_ref().map(|editor| editor.index) {
            Some(index) => {
                if let (Some(officer), Some(previous)) =
                    (self.config.officers.get_mut(index), saved.officers.get(index))
                {
                    *officer = previous.clone();
                }
            }
            None => {
                // Only the founder's own fields, so edits on other pages are kept. A
                // portrait can also rename the faction, so that comes back too.
                let config = &mut self.config;
                config.forename = saved.forename.clone();
                config.surname = saved.surname.clone();
                config.founder_age = saved.founder_age;
                config.founder_title = saved.founder_title.clone();
                config.legendary_founder = saved.legendary_founder;
                config.founder_attributes = saved.founder_attributes.clone();
                config.character = saved.character.clone();
                config.sect_name = saved.sect_name.clone();
                let faction = saved.faction_key.clone();
                // Name boxes hold their own text; show the restored names.
                self.set_name(super::NameField::Faction, saved.sect_name.clone(), window, cx);
                let current = self.config.clone();
                self.sync_founder_fields(&current, window, cx);
                self.config.faction_key = faction;
                self.restore_portrait_source(cx);
            }
        }
        self.mark_character_unchanged();
        self.edited(cx);
    }

    /// Reset: undoes every edit since the screen opened and stays on it.
    pub(super) fn reset_character(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.character_changed() {
            return;
        }
        self.discard_character_changes(window, cx);
        // The officer's text boxes hold their own text; rebuild them from the restored one.
        if let Some(index) = self.officer_editor.as_ref().map(|editor| editor.index) {
            self.edit_officer(index, window, cx);
        }
    }

    /// Leaves the character screen. With changes since it opened, first asks whether to
    /// save them (Save), discard them (Don't save) or stay (Cancel).
    pub(super) fn leave_character(
        &mut self,
        leave: Leave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The current page in the rail: from an officer that means its list; from the
        // founder there is nowhere to go.
        let leave = match leave {
            Leave::To(page) if page == self.page && self.officer_editor.is_some() => Leave::Back,
            Leave::To(page) if page == self.page => return,
            leave => leave,
        };
        if !self.in_character_editor() || !self.character_changed() {
            self.go(leave, window, cx);
            return;
        }
        let name = match self.officer_editor.as_ref() {
            Some(editor) => self
                .config
                .officers
                .get(editor.index)
                .map_or_else(|| "This character".into(), Officer::name),
            None => self
                .founder_snapshot()
                .map(|officer| officer.name())
                .unwrap_or_else(|_| "This character".into()),
        };
        let question = format!(
            "Save the changes to {name} before leaving? Don't save discards them."
        );
        let editor = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = editor.clone();
            let skip = editor.clone();
            dialog
                .title("Save changes?")
                .child(body(question.clone()))
                .overlay_closable(false)
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default()
                        .ok_text("Save")
                        .cancel_text("Cancel"),
                )
                .footer(move |ok, cancel, window, cx| {
                    let skip = skip.clone();
                    vec![
                        cancel(window, cx),
                        Button::new("dont-save")
                            .label("Don't save")
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                let _ = skip.update(cx, |this, cx| {
                                    this.discard_character_changes(window, cx);
                                    this.go(leave, window, cx);
                                });
                            })
                            .into_any_element(),
                        ok(window, cx),
                    ]
                })
                .on_ok(move |_, window, cx| {
                    let _ = save.update(cx, |this, cx| {
                        // Edits already live in the library; make sure the last one is stored.
                        this.sync_library();
                        this.mark_character_unchanged();
                        this.go(leave, window, cx);
                    });
                    true
                })
        });
    }

    fn go(&mut self, leave: Leave, window: &mut Window, cx: &mut Context<Self>) {
        match leave {
            Leave::Back if self.officer_editor.is_some() => self.return_to_officers(window, cx),
            Leave::Back => self.change_page(Page::Officers, window, cx),
            Leave::To(page) => {
                self.change_page(page, window, cx);
                if page == Page::Library {
                    self.open_officer_library(window, cx);
                }
            }
        }
        cx.notify();
    }
}

/// Where leaving the character screen goes: back to its parent (the officer list, or the
/// officer list after the founder), or to a page picked in the rail.
#[derive(Clone, Copy)]
pub(super) enum Leave {
    Back,
    To(Page),
}
