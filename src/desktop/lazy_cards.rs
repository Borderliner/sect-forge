//! Lazy rendering for long card lists. Only cards in or near the visible area render in
//! full; the rest are placeholders with their measured, or estimated, height so the
//! scroll position stays steady.

use std::{collections::HashMap, ops::Range};

use gpui::{App, Bounds, Context, Pixels, Window};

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
    pub fn track(
        &self,
        keys: Vec<String>,
        cards: fn(&mut Editor) -> &mut LazyCards,
        cx: &mut Context<Editor>,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let editor = cx.weak_entity();
        let rendered = self.window.clone();
        let known_width = self.width;
        let missing: Vec<bool> = keys.iter().map(|key| !self.heights.contains_key(key)).collect();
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

/// Text lines needed for `text` in a card `width` pixels wide.
pub(super) fn lines(text: &str, width: f32, factor: f32) -> f32 {
    let per_line = (width / (7. * factor)).max(20.);
    (text.chars().count() as f32 / per_line).ceil().max(1.)
}
