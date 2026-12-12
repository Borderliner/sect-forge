use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use std::cell::RefCell;

use super::*;
use crate::flags::{self, Design, Flag, Source};

const PER_PAGE: usize = 24;

pub(super) struct Collection {
    pub(super) source: Source,
    pub(super) art: usize,
    pub(super) flags: Vec<Flag>,
}

pub(super) fn collections(
    game: &Pack,
    art: usize,
    artwork: &Artwork,
    workshop: &[PathBuf],
) -> Vec<Collection> {
    let mut list = Vec::new();
    for source in [Source::Reborn, Source::Alternative] {
        // An unavailable or damaged optional Workshop mod must not block opening the game.
        let Some(pack) = source
            .workshop(workshop)
            .and_then(|path| game::open_pack(path).ok())
        else {
            continue;
        };
        let flags = flags::catalog(&pack, source);
        if !flags.is_empty() {
            list.push(Collection {
                source,
                art: artwork.register(Arc::new(pack)),
                flags,
            });
        }
    }
    list.push(Collection {
        source: Source::Vanilla,
        art,
        flags: flags::catalog(game, Source::Vanilla),
    });
    list
}

#[derive(Default)]
pub(super) struct Picker {
    pub(super) open: bool,
    source: Option<Source>,
    crop: Option<Crop>,
    error: Option<String>,
    previews: RefCell<Previews>,
}

#[derive(Default)]
struct Previews {
    primary: String,
    secondary: String,
    images: Vec<(Flag, Arc<RenderImage>)>,
}

struct Crop {
    original: RgbaImage,
    // Side length of the square in original pixels. Fit can include transparent padding.
    side: f32,
    x: f32,
    y: f32,
    result: Result<Flag, String>,
}

impl Crop {
    fn read(path: &Path) -> Result<Self> {
        anyhow::ensure!(
            std::fs::metadata(path)?.len() <= 32 * 1024 * 1024,
            "Choose a PNG under 32 MB."
        );
        let original = flags::decode_png(&std::fs::read(path)?)?;
        let mut crop = Self {
            original,
            side: 0.,
            x: 0.,
            y: 0.,
            result: Err(String::new()),
        };
        crop.adjust("Fit");
        Ok(crop)
    }

    fn adjust(&mut self, command: &str) {
        let w = self.original.width() as f32;
        let h = self.original.height() as f32;
        let shift = self.side * 0.1;
        match command {
            "Fit" | "Fill" => {
                self.side = if command == "Fit" { w.max(h) } else { w.min(h) };
                self.x = w / 2.;
                self.y = h / 2.;
            }
            "+" => self.side = (self.side / 1.25).max((w.min(h) / 5.).max(1.)),
            "−" => self.side = (self.side * 1.25).min(w.max(h)),
            "←" => self.x -= shift,
            "→" => self.x += shift,
            "↑" => self.y -= shift,
            "↓" => self.y += shift,
            _ => return,
        }
        let side = self.side.round().max(1.);
        let offset = |center: &mut f32, extent: f32| {
            let margin = side.min(extent) / 2.;
            *center = center.clamp(margin, extent - margin);
            (*center - side / 2.).round().max(0.) as u32
        };
        let x = offset(&mut self.x, w);
        let y = offset(&mut self.y, h);
        let region =
            imageops::crop_imm(&self.original, x, y, w.min(side) as u32, h.min(side) as u32);
        let scale = |length: f32| (512. * length.min(side) / side).round().max(1.) as u32;
        let (width, height) = (scale(w), scale(h));
        let image = imageops::resize(&*region, width, height, FilterType::Lanczos3);
        let mut square = RgbaImage::new(512, 512);
        imageops::overlay(
            &mut square,
            &image,
            ((512 - width) / 2).into(),
            ((512 - height) / 2).into(),
        );
        self.result = flags::custom_png(&square).map_err(|e| e.to_string());
    }
}

impl Editor {
    fn flag_collections(&self) -> impl Iterator<Item = &Collection> {
        self.library
            .iter()
            .flat_map(|library| library.flags.iter())
            .chain(
                self.expanded_map
                    .as_ref()
                    .and_then(|map| map.as_ref().ok())
                    .filter(|_| self.config.expanded_compat)
                    .map(|map| &map.flags),
            )
    }

