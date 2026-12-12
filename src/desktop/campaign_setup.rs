use super::*;
use crate::config::{CharacterBuild, Officer};
use crate::relationships::{Person, display_key};
use gpui_component::button::ButtonVariants as _;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Campaign {
    Vanilla,
    Trom,
    Expanded,
}

impl Campaign {
    pub(super) fn of(project: &Config) -> Self {
        if project.expanded_compat {
            Self::Expanded
        } else if project.trom_compat {
            Self::Trom
        } else {
            Self::Vanilla
        }
    }

    pub(super) fn flags(self) -> (bool, bool) {
        (self == Self::Trom, self == Self::Expanded)
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Trom => "TROM",
            Self::Expanded => "190 Expanded",
        }
    }
}

pub(super) struct CampaignPreview {
    pub(super) target: Campaign,
    replacement: Option<String>,
}

struct RemovedItem {
    seat: Seat,
    slot: String,
    label: String,
}

#[derive(Default)]
struct Changes {
    removed: Vec<RemovedItem>,
    warnings: Vec<String>,
}

impl Changes {
    fn check_equipment(
        &mut self,
        seat: Seat,
        officer: &Officer,
        catalog: &CharacterCatalog,
        previous: Option<&EquipmentCatalog>,
    ) {
        for slot in incompatible_slots(officer, catalog) {
            let key = &officer.starting_ancillaries[&slot];
            let label = previous
                .and_then(|items| items.get(key))
                .or_else(|| catalog.equipment.as_ref().ok()?.get(key))
                .map_or_else(|| portraits::words(key), |item| item.title.clone());
            self.removed.push(RemovedItem { seat, slot, label });
        }
    }

    fn apply(self, project: &mut Config, target: Campaign, region: String) {
        (project.trom_compat, project.expanded_compat) = target.flags();
        if !project.expanded_compat {
            if project.variant == Variant::Tribe {
                project.variant = Variant::Sect;
                project.warlord = None;
            }
            if matches!(project.flag, Some(crate::flags::Flag::Expanded(_))) {
                project.flag = None;
            }
        }
        project.start_region = region;
        for item in self.removed {
            project
                .member_mut(item.seat)
                .starting_ancillaries
                .remove(&item.slot);
        }
    }
}

pub(super) fn incompatible_slots(
    character: &CharacterBuild,
    catalog: &CharacterCatalog,
) -> Vec<String> {
    let Ok(items) = &catalog.equipment else {
        return Vec::new();
    };
    let donor = catalog
        .historical
        .as_ref()
        .ok()
        .and_then(|h| h.donor(character));
    character
        .starting_ancillaries
        .iter()
        .filter(|(slot, key)| {
            !items.get(*key).is_some_and(|item| {
                item.slot == slot.as_str()
                    && (item.fits(character.element())
                        || donor.is_some_and(|d| d.permits_gear(key, item)))
            })
        })
        .map(|(slot, _)| slot.clone())
        .collect()
}

impl CampaignPreview {
    fn destination<'a>(&'a self, region: &'a str, sites: &[Settlement]) -> Option<&'a str> {
        std::iter::once(region)
            .chain(self.replacement.as_deref())
            .find(|key| sites.iter().any(|site| site.key == *key))
    }
}

fn has_historical_selections(project: &Config) -> bool {
    !project.historical_officers.is_empty()
        || project.relationships.iter().any(|r| {
            matches!(&r.first, Person::Historical(_)) || matches!(&r.second, Person::Historical(_))
        })
}

impl Editor {
    pub(super) fn sites_for(&self, campaign: Campaign) -> Result<&[Settlement], &str> {
        if campaign == Campaign::Expanded {
            Ok(&self
                .expanded_map
                .as_ref()
                .ok_or("Reading the 190 Expanded map…")?
                .as_ref()
                .map_err(String::as_str)?
                .map
                .sites)
        } else {
            Ok(&SETTLEMENTS)
        }
    }

    pub(super) fn catalog_for(&self, campaign: Campaign) -> Result<&CharacterCatalog, &str> {
        let data = self
            .library
            .as_ref()
            .ok_or("Choose your game folder to read campaign data.")?;
        let catalog = match campaign {
            Campaign::Vanilla => &data.catalog,
            Campaign::Trom => data
                .trom_catalog
                .as_ref()
                .ok_or("Install both TROM 5.2 Workshop packs to use this campaign.")?,
            Campaign::Expanded => {
                &self
                    .expanded_map
                    .as_ref()
                    .ok_or("Reading 190 Expanded character data…")?
                    .as_ref()
                    .map_err(String::as_str)?
                    .catalog
            }
        };
        catalog.as_ref().map_err(String::as_str)
    }

