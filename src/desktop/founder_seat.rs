use super::{
    Button, Context, CourtView, Div, Editor, Leave, Page, Seat, Window, col, founder_options,
};
use crate::config::{Config, Officer};
use anyhow::{Result, ensure};
use gpui::{prelude::*, rgb};
use gpui_component::{
    WindowExt as _,
    button::{ButtonCustomVariant, ButtonVariants},
};

/// Prepare the editable sheet without changing the project that Save writes.
fn with_first_founder(
    project: &Config,
    officer: Officer,
    court_index: Option<usize>,
) -> Result<Config> {
    ensure!(
        project.founder_pending,
        "This faction already has a founder."
    );
    let mut draft = project.clone();
    draft.make_founder(officer, court_index)?;
    Ok(draft)
}

impl Editor {
    pub(super) fn empty_founder_seat(&self, cx: &mut Context<Self>) -> Div {
        let secondary = ButtonCustomVariant::new(cx)
            .color(rgb(super::CARD).into())
            .border(rgb(super::LINE).into())
            .foreground(rgb(super::PAPER).into())
            .hover(rgb(super::LIFT).into())
            .active(rgb(super::INK).into());
        let primary = secondary
            .color(rgb(super::GOLD).into())
            .border(rgb(super::GOLD).into())
            .foreground(rgb(super::INK).into())
            .hover(rgb(0xf1ce8e).into())
            .active(rgb(super::GOLD).into());
        col()
            .gap_2()
            .child(self.heading("Founder's seat", 26.))
            .child(
                Button::new("create-founder")
                    .custom(primary)
                    .label("Create founder")
                    .on_click(cx.listener(|s, _, window, cx| {
                        if let Err(error) = s.begin_founder_draft(
                            s.page,
                            founder_options::new_officer(None),
                            None,
                            window,
                            cx,
                        ) {
                            window.push_notification(format!("{error:#}"), cx);
                        }
                    })),
            )
            .child(
                Button::new("pick-founder")
                    .custom(secondary)
                    .label("Choose from library")
                    .on_click(cx.listener(|s, _, window, cx| {
                        let origin = s.page;
                        s.change_page(Page::Officers, window, cx);
                        s.browse_officer_library(CourtView::PickFounder(origin), window, cx);
                    })),
            )
            .child(
                Button::new("copy-founder")
                    .custom(secondary)
                    .label("Copy historical character")
                    .on_click(cx.listener(|s, _, window, cx| {
                        let origin = s.page;
                        s.change_page(Page::Officers, window, cx);
                        s.court_view = CourtView::CopyFounder(origin);
                        s.officer_notice = None;
                        s.clear_search(window, cx);
                        cx.notify();
                    })),
            )
    }

    pub(super) fn begin_founder_draft(
        &mut self,
        origin: Page,
        officer: Officer,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // Every character lives in the Officer Library; a new founder joins it once chosen.
        let mut officer = officer;
        if officer.library_id.is_none() {
            officer.library_id = Some(uuid::Uuid::new_v4());
        }
        let draft = with_first_founder(&self.config, officer, index)?;
        self.change_page(Page::Officers, window, cx);
        self.court_view = CourtView::Roster;
        self.officer_notice = None;
        self.list_place = None;
        self.founder_draft = Some((origin, std::mem::replace(&mut self.config, draft)));
        self.edit_officer(Seat::Founder, window, cx);
        Ok(())
    }

    pub(super) fn finish_founder_draft(
        &mut self,
        keep: bool,
        leave: Leave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if keep && let Err(error) = self.config.founder.validate() {
            window.push_notification(format!("{error:#}"), cx);
            return false;
        }
        let Some((origin, project)) = self.founder_draft.take() else {
            return false;
        };
        if keep {
            self.relationship_editor.clear_selection();
            self.edited(cx);
        } else {
            self.config = project;
            self.show_faction_name(self.config.sect_name.clone(), window, cx);
        }
        self.return_to_officers(window, cx);
        let destination = match leave {
            Leave::Back => origin,
            Leave::To(page) => page,
        };
        self.change_page(destination, window, cx);
        if destination == Page::Library {
            self.open_officer_library(window, cx);
        }
        true
    }

    pub(super) fn cancel_founder_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(origin) = self.court_view.founder_origin() {
            self.return_to_officers(window, cx);
            self.change_page(origin, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relationships::{Person, Relationship, Tie};

    #[test]
    fn previewing_a_library_officer_preserves_the_saved_roster_until_confirmation() -> Result<()> {
        let officer = founder_options::new_officer(Some(uuid::Uuid::new_v4()));
        let other = Person::Historical("3k_main_template_historical_cao_cao_hero_earth".into());
        let project = Config {
            founder_pending: true,
            officers: vec![officer.clone()],
            relationships: vec![Relationship {
                first: Person::Officer(0),
                tie: Tie::Friend,
                second: other,
            }],
            ..Config::default()
        };
        let draft = with_first_founder(&project, officer.clone(), Some(0))?;
        assert!(project.require_founder().is_err());
        assert_eq!(project.officers, [officer.clone()]);
        assert_eq!(project.relationships[0].first, Person::Officer(0));
        draft.require_founder()?;
        assert_eq!(draft.founder.library_id, officer.library_id);
        assert!(draft.officers.is_empty());
        assert_eq!(draft.relationships[0].first, Person::Founder);
        Ok(())
    }

    #[test]
    fn a_new_founder_can_fill_an_empty_seat_beside_a_full_court() -> Result<()> {
        let project = Config {
            founder_pending: true,
            officers: (0..crate::config::MAX_OFFICERS)
                .map(|_| founder_options::new_officer(None))
                .collect(),
            ..Config::default()
        };
        let draft = with_first_founder(&project, founder_options::new_officer(None), None)?;
        assert_eq!(project.officers, draft.officers);
        assert!(draft.founder.library_id.is_none());
        assert!(!draft.founder.art_set.is_empty());
        assert!(with_first_founder(&draft, founder_options::new_officer(None), None).is_err());
        Ok(())
    }
}
