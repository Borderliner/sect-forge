//! Lazy rendering for long card lists. Only cards in or near the visible area render in
//! full; the rest are placeholders with their measured, or estimated, height so the
//! scroll position stays steady.

use std::{collections::HashMap, ops::Range};

use gpui::{App, Bounds, Context, Pixels, ScrollHandle, Window, point, px};

use super::Editor;

/// Cards that render in full before the list has been laid out.
const INITIAL: usize = 30;

pub(super) struct LazyCards {
    window: Range<usize>,
    /// Measured heights at `width`.
    heights: HashMap<String, f32>,
    width: f32,
}

impl Default for LazyCards {
    fn default() -> Self {
        Self {
            window: 0..INITIAL,
            heights: HashMap::new(),
            width: 0.,
        }
    }
}

impl LazyCards {
    /// Back to the top of a fresh list. Measurements stay valid.
    pub fn reset(&mut self) {
        self.window = 0..INITIAL;
    }

    pub fn shows(&self, index: usize) -> bool {
        self.window.contains(&index)
    }

    pub fn height(&self, key: &str) -> Option<f32> {
        self.heights.get(key).copied()
    }

    /// The last measured card width, if any.
    pub fn width(&self) -> Option<f32> {
        (self.width > 0.).then_some(self.width)
    }

    /// An `on_children_prepainted` callback that follows which cards are near the visible
    /// area and records the heights of cards that rendered in full. `keys` lists the
    /// cards in child order; `cards` picks this list's state out of the editor.
    /// `track`, which also brings the card at `selected` into view when a popup opens.
    pub fn track_revealing(
        &self,
        keys: Vec<String>,
        cards: fn(&mut Editor) -> &mut LazyCards,
        selected: Option<usize>,
        scroll: &ScrollHandle,
        passes: u8,
        cx: &mut Context<Editor>,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let reveal = reveal_selection(passes, selected, scroll.clone(), cx);
        let track = self.track(keys, cards, cx);
        move |bounds, window, cx| {
            reveal(&bounds, window, cx);
            track(bounds, window, cx);
        }
    }

    pub fn track(
        &self,
        keys: Vec<String>,
        cards: fn(&mut Editor) -> &mut LazyCards,
        cx: &mut Context<Editor>,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let editor = cx.weak_entity();
        let rendered = self.window.clone();
        let known_width = self.width;
        let missing: Vec<bool> = keys
            .iter()
            .map(|key| !self.heights.contains_key(key))
            .collect();
        move |bounds, window, cx| {
            // Children may include non-card rows after the cards, such as an empty notice.
            let count = bounds.len().min(keys.len());
            let viewport = window.content_mask().bounds;
            let reach = viewport.size.height;
            let near = |card: &Bounds<Pixels>| {
                card.bottom() >= viewport.top() - reach && card.top() <= viewport.bottom() + reach
            };
            let next = match bounds[..count].iter().position(near) {
                Some(first) => first..bounds[..count].iter().rposition(near).unwrap_or(first) + 1,
                None => rendered.clone(),
            };
            let width = bounds[..count]
                .first()
                .map_or(known_width, |card| f32::from(card.size.width));
            let resized = (width - known_width).abs() > 0.5;
            let measured: Vec<(String, f32)> = rendered
                .clone()
                .filter(|&index| index < count && (missing[index] || resized))
                .map(|index| (keys[index].clone(), f32::from(bounds[index].size.height)))
                .collect();
            if next == rendered && measured.is_empty() && !resized {
                return;
            }
            let editor = editor.clone();
            cx.defer(move |cx| {
                let _ = editor.update(cx, |editor, cx| {
                    let state = cards(editor);
                    if (width - state.width).abs() > 0.5 {
                        // A new card width reflows every card, so earlier heights are stale.
                        state.heights.clear();
                        state.width = width;
                    }
                    state.heights.extend(measured);
                    state.window = next;
                    cx.notify();
                });
            });
        }
    }
}

/// Frames a popup's list gets to bring the selected card into view once it opens. Cards
/// above it change height as they render in full, which moves it, so it aims again until
/// it stays put.
pub(super) const REVEAL_PASSES: u8 = 20;

/// Frames the card must stay in view before the reveal ends, since cards measured in the
/// frame that brought it into view can still push it out.
const REVEAL_SETTLE: u8 = 2;

/// Room left above a revealed card.
const REVEAL_MARGIN: f32 = 8.;

/// An `on_children_prepainted` step that scrolls the list so the card at `target` (the
/// selected one) is in full view, while the editor has reveal passes left. `passes` is the
/// count when the list rendered; each frame uses one. The reveal ends once the card has
/// stayed in view (or as close as the list can bring it) for a couple of frames, or when
/// it is not in the list.
pub(super) fn reveal_selection(
    passes: u8,
    target: Option<usize>,
    scroll: ScrollHandle,
    cx: &mut Context<Editor>,
) -> impl Fn(&[Bounds<Pixels>], &mut Window, &mut App) + 'static + use<> {
    let editor = cx.weak_entity();
    move |cards, window, cx| {
        if passes == 0 {
            return;
        }
        let viewport = window.content_mask().bounds;
        let offset = scroll.offset();
        let aim = target.and_then(|index| cards.get(index)).and_then(|card| {
            if card.top() >= viewport.top() && card.bottom() <= viewport.bottom() {
                return None;
            }
            let y = (offset.y - (card.top() - viewport.top() - px(REVEAL_MARGIN)))
                .clamp(-scroll.max_offset().height, px(0.));
            ((y - offset.y).abs() > px(0.5)).then(|| point(offset.x, y))
        });
        let editor = editor.clone();
        let scroll = scroll.clone();
        cx.defer(move |cx| {
            let _ = editor.update(cx, |editor, cx| {
                editor.reveal_passes = match (target, aim) {
                    (None, _) => 0,
                    (Some(_), Some(aim)) => {
                        scroll.set_offset(aim);
                        passes - 1
                    }
                    (Some(_), None) => passes.min(REVEAL_SETTLE) - 1,
                };
                cx.notify();
            });
        });
    }
}

/// Text lines needed for `text` in a card `width` pixels wide.
pub(super) fn lines(text: &str, width: f32, factor: f32) -> f32 {
    let per_line = (width / (7. * factor)).max(20.);
    (text.chars().count() as f32 / per_line).ceil().max(1.)
}