    pub(super) fn careers_for(&self, campaign: Campaign) -> Option<&Result<Vec<Career>, String>> {
        let library = self.library.as_ref()?;
        match campaign {
            Campaign::Vanilla => Some(&library.careers),
            Campaign::Trom => library.trom_careers.as_ref(),
            Campaign::Expanded => Some(&self.expanded_map.as_ref()?.as_ref().ok()?.careers),
        }
    }

    fn preview_campaign(&mut self, target: Campaign, cx: &mut Context<Self>) {
        self.campaign_preview = (target != Campaign::of(&self.config)).then_some(CampaignPreview {
            target,
            replacement: None,
        });
        if self.campaign_preview.is_some() {
            if target == Campaign::Expanded {
                self.load_expanded(cx);
            }
            if has_historical_selections(&self.config) {
                self.load_roster_for(target.flags(), cx);
            }
        }
        cx.notify();
    }

    fn campaign_changes(&self, target: Campaign) -> Result<Changes, &str> {
        let catalog = self.catalog_for(target)?;
        let mut changes = Changes::default();
        if target != Campaign::Expanded {
            if self.config.variant == Variant::Tribe {
                changes
                    .warnings
                    .push("The tribe will switch to Sect rules.".into());
            }
            if matches!(self.config.flag, Some(crate::flags::Flag::Expanded(_))) {
                changes
                    .warnings
                    .push("The Expanded flag will return to the default.".into());
            }
        }
        let members = (!self.config.founder_pending)
            .then_some((Seat::Founder, &self.config.founder))
            .into_iter()
            .chain(
                self.config
                    .officers
                    .iter()
                    .enumerate()
                    .map(|(i, o)| (Seat::Court(i), o)),
            );
        for (seat, officer) in members {
            self.check_campaign_officer(target, catalog, seat, officer, &mut changes)?;
        }
        if has_historical_selections(&self.config) {
            let roster = self
                .relationship_editor
                .rosters
                .get(&target.flags())
                .and_then(Option::as_ref)
                .ok_or("Reading historical characters…")?
                .as_ref()
                .map_err(String::as_str)?;
            for key in &self.config.historical_officers {
                if !roster.recruits.contains_key(key) {
                    changes.warnings.push(format!(
                        "{} · unavailable as a starting officer",
                        display_key(key)
                    ));
                }
            }
            if let Err(error) = roster.validate(
                &self.config,
                !self.config.founder.female,
                &self.config.relationships,
            ) {
                changes.warnings.push(format!("Relationships · {error}"));
            }
        }
        Ok(changes)
    }

