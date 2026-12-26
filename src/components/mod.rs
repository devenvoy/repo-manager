//! UI shell components.

pub mod avatar;
pub mod badge;
pub mod card;
pub mod header;
pub mod icons;
pub mod motion_button;
pub mod provider_icon;
pub mod segmented;
pub mod sidebar;

pub use avatar::{
    app_badge, repo_avatar, repo_avatar_default, repo_icon, source_avatar, source_initials_circle,
};
pub use badge::{
    PillVariant, branch_chip, language_chip, status_pill, version_pill, visibility_chip,
};
pub use card::{property_row, section_header, summary_stat_card};
pub use header::render_header;
pub use segmented::{segment_item, segmented_track};
pub use sidebar::render_sidebar;

use gpui_kit::component::button::ButtonVariants as _;
use motion_button::Button;

pub fn toggle_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    active: bool,
) -> Button {
    let btn = Button::new(id).label(label);
    if active { btn.primary() } else { btn.ghost() }
}
