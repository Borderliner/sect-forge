use std::ops::Range;

use super::{Editor, caption, col, matches_text};
use crate::game::TraitCategory;
use gpui::{AnyElement, Context, Div, SharedString, Window, prelude::*};
use gpui_component::{
    IndexPath, Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
};

pub(super) fn filter_menu<T: Copy + Eq + 'static, L: Into<SharedString>>(
    title: &'static str,
    choices: Vec<(T, L)>,
    selected: T,
    select: fn(&mut Editor, T),
    cx: &Context<Editor>,
) -> Div {
    let choices: Vec<(T, SharedString)> = choices
        .into_iter()
        .map(|(value, label)| (value, label.into()))
        .collect();
    let current = choices
        .iter()
        .find(|(value, _)| *value == selected)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    let editor = cx.weak_entity();
    col().gap_1().child(caption(title)).child(
        Button::new(title)
            .small()
            .outline()
            .label(current)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (value, label) in &choices {
                    let (value, label) = (*value, label.clone());
                    let editor = editor.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(value == selected)
                            .on_click(move |_, _, cx| {
                                let _ = editor.update(cx, |this, cx| {
                                    select(this, value);
                                    this.set_results_page(0);
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu.scrollable(true)
            }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CatalogView {
    List,
    Grid,
}

impl CatalogView {
    pub const ALL: [(Self, &'static str); 2] = [(Self::List, "List"), (Self::Grid, "Grid")];
}

pub(super) const TRAIT_CATEGORIES: [(TraitCategory, &str, u32); 7] = [
    (TraitCategory::Resolve, "Resolve", 0x85aa78),
    (TraitCategory::Cunning, "Cunning", 0x7aaac4),
    (TraitCategory::Instinct, "Instinct", 0xd58173),
    (TraitCategory::Authority, "Authority", 0xd6ad65),
    (TraitCategory::Expertise, "Expertise", 0xb19dc8),
    (TraitCategory::Good, "Good", super::JADE),
    (TraitCategory::Bad, "Bad", super::CINNABAR),
];

pub(super) const RARITIES: [(&str, &str, u32); 4] = [
    ("common", "Common", super::MUTED),
    ("refined", "Refined", 0xcd9e79),
    ("exceptional", "Exceptional", 0xaac3d1),
    ("unique", "Unique", super::GOLD),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Catalog {
    Portraits,
    Traits,
    Careers,
    Skills,
    Equipment,
    Units,
    Workshop,
    Characters,
}

impl Catalog {
    pub fn label(self) -> &'static str {
        match self {
            Self::Portraits => "portraits",
            Self::Traits => "traits",
            Self::Careers => "careers",
            Self::Skills => "skills",
            Self::Equipment => "items",
            Self::Units => "units",
            Self::Workshop => "packs",
            Self::Characters => "characters",
        }
    }

    /// Results per page. Portraits, traits, careers and equipment scroll as one list.
    pub fn page_size(self, _view: CatalogView) -> usize {
        match self {
            Self::Portraits | Self::Traits | Self::Careers | Self::Skills | Self::Equipment => {
                usize::MAX
            }
            Self::Units => 60,
            Self::Workshop | Self::Characters => 40,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct CatalogPage {
    pub index: usize,
    pub pages: usize,
    size: usize,
    length: usize,
}

impl CatalogPage {
    pub fn new(index: usize, size: usize, length: usize) -> Self {
        let pages = length.div_ceil(size);
        let index = index.min(pages.saturating_sub(1));
        Self {
            index,
            pages,
            size,
            length,
        }
    }

    pub fn range(self) -> Range<usize> {
        self.index * self.size..((self.index + 1) * self.size).min(self.length)
    }

    pub fn summary(self, label: &str) -> String {
        let range = self.range();
        if range.is_empty() {
            return format!("0 {label}");
        }
        if self.pages <= 1 {
            let label = if self.length == 1 {
                label.strip_suffix('s').unwrap_or(label)
            } else {
                label
            };
            return format!("{} {label}", self.length);
        }
        format!(
            "{}–{} of {} {label}",
            range.start + 1,
            range.end,
            self.length
        )
    }

    // Keep the first and last page and a compact group around the current page.
    // A single missing page gets its own button instead of an ellipsis.
    pub fn buttons(self) -> Vec<Option<usize>> {
        if self.pages <= 7 {
            return (0..self.pages).map(Some).collect();
        }
        let start = self.index.saturating_sub(1).clamp(1, self.pages - 4);
        let end = start + 3;
        let mut buttons = vec![Some(0)];
        match start {
            1 => {}
            2 => buttons.push(Some(1)),
            _ => buttons.push(None),
        }
        buttons.extend((start..end).map(Some));
        match self.pages - end {
            1 => {}
            2 => buttons.push(Some(end)),
            _ => buttons.push(None),
        }
        buttons.push(Some(self.pages - 1));
        buttons
    }
}

#[cfg(test)]
mod tests {
    use super::{Catalog, CatalogPage, CatalogView};

    #[test]
    fn page_sizes_follow_the_results_layout() {
        for view in [CatalogView::List, CatalogView::Grid] {
            for catalog in [
                Catalog::Portraits,
                Catalog::Traits,
                Catalog::Careers,
                Catalog::Equipment,
            ] {
                let page = CatalogPage::new(3, catalog.page_size(view), 1375);
                assert_eq!(page.range(), 0..1375);
                assert_eq!(
                    page.summary(catalog.label()),
                    format!("1375 {}", catalog.label())
                );
            }
            for catalog in [Catalog::Workshop, Catalog::Characters] {
                assert_eq!(catalog.page_size(view), 40);
                assert_eq!(CatalogPage::new(1, 40, 122).range(), 40..80);
            }
        }
    }

    #[test]
    fn filtered_results_clamp_to_a_valid_page() {
        let empty = CatalogPage::new(7, 12, 0);
        assert_eq!(empty.range(), 0..0);
        let final_page = CatalogPage::new(8, 12, 26);
        assert_eq!(final_page.range(), 24..26);
        assert_eq!(final_page.buttons(), vec![Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn large_catalogs_keep_current_and_endpoint_page_buttons() {
        for index in 0..100 {
            let buttons = CatalogPage::new(index, 10, 1000).buttons();
            assert_eq!(buttons.first(), Some(&Some(0)));
            assert_eq!(buttons.last(), Some(&Some(99)));
            assert!(buttons.contains(&Some(index)));
            assert!(buttons.len() <= 7);
        }
    }
}

#[derive(Clone)]
pub(super) struct Choice {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) search: String,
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

pub(super) fn choose(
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