    fn flag_image(&self, flag: &Flag) -> AnyElement {
        if let Some((source, folder)) = flag.source() {
            let art = self
                .flag_collections()
                .find(|pack| pack.source == source)
                .filter(|pack| pack.flags.contains(flag))
                .map(|pack| asset(pack.art, &format!("ui/flags/{folder}/mon_256.png")));
            return picture(
                art,
                if self.loading || self.expanded_loading {
                    "…"
                } else {
                    "Missing"
                },
                ObjectFit::Contain,
            );
        }
        let mut cache = self.flag_picker.previews.borrow_mut();
        if cache.primary != self.config.primary_colour
            || cache.secondary != self.config.secondary_colour
        {
            cache.primary.clone_from(&self.config.primary_colour);
            cache.secondary.clone_from(&self.config.secondary_colour);
            cache.images.clear();
        }
        let image = if let Some((_, image)) = cache.images.iter().find(|(f, _)| f == flag) {
            image.clone()
        } else {
            let Ok(pixels) = flags::preview(flag, &self.config) else {
                return caption("Invalid PNG").into_any_element();
            };
            let image = map_portraits::render(pixels);
            if matches!(flag, Flag::Custom(_)) {
                cache.images.retain(|(f, _)| !matches!(f, Flag::Custom(_)));
            }
            cache.images.push((flag.clone(), image.clone()));
            image
        };
        img(image)
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    }

