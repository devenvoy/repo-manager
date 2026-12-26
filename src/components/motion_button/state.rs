//! Click debounce and visual interaction state for [`super::Button`].

use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct VisualState {
    pub(super) hovered: bool,
    pub(super) pressed: bool,
    pub(super) hover_seq: u64,
    pub(super) presses: u64,
    last_click: Option<Instant>,
}

impl VisualState {
    /// Clears pressed state and accepts the click only if the debounce window has elapsed.
    pub(super) fn try_accept_click(&mut self, now: Instant, debounce: Duration) -> bool {
        self.pressed = false;
        if !debounce.is_zero()
            && let Some(last) = self.last_click
            && now.duration_since(last) < debounce
        {
            return false;
        }
        self.last_click = Some(now);
        self.presses = self.presses.wrapping_add(1);
        true
    }
}
