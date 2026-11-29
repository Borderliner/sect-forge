use std::{fs, path::Path};

use gpui::{Context, Div, Rems, prelude::*, px, rems};
use gpui_component::{
    Theme,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use serde::{Deserialize, Serialize};

use super::{CINNABAR, Editor, caption, col, folders};
use crate::config::app_dir;

// GPUI uses a 16-pixel rem at the default size. Express text and its supporting
// layout in rems so component menus, inputs and our own labels scale together.
pub(super) fn ui_length(default_pixels: f32) -> Rems {
    rems(default_pixels / 16.)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) enum TextSize {
    #[default]
    #[serde(rename = "100%")]
    Standard,
    #[serde(rename = "110%")]
    Medium,
    #[serde(rename = "125%")]
    Large,
    #[serde(rename = "150%")]
    Largest,
}

impl TextSize {
    const ALL: [Self; 4] = [Self::Standard, Self::Medium, Self::Large, Self::Largest];

    fn percent(self) -> u16 {
        match self {
            Self::Standard => 100,
            Self::Medium => 110,
            Self::Large => 125,
            Self::Largest => 150,
        }
    }

    pub(super) fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.
    }

    pub(super) fn apply(self, theme: &mut Theme) {
        theme.font_size = px(16. * self.factor());
    }

    pub(super) fn load(root: &Path) -> Self {
        fs::read(root.join("text-size.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn save(self, root: &Path) -> anyhow::Result<()> {
        fs::create_dir_all(root)?;
        folders::write_json(&root.join("text-size.json"), &self)
    }
}

impl Editor {
    fn set_text_size(&mut self, size: TextSize, cx: &mut Context<Self>) {
        self.text_size = size;
        size.apply(Theme::global_mut(cx));
        self.text_size_save_failed = size.save(&app_dir()).is_err();
        cx.refresh_windows();
        cx.notify();
    }

    pub(super) fn text_size_control(&self, cx: &Context<Self>) -> Div {
        let selected = self.text_size;
        let editor = cx.weak_entity();
        col()
            .gap_1()
            .child(
                Button::new("text-size")
                    .outline()
                    .label(format!("Text size · {}%", selected.percent()))
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for size in TextSize::ALL {
                            let editor = editor.clone();
                            let label = if size == TextSize::Standard {
                                "100% (default)".to_owned()
                            } else {
                                format!("{}%", size.percent())
                            };
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .checked(selected == size)
                                    .on_click(move |_, _, cx| {
                                        let _ = editor
                                            .update(cx, |this, cx| this.set_text_size(size, cx));
                                    }),
                            );
                        }
                        menu
                    }),
            )
            .when(self.text_size_save_failed, |pane| {
                pane.child(
                    caption("Couldn’t save text size. Select it again to retry.")
                        .text_color(gpui::rgb(CINNABAR)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_survives_restart_and_unsupported_preferences_use_default() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("SectForge");
        assert_eq!(TextSize::load(&root), TextSize::Standard);
        for size in TextSize::ALL {
            size.save(&root)?;
            assert_eq!(TextSize::load(&root), size);
        }
        fs::write(root.join("text-size.json"), b"999")?;
        assert_eq!(TextSize::load(&root), TextSize::Standard);
        Ok(())
    }
}
