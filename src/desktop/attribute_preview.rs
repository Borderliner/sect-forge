use super::*;
use crate::game::attributes::StartingAttributes;
use crate::portraits::words;
use crate::startpos::Mode;
use gpui::FontWeight;

/// Attribute colours in `Attribute::ALL` order, matching each attribute's class.
pub(super) const ATTRIBUTE_COLOURS: [u32; 5] = [
    CLASSES[2].3,
    CLASSES[3].3,
    CLASSES[0].3,
    CLASSES[1].3,
    CLASSES[4].3,
];

impl Editor {
    fn current_attributes(&self) -> Result<StartingAttributes, String> {
        match &self.officer_editor {
            Some(editor) => self.officer_attributes(&self.config.officers[editor.index]),
            None => self.attributes_for(
                self.character(),
                None,
                self.config.legendary_founder,
                &self.config.founder_attributes,
            ),
        }
    }

    /// Starting attributes of a starting officer, as the editor previews them.
    pub(super) fn officer_attributes(
        &self,
        officer: &crate::config::Officer,
    ) -> Result<StartingAttributes, String> {
        self.attributes_for(
            &officer.character,
            Some(officer.female),
            officer.legendary,
            &officer.attributes,
        )
    }

    fn attributes_for(
        &self,
        character: &crate::config::CharacterBuild,
        gender: Option<bool>,
        legendary: bool,
        overrides: &std::collections::BTreeMap<Attribute, u16>,
    ) -> Result<StartingAttributes, String> {
        let catalog = self.character_catalog()?;
        let stats = catalog.attributes.as_ref().map_err(String::as_str)?;
        let items = catalog.equipment.as_ref().map_err(String::as_str)?;
        stats
            .preview(
                character,
                gender,
                legendary,
                overrides,
                self.attribute_mode,
                items,
            )
            .map_err(|e| format!("{e:#}"))
    }

    pub(super) fn attribute_preview(&self, cx: &mut Context<Self>) -> Div {
        let panel = col()
            .flex_shrink_0()
            .px(px(PAGE_PAD))
            .py_2()
            .gap_1()
            .bg(rgb(INK))
            .border_t_1()
            .border_color(rgb(LINE));
        let preview = match self.current_attributes() {
            Ok(stats) => stats,
            Err(why) => return panel.child(body("Starting attributes")).child(caption(why)),
        };
        let details = self.attribute_breakdown;
        let unique_build = self
            .officer_editor
            .as_ref()
            .map_or(self.config.legendary_founder, |e| {
                self.config.officers[e.index].legendary
            });
        let below_legendary = unique_build && preview.total.iter().all(|&value| value < 100.);
        let heading = if preview.rolled_traits {
            "Known starting attributes"
        } else {
            "Starting attributes"
        };
        let modes = row_ui().gap_1().children(
            [(Mode::Romance, "Romance"), (Mode::Historical, "Records")].map(|(mode, label)| {
                control(format!("attributes-{label}"), self.attribute_mode == mode)
                    .h(ui_length(24.))
                    .px_2()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.attribute_mode = mode;
                        cx.notify();
                    }))
            }),
        );
        let colours = ATTRIBUTE_COLOURS;
        let mut panel = panel.child(
            row_ui()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(
                    row_ui()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(self.heading(heading, 18.))
                        .when(preview.rolled_traits, |r| {
                            r.child(caption("Campaign rolls the officer’s traits"))
                        })
                        .when(below_legendary, |r| {
                            r.child(caption("Preview below Legendary threshold (100)"))
                        }),
                )
                .child(
                    row_ui().gap_2().child(modes).child(
                        control("attribute-breakdown", details)
                            .h(ui_length(24.))
                            .px_2()
                            .child(if details {
                                "Hide breakdown"
                            } else {
                                "Show breakdown"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.attribute_breakdown = !this.attribute_breakdown;
                                cx.notify();
                            })),
                    ),
                ),
        );
        const LABEL_WIDTH: f32 = 94.;
        panel = panel.child(
            row_ui()
                .items_center()
                .gap_2()
                .when(details, |r| r.child(caption("Total").w(px(LABEL_WIDTH))))
                .children(Attribute::ALL.into_iter().enumerate().map(|(i, attr)| {
                    row_ui()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .flex_wrap()
                        .gap_1()
                        .child(caption(words(attr.db_key("romance"))).text_color(rgb(colours[i])))
                        .child(body(format!("{}", preview.total[i])).font_weight(FontWeight::BOLD))
                })),
        );
        if details {
            for (label, values) in preview.sources() {
                panel = panel.child(
                    row_ui()
                        .items_center()
                        .gap_2()
                        .child(caption(label).w(px(LABEL_WIDTH)))
                        .children(values.iter().map(|&v| {
                            caption(if label == "Base" {
                                v.to_string()
                            } else if v == 0. {
                                "—".into()
                            } else {
                                format!("{v:+}")
                            })
                            .flex_1()
                            .min_w_0()
                        })),
                );
            }
            if (0..5).any(|i| {
                preview.sources().iter().map(|(_, v)| v[i]).sum::<f64>() != preview.total[i]
            }) {
                panel = panel.child(caption("Totals include the campaign’s attribute limits."));
            }
        }
        panel
    }
}