    pub(super) fn flag_field(&self, cx: &mut Context<Self>) -> Div {
        let default;
        let flag = match &self.config.flag {
            Some(flag) => flag,
            None => {
                default = Flag::automatic(&self.config)
                    .unwrap_or_else(|| Flag::Vanilla("3k_main_faction_zhai_rong".into()));
                &default
            }
        };
        let label = match flag {
            _ if self.config.flag.is_none() => "Automatic",
            Flag::Design(_) => "Preset",
            Flag::Custom(_) => "Saved in project",
            _ => flag.source().unwrap().0.label(),
        };
        row_ui()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(div().size(px(64.)).child(self.flag_image(flag)))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(caption(format!("Faction flag · {label}")))
                    .child(body(flag.name()).truncate()),
            )
            .child(
                control("choose-flag", false)
                    .child("Choose flag")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.flag_picker.open = true;
                        this.flag_picker.source = match &this.config.flag {
                            Some(flag) => flag.source().map(|(s, _)| s),
                            None if this.config.variant == Variant::Tribe => Some(Source::Expanded),
                            None => this.flag_collections().next().map(|pack| pack.source),
                        };
                        this.clear_search(window, cx);
                        cx.notify();
                    })),
            )
            .when(self.config.flag.is_some(), |row| {
                row.child(
                    control("reset-flag", false)
                        .child("Reset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.flag = None;
                            this.edited(cx);
                        })),
                )
            })
    }

    fn finish_flag(&mut self, choice: Option<Flag>, window: &mut Window, cx: &mut Context<Self>) {
        self.flag_picker.open = false;
        self.flag_picker.crop = None;
        self.flag_picker.error = None;
        self.clear_search(window, cx);
        if let Some(flag) = choice {
            self.config.flag = Some(flag);
            self.edited(cx);
        }
        cx.notify();
    }

    fn import_flag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = folders::dialog(window, "Import a flag", self.project_folder.as_deref())
            .add_filter("PNG", &["png"])
            .pick_file();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |entity, cx| {
            let Some(file) = choice.await else { return };
            let path = file.path().to_owned();
            let result = executor.spawn(async move { Crop::read(&path) }).await;
            entity
                .update(cx, |editor, cx| {
                    if !editor.flag_picker.open {
                        return;
                    }
                    editor.flag_picker.error = None;
                    match result {
                        Ok(crop) => editor.flag_picker.crop = Some(crop),
                        Err(error) => editor.flag_picker.error = Some(format!("{error:#}")),
                    }
                    editor.workspace_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn crop_panel(&self, crop: &Crop, cx: &mut Context<Self>) -> Div {
        panel()
            .gap_2()
            .items_center()
            .child(self.heading("Frame your emblem", 24.))
            .child(body(
                "Transparent areas show the primary colour. The border uses the secondary colour.",
            ))
            .child(div().size(px(240.)).child(match &crop.result {
                Ok(flag) => self.flag_image(flag),
                Err(message) => body(message.clone()).into_any_element(),
            }))
            .child(row_ui().flex_wrap().gap_1().children(
                ["Fit", "Fill", "−", "+", "←", "→", "↑", "↓"].map(|command| {
                    control(format!("crop-{command}"), false)
                        .child(command)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(crop) = &mut this.flag_picker.crop {
                                crop.adjust(command);
                            }
                            cx.notify();
                        }))
                }),
            ))
            .child(
                row_ui()
                    .gap_2()
                    .child(
                        control("crop-back", false)
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.flag_picker.crop = None;
                                this.flag_picker.error = None;
                                cx.notify();
                            })),
                    )
                    .when(crop.result.is_ok(), |row| {
                        row.child(control("crop-use", true).child("Use flag").on_click(
                            cx.listener(|this, _, window, cx| {
                                let flag = this
                                    .flag_picker
                                    .crop
                                    .take()
                                    .and_then(|crop| crop.result.ok());
                                this.finish_flag(flag, window, cx);
                            }),
                        ))
                    }),
            )
    }

    pub(super) fn flag_gallery(&self, cx: &mut Context<Self>) -> AnyElement {
        let picker = &self.flag_picker;
        let mut page =
            col()
                .gap_2()
                .child(
                    row_ui()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(control("flag-back", false).child("← Identity").on_click(
                            cx.listener(|this, _, window, cx| this.finish_flag(None, window, cx)),
                        ))
                        .child(self.heading("Faction flag", 30.))
                        .child(div().flex_1())
                        .child(control("import-flag", true).child("Import PNG").on_click(
                            cx.listener(|this, _, window, cx| this.import_flag(window, cx)),
                        )),
                )
                .when_some(picker.error.as_ref(), |page, msg| {
                    page.child(body(msg.clone()).text_color(rgb(GOLD)))
                });
        if let Some(crop) = &picker.crop {
            return page.child(self.crop_panel(crop, cx)).into_any_element();
        }
        let query = self.query(cx);
        let presets = Design::ALL.map(Flag::Design);
        let flags = match picker.source {
            None => presets.as_slice(),
            Some(source) => self
                .flag_collections()
                .find(|pack| pack.source == source)
                .map_or(&[][..], |pack| pack.flags.as_slice()),
        };
        let matching = flags
            .iter()
            .filter(|flag| {
                query.is_empty()
                    || flag.name().to_lowercase().contains(&query)
                    || flag
                        .source()
                        .is_some_and(|(_, key)| key.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        let pages = matching.len().div_ceil(PER_PAGE).max(1);
        let index = self.results_page.min(pages - 1);
        let tabs = self
            .flag_collections()
            .map(|pack| Some(pack.source))
            .chain([None]);
        let sources = tabs.map(|source| {
            let label = source.map_or("Presets", Source::label);
            control(format!("flags-{label}"), source == picker.source)
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.flag_picker.source = source;
                    this.flag_picker.error = None;
                    this.clear_search(window, cx);
                    cx.notify();
                }))
        });
        let description = if picker.source.is_none() {
            "These designs follow your faction colours."
        } else {
            "Choose a flag for the campaign and battlefield. Installed artwork keeps its original colours."
        };
        let navigation = row_ui()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(self.search_box()))
            .child(caption(format!(
                "{} flags · {}/{}",
                matching.len(),
                index + 1,
                pages
            )))
            .when(index > 0, |row| {
                row.child(
                    control("flags-prev", false)
                        .child("Previous")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_results_page(index - 1);
                            cx.notify();
                        })),
                )
            })
            .when(index + 1 < pages, |row| {
                row.child(
                    control("flags-next", false)
                        .child("Next")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_results_page(index + 1);
                            cx.notify();
                        })),
                )
            });
        page = page
            .child(
                row_ui()
                    .items_center()
                    .flex_wrap()
                    .gap_1()
                    .children(sources),
            )
            .child(caption(description))
            .child(navigation);
        if matching.is_empty() {
            return page
                .child(body(if flags.is_empty() {
                    "This flag collection is unavailable. Choose another source or import a PNG."
                } else {
                    "No flags match this search."
                }))
                .into_any_element();
        }
        let automatic = Flag::automatic(&self.config);
        let active = self.config.flag.as_ref().or(automatic.as_ref());
        page.child(
            row_ui().gap_2().flex_wrap().children(
                matching
                    .into_iter()
                    .skip(index * PER_PAGE)
                    .take(PER_PAGE)
                    .enumerate()
                    .map(|(i, flag)| {
                        let choice = flag.clone();
                        control(format!("flag-{i}"), Some(flag) == active)
                            .w(ui_length(132.))
                            .h_auto()
                            .p_1()
                            .flex_col()
                            .gap_0()
                            .child(div().size(ui_length(86.)).child(self.flag_image(flag)))
                            .child(caption(flag.name()).truncate().w_full().text_center())
                            .on_key_down(cx.listener({
                                let choice = choice.clone();
                                move |this, event: &gpui::KeyDownEvent, window, cx| {
                                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                        this.finish_flag(Some(choice.clone()), window, cx);
                                    }
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.finish_flag(Some(choice.clone()), window, cx)
                            }))
                    }),
            ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_fits_fills_and_keeps_pan_inside_a_wide_image() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("emblem.png");
        RgbaImage::from_fn(160, 80, |x, _| image::Rgba([x as u8, 0, 180, 255])).save(&path)?;
        let mut crop = Crop::read(&path)?;
        let fit = crop.result.clone().unwrap();
        crop.adjust("Fill");
        assert_ne!(crop.result.as_ref().unwrap(), &fit);
        let center = crop.result.clone().unwrap();
        crop.adjust("←");
        assert_ne!(crop.result.as_ref().unwrap(), &center);
        crop.adjust("→");
        assert_eq!(crop.result.as_ref().unwrap(), &center);
        crop.adjust("+");
        assert_ne!(crop.result.as_ref().unwrap(), &center);
        crop.adjust("Fit");
        assert_eq!(crop.result.as_ref().unwrap(), &fit);
        Ok(())
    }
}