    fn check_campaign_officer<'a>(
        &'a self,
        target: Campaign,
        catalog: &'a CharacterCatalog,
        seat: Seat,
        officer: &Officer,
        changes: &mut Changes,
    ) -> Result<(), &'a str> {
        let name = officer.name();
        let source = self.character_catalog().ok();
        let donor = if officer.historical_source.is_some() {
            catalog
                .historical
                .as_ref()
                .map_err(String::as_str)?
                .donor(officer)
        } else {
            None
        };
        if officer.historical_source.is_some() && donor.is_none() {
            changes
                .warnings
                .push(format!("{name} · historical loadout source unavailable"));
        }
        if !officer.starting_ancillaries.is_empty() {
            catalog.equipment.as_ref().map_err(String::as_str)?;
            changes.check_equipment(
                seat,
                officer,
                catalog,
                source.and_then(|c| c.equipment.as_ref().ok()),
            );
        }
        if let Some(key) = &officer.starting_career {
            let careers = self
                .careers_for(target)
                .ok_or("Waiting for career data…")?
                .as_ref()
                .map_err(String::as_str)?;
            if !careers.iter().any(|c| &c.key == key) {
                let title = self
                    .available_careers()
                    .and_then(|r| r.as_ref().ok())
                    .and_then(|rows| rows.iter().find(|c| &c.key == key))
                    .map_or(key, |c| &c.title);
                changes
                    .warnings
                    .push(format!("{name} · career unavailable · {title}"));
            }
        }
        if !officer.starting_traits.is_empty() {
            let traits = catalog.traits.as_ref().map_err(String::as_str)?;
            for key in &officer.starting_traits {
                match traits.iter().find(|t| &t.key == key) {
                    Some(t) => {
                        if let Some(reason) = t.selection_issue(
                            self.config.character_family(),
                            officer,
                            traits,
                            donor.map_or(&[][..], |d| d.traits()),
                        ) {
                            changes
                                .warnings
                                .push(format!("{name} · {} · {reason}", t.title));
                        }
                    }
                    None => {
                        let label = source
                            .and_then(|c| c.traits.as_ref().ok())
                            .and_then(|ts| ts.iter().find(|t| &t.key == key))
                            .map_or(key, |t| &t.title);
                        changes
                            .warnings
                            .push(format!("{name} · trait unavailable · {label}"));
                    }
                }
            }
        }
        for (&mode, tree) in &officer.skill_trees {
            let skills = catalog.skills.as_ref().map_err(String::as_str)?;
            if let Err(error) = skills.resolve(tree, mode, officer.starting_rank.unwrap_or(1)) {
                changes
                    .warnings
                    .push(format!("{name} · {} skill tree · {error}", mode.label()));
            }
        }
        Ok(())
    }

    fn apply_campaign(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &self.campaign_preview else {
            return;
        };
        let target = preview.target;
        let Ok(sites) = self.sites_for(target) else {
            return;
        };
        let Some(region) = preview
            .destination(&self.config.start_region, sites)
            .map(str::to_owned)
        else {
            return;
        };
        let Ok(changes) = self.campaign_changes(target) else {
            return;
        };
        changes.apply(&mut self.config, target, region);
        self.campaign_preview = None;
        self.city_filter = "All";
        self.zoom = 1.;
        self.map_drag = None;
        self.map_scroll.set_offset(point(px(0.), px(0.)));
        self.relationship_editor.clear_selection();
        self.clear_galleries();
        self.restore_portrait_source(cx);
        self.edited(cx);
    }

    pub(super) fn campaign_selector(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let active = Campaign::of(&self.config);
        panel()
            .py_2()
            .gap_2()
            .child(
                row_ui()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(self.heading("Campaign", 22.).flex_1())
                    .children([Campaign::Vanilla, Campaign::Trom, Campaign::Expanded].map(
                        |target| {
                            control(format!("campaign-{}", target.label()), target == active)
                                .child(target.label())
                                .on_click(
                                    cx.listener(move |s, _, _, cx| s.preview_campaign(target, cx)),
                                )
                                .on_key_down(cx.listener(
                                    move |s, event: &gpui::KeyDownEvent, _, cx| {
                                        if matches!(event.keystroke.key.as_str(), "enter" | "space")
                                        {
                                            s.preview_campaign(target, cx);
                                        }
                                    },
                                ))
                        },
                    )),
            )
            .when_some(self.campaign_preview.as_ref(), |p, preview| {
                p.child(self.campaign_impact(preview, window, cx))
            })
    }

    fn campaign_impact(
        &self,
        preview: &CampaignPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let target = preview.target;
        let mut section = col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                caption(format!(
                    "{} → {}",
                    Campaign::of(&self.config).label(),
                    target.label()
                ))
                .text_color(rgb(GOLD)),
            );
        let plan = self
            .sites_for(target)
            .and_then(|sites| Ok((sites, self.campaign_changes(target)?)));
        let mut can_apply = false;
        match plan {
            Err(error) => section = section.child(body(error.to_owned())),
            Ok((sites, changes)) => {
                let region = &self.config.start_region;
                let city_changes = !sites.iter().any(|site| &site.key == region);
                if city_changes {
                    let old = self
                        .starting_site()
                        .map_or(region.as_str(), |s| s.name.as_str());
                    section = section.child(body(format!(
                        "{old} is unavailable in {}. Choose a new starting settlement.",
                        target.label()
                    )));
                    let mut options = sites
                        .iter()
                        .map(|s| catalog::Choice {
                            key: s.key.clone(),
                            label: format!("{} · {}", s.name, s.owner_label()),
                            search: s.key.clone(),
                        })
                        .collect::<Vec<_>>();
                    options.sort_by(|a, b| a.label.cmp(&b.label).then(a.key.cmp(&b.key)));
                    section = section.child(catalog::choose(
                        window,
                        cx,
                        format!("replacement-{target:?}-{:?}", preview.replacement),
                        options,
                        preview.replacement.as_deref().unwrap_or(""),
                        "Choose a starting settlement",
                        move |s, key, cx| {
                            if let Some(p) =
                                s.campaign_preview.as_mut().filter(|p| p.target == target)
                            {
                                p.replacement = Some(key.into());
                                cx.notify();
                            }
                        },
                    ));
                }
                if !changes.removed.is_empty() {
                    section = section.child(caption("Equipment to unequip")).children(
                        changes.removed.iter().map(|item| {
                            body(format!(
                                "{} · {} · {}",
                                self.config.member(item.seat).name(),
                                portraits::words(&item.slot),
                                item.label
                            ))
                        }),
                    );
                }
                if !changes.warnings.is_empty() {
                    section = section
                        .child(caption("Kept in the project · review before export"))
                        .children(changes.warnings.into_iter().map(body));
                } else if !city_changes && changes.removed.is_empty() {
                    section = section.child(body(
                        "Your current settlement and equipment can stay in this campaign.",
                    ));
                }
                can_apply = preview.destination(region, sites).is_some();
            }
        }
        section.child(
            row_ui()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("apply-campaign")
                        .custom(super::primary_button(cx))
                        .label(format!("Use {}", target.label()))
                        .disabled(!can_apply)
                        .on_click(cx.listener(|s, _, _, cx| s.apply_campaign(cx))),
                )
                .child(
                    Button::new("cancel-campaign")
                        .custom(super::secondary_button(cx))
                        .label("Cancel")
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.campaign_preview = None;
                            cx.notify();
                        })),
                ),
        )
    }

    pub(super) fn playstyle_briefing(&self) -> Div {
        let mechanic = match self.config.variant {
            Variant::Sect => {
                "Endow chapters, collect donations, and fund a patron’s claim to the throne."
            }
            Variant::Cult => "Take timed raid contracts and expand your Bandit Network.",
            Variant::Tribe => "Build a mobile settlement in each army and pass it to an heir.",
            Variant::Warlord => self.config.warlord().map_or(
                "Choose a 190 CE warlord to inherit their faction mechanics.",
                |w| w.focus.as_str(),
            ),
        };
        col()
            .gap_1()
            .child(summary_line("Mechanic", mechanic.into()))
            .child(summary_line(
                "Victory",
                self.config.variant.objective().into(),
            ))
            .child(summary_line(
                "Territory",
                if self.config.sect_mode {
                    "One commandery. Taking land in another leaves your previous holdings in ruins."
                } else {
                    "Unlimited commanderies."
                }
                .into(),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_expanded_resets_only_expanded_rules_and_flags() {
        use crate::flags::{Design, Flag};
        let mut project: Config =
            serde_json::from_str(include_str!("../../configs/white_lotus.json")).unwrap();
        project.expanded_compat = true;
        project.variant = Variant::Tribe;
        project.warlord = Some(crate::config::TRIBES[0].faction.clone());
        project.flag = Some(Flag::Expanded("mod_faction_di".into()));
        Changes::default().apply(&mut project, Campaign::Vanilla, HEPU.into());
        assert_eq!(project.variant, Variant::Sect);
        assert!(project.flag.is_none() && project.warlord.is_none());
        project.flag = Some(Flag::Design(Design::Plum));
        Changes::default().apply(&mut project, Campaign::Trom, HEPU.into());
        assert_eq!(project.flag, Some(Flag::Design(Design::Plum)));
    }

    #[test]
    fn preview_requires_an_eligible_replacement_only_when_the_city_is_lost() {
        let mut preview = CampaignPreview {
            target: Campaign::Vanilla,
            replacement: None,
        };
        assert_eq!(preview.destination(HEPU, &SETTLEMENTS), Some(HEPU));
        let korean_city = "ironic_region_lelang_capital";
        assert_eq!(preview.destination(korean_city, &SETTLEMENTS), None);
        preview.replacement = Some(korean_city.into());
        assert_eq!(preview.destination(korean_city, &SETTLEMENTS), None);
        preview.replacement = Some(HEPU.into());
        assert_eq!(preview.destination(korean_city, &SETTLEMENTS), Some(HEPU));
        let original = SETTLEMENTS.iter().find(|s| s.key != HEPU).unwrap();
        assert_eq!(
            preview.destination(&original.key, &SETTLEMENTS),
            Some(original.key.as_str())
        );
    }

    #[test]
    fn preview_is_read_only_and_applying_it_only_changes_listed_slots_and_city() {
        let catalog = CharacterCatalog {
            attributes: Err(String::new()),
            skills: Err(String::new()),
            historical: Err(String::new()),
            traits: Ok(Vec::new()),
            equipment: Ok(EquipmentCatalog::new()),
            units: Err(String::new()),
        };
        let mut project = Config {
            expanded_compat: true,
            start_region: "ironic_region_lelang_capital".into(),
            ..Config::default()
        };
        project.officers.push(project.founder.clone());
        project
            .founder
            .starting_ancillaries
            .insert("follower".into(), "expanded_scholar".into());
        project.officers[0]
            .starting_ancillaries
            .insert("weapon".into(), "expanded_bow".into());
        project.officers[0].starting_career = Some("custom_career".into());
        let before = serde_json::to_value(&project).unwrap();
        let mut changes = Changes::default();
        changes.check_equipment(Seat::Founder, &project.founder, &catalog, None);
        changes.check_equipment(Seat::Court(0), &project.officers[0], &catalog, None);
        assert_eq!(serde_json::to_value(&project).unwrap(), before);
        assert_eq!(changes.removed.len(), 2);
        assert_eq!(
            (&changes.removed[0].seat, changes.removed[0].label.as_str()),
            (&Seat::Founder, "Expanded Scholar")
        );
        assert_eq!(changes.removed[1].seat, Seat::Court(0));
        changes.apply(&mut project, Campaign::Trom, HEPU.into());
        assert!(project.trom_compat && !project.expanded_compat);
        assert_eq!(project.start_region, HEPU);
        assert!(
            project.founder.starting_ancillaries.is_empty()
                && project.officers[0].starting_ancillaries.is_empty()
        );
        assert_eq!(
            project.officers[0].starting_career.as_deref(),
            Some("custom_career")
        );
    }

    #[test]
    #[ignore = "requires installed Three Kingdoms, TROM and 190 Expanded"]
    fn switching_installed_campaigns_exports_the_confirmed_city_and_loadout() -> Result<()> {
        let game = Game::open(&game::discover_game().context("Three Kingdoms installation")?)?;
        let workshop = game::workshop_packs();
        let output = tempfile::tempdir()?;
        let mut project: Config =
            serde_json::from_str(include_str!("../../configs/white_lotus.json"))?;
        let officer = Officer {
            forename: "Yue".into(),
            surname: "Lin".into(),
            ..project.founder.clone()
        };
        project.officers.push(officer);
        let korea = "ironic_region_lelang_capital";
        let [regions, characters] = expanded::packs(&workshop)?;
        let regions = game::open_pack(&regions)?;
        let characters = game::open_pack(&characters)?;
        let expanded_sites = expanded::catalog(&regions)?;
        assert!(expanded_sites.sites.iter().any(|site| site.key == korea));
        Changes::default().apply(&mut project, Campaign::Expanded, korea.into());
        assert!(export::build(&game, project.clone(), output.path(), |_| {})?.is_file());

        let expanded_items = game.equipment(Some([&regions, &characters]))?;
        let exclusive = "3k_mtu_ancillary_weapon_invincible";
        let title = &expanded_items[exclusive].title;
        let vanilla = CharacterCatalog::read(&game, None)?;
        assert!(!vanilla.equipment.as_ref().unwrap().contains_key(exclusive));
        for seat in [Seat::Founder, Seat::Court(0)] {
            project
                .member_mut(seat)
                .starting_ancillaries
                .insert("weapon".into(), exclusive.into());
        }
        let mut changes = Changes::default();
        for seat in [Seat::Founder, Seat::Court(0)] {
            changes.check_equipment(seat, project.member(seat), &vanilla, Some(&expanded_items));
        }
        assert_eq!(changes.removed.len(), 2);
        assert!(changes.removed.iter().all(|item| &item.label == title));
        let danshui = SETTLEMENTS.iter().find(|s| s.name == "Danshui").unwrap();
        let preview = CampaignPreview {
            target: Campaign::Vanilla,
            replacement: Some(danshui.key.clone()),
        };
        let destination = preview
            .destination(&project.start_region, &SETTLEMENTS)
            .unwrap()
            .to_owned();
        changes.apply(&mut project, preview.target, destination);
        assert_eq!(project.start_region, danshui.key);
        assert!(export::build(&game, project.clone(), output.path(), |_| {})?.is_file());
        let preview = CampaignPreview {
            target: Campaign::Trom,
            replacement: None,
        };
        let destination = preview
            .destination(&project.start_region, &SETTLEMENTS)
            .unwrap()
            .to_owned();
        Changes::default().apply(&mut project, preview.target, destination);
        assert_eq!(project.start_region, danshui.key);
        assert!(export::build(&game, project, output.path(), |_| {})?.is_file());
        Ok(())
    }
}
