//! Modular CSS-like extension methods for GPUI elements matching Carbon & Paper design tokens.

use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use gpui_kit::base::StyledExt;
use gpui_kit::component::Theme;
use gpui_kit::component::scroll::{Scrollable, ScrollableElement};
use gpui_kit::{Styled, px};

/// Extension trait providing reusable, disciplined desktop styling helpers.
pub trait CssExt: Styled + StyledExt + ScrollableElement + Sized {
    /// Standard flat hairline surface card.
    fn css_card(self, theme: &Theme) -> Self {
        self.rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
    }

    /// Standard card with compact desktop padding.
    fn css_card_padded(self, theme: &Theme) -> Self {
        self.css_card(theme).p_4()
    }

    /// Subtle inset surface for nested controls and readouts.
    fn css_card_subtle(self, theme: &Theme) -> Self {
        self.rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border.opacity(0.75))
            .bg(theme.background)
            .p_3()
    }

    /// Interactive list/card container with neutral selection highlight.
    fn css_card_interactive(self, theme: &Theme, selected: bool) -> Self {
        self.rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(if selected {
                theme.foreground.opacity(0.28)
            } else {
                theme.border
            })
            .bg(if selected {
                theme.muted
            } else {
                theme.secondary
            })
            .hover(|s| s.border_color(theme.foreground.opacity(0.22)))
    }

    /// Compact release column card.
    fn css_slot_card(self, theme: &Theme) -> Self {
        self.flex_1()
            .min_w(px(180.))
            .p_3()
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
            .gap_1p5()
    }

    /// Theme-calibrated modal sheet backdrop (`0.48` dark, `0.22` light).
    fn css_modal_backdrop(self, theme: &Theme) -> Self {
        self.absolute()
            .inset_0()
            .occlude()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .bg(modal_scrim_color(is_dark_theme(theme)))
            .flex()
            .items_center()
            .justify_center()
            .p_6()
    }

    /// Standard bounded modal dialog sheet (`680px` max width).
    fn css_modal_dialog(self, theme: &Theme) -> Self {
        self.w(px(680.))
            .max_w_full()
            .h(px(600.))
            .max_h_full()
            .occlude()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .rounded(px(metrics::RADIUS_MODAL))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .shadow_lg()
            .flex()
            .flex_col()
            .overflow_hidden()
    }

    /// Fixed-width master rail for split views.
    fn css_rail(self, theme: &Theme) -> Self {
        self.w(px(metrics::REPO_RAIL_W))
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
    }

    /// Right detail pane with a single scroll owner.
    fn css_detail_pane(self) -> Scrollable<Self> {
        self.flex_1()
            .min_w_0()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .overflow_y_scrollbar()
    }

    /// Standard top-level scrollable workspace container.
    fn css_page_scroll(self) -> Scrollable<Self> {
        self.flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .gap_4()
            .p_5()
            .pb_8()
            .overflow_y_scrollbar()
    }

    /// Compact primary pill.
    fn css_pill_primary(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .text_color(theme.foreground)
            .text_size(px(10.5))
            .font_medium()
    }

    /// Compact success status pill.
    fn css_pill_success(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(theme.success.opacity(0.26))
            .bg(theme.success.opacity(0.10))
            .text_color(theme.success)
            .text_size(px(10.5))
            .font_medium()
    }

    /// Compact warning/update status pill.
    fn css_pill_warning(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(theme.warning.opacity(0.28))
            .bg(theme.warning.opacity(0.11))
            .text_color(theme.warning)
            .text_size(px(10.5))
            .font_medium()
    }

    /// Compact danger/error status pill.
    fn css_pill_danger(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(theme.danger.opacity(0.28))
            .bg(theme.danger.opacity(0.10))
            .text_color(theme.danger)
            .text_size(px(10.5))
            .font_medium()
    }

    /// Compact neutral badge pill.
    fn css_pill_neutral(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.muted_foreground)
            .text_size(px(10.5))
            .font_medium()
    }

    /// Neutral hairline metadata chip (branch, format, language).
    fn css_chip(self, theme: &Theme) -> Self {
        self.px_2()
            .py_0p5()
            .rounded(px(metrics::RADIUS_CHIP))
            .border_1()
            .border_color(theme.border.opacity(0.8))
            .bg(theme.background)
            .text_color(theme.foreground.opacity(0.85))
            .text_size(px(11.))
            .font_medium()
            .flex_shrink_0()
    }

    /// Quiet uppercase section label (never loud primary blue).
    fn css_section_eyebrow(self, theme: &Theme) -> Self {
        self.text_size(px(10.))
            .font_semibold()
            .text_color(theme.muted_foreground)
    }

    /// Crisp desktop page heading (compact native scale).
    fn css_heading_title(self) -> Self {
        self.text_size(px(18.)).font_semibold()
    }

    /// Standard muted description text.
    fn css_body_muted(self, theme: &Theme) -> Self {
        self.text_size(px(12.)).text_color(theme.muted_foreground)
    }

    /// Interactive list row with neutral selection state.
    fn css_row_item(self, theme: &Theme, selected: bool) -> Self {
        self.p_2p5()
            .rounded(px(metrics::RADIUS_CONTROL))
            .border_1()
            .border_color(if selected {
                theme.foreground.opacity(0.22)
            } else {
                theme.border.opacity(0.6)
            })
            .bg(if selected {
                theme.muted
            } else {
                theme.secondary
            })
    }

    /// Centered empty state container.
    fn css_empty_state(self, theme: &Theme) -> Self {
        self.p_8()
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
    }

    /// Compact numeric stat value.
    fn css_stat_num(self) -> Self {
        self.text_size(px(20.)).font_semibold()
    }

    /// Horizontal label/value row inside grouped surfaces.
    fn css_prop_row(self, theme: &Theme) -> Self {
        self.flex()
            .items_center()
            .justify_between()
            .py_2()
            .border_b_1()
            .border_color(theme.border.opacity(0.7))
    }
}

impl<T: Styled + StyledExt + ScrollableElement + Sized> CssExt for T {}
