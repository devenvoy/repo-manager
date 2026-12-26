//! Two-column App Store detail view matching `docs/redesign-app.html`.

use super::cards::{action_label, activity_indicator};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::controllers::store_controller::StoreActivity;
use crate::store_catalog::StoreApp;
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, black, div, img, px, white,
};
use release_desk_core::app_catalog::AppActionState;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_detail<
    T: 'static,
    FAction: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FRelease: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FBack: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FPreview: Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
>(
    item: &StoreApp,
    selected_release: Option<&str>,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
    cx: &Context<T>,
    on_action: FAction,
    on_release: FRelease,
    on_back: FBack,
    on_preview: FPreview,
) -> impl IntoElement {
    let key = item.key.clone();
    let is_dark = is_dark_theme(cx.theme());
    let divider_color = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let release = selected_release
        .and_then(|tag| item.releases.iter().find(|r| r.tag == tag))
        .or_else(|| item.platform_release())
        .or_else(|| item.latest());
    let active_tag = release.map_or("—", |r| r.tag.as_str());
    let size_label = item
        .platform_asset()
        .and_then(|a| a.size)
        .map(format_size)
        .unwrap_or_else(|| "—".to_string());

    let cta_label = activity.map_or_else(
        || match action_label(item, state) {
            "Install" => format!("Install {active_tag}"),
            "Update" => format!("Update to {active_tag}"),
            other => other.to_string(),
        },
        StoreActivity::label,
    );
    let cta_disabled =
        activity.is_some() || matches!(action_label(item, state), "Unavailable" | "Checking…");

    // Left 260px metadata & action rail
    let left_rail = div()
        .w(px(260.))
        .flex_shrink_0()
        .h_full()
        .border_r_1()
        .border_color(divider_color)
        .bg(cx.theme().secondary)
        .p(px(18.))
        .flex()
        .flex_col()
        .gap_3p5()
        .overflow_y_scrollbar()
        .child(
            div().flex().items_start().child(
                Button::new("back-to-store")
                    .label("← App Store")
                    .ghost()
                    .on_click(cx.listener(move |this, _, _, cx| on_back(this, cx))),
            ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(repo_icon_with_provider(
                    &item.display_name(),
                    56.,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(item.display_name()),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(item.display_category()),
                        ),
                ),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(cx.theme().foreground.opacity(0.80))
                .child(item.description.clone()),
        )
        .child(
            div().flex().flex_col().gap_1p5().child(
                Button::new("store-detail-action")
                    .label(cta_label)
                    .primary()
                    .disabled(cta_disabled)
                    .on_click(cx.listener(move |this, _, _, cx| on_action(key.clone(), this, cx))),
            ),
        )
        .child(activity_indicator(activity, cx))
        .child(
            div()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(kv_row("Project", &item.project_name, divider_color, cx))
                .child(kv_row("Version", active_tag, divider_color, cx))
                .child(kv_row("Size", &size_label, divider_color, cx))
                .child(kv_row_last("Provider", &item.provider, cx)),
        );

    // Segmented version switcher (shows up to 5 recent releases cleanly; scrolls if many)
    let mut version_track = segmented_track(cx);
    for entry in item.releases.iter().take(5) {
        let tag = entry.tag.clone();
        let active = release.is_some_and(|sel| sel.tag == tag);
        version_track = version_track.child(segment_item(
            format!("release-{tag}"),
            tag.clone(),
            active,
            cx,
            cx.listener(move |this, _, _, cx| on_release(tag.clone(), this, cx)),
        ));
    }

    // Preview gallery strip (16:10 framed shots)
    let preview_section = if item.images.is_empty() {
        div().into_any_element()
    } else {
        let mut grid = div().flex().flex_wrap().gap(px(10.));
        for (index, path) in item.images.iter().take(6).enumerate() {
            grid = grid.child(
                div()
                    .id(format!("store-preview-{index}"))
                    .cursor_pointer()
                    .w(px(228.))
                    .h(px(142.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .overflow_hidden()
                    .hover(|s| s.border_color(cx.theme().foreground.opacity(0.28)))
                    .on_click(cx.listener(move |this, _, _, cx| on_preview(index, this, cx)))
                    .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain)),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(12.))
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child("Previews"),
            )
            .child(grid)
            .into_any_element()
    };

    // Release notes panel
    let mut notes_card = div()
        .w_full()
        .p_4()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .flex()
        .flex_col()
        .gap_2p5();

    if let Some(rel) = release {
        notes_card = notes_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(format!("What's new in {}", rel.tag)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            rel.published_at
                                .as_deref()
                                .map(format_date)
                                .unwrap_or_default(),
                        ),
                ),
        );
        let lines = note_lines(&rel.notes);
        if lines.is_empty() {
            notes_card = notes_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(cx.theme().muted_foreground)
                    .child("No release notes provided."),
            );
        } else {
            let mut list = div().flex().flex_col().gap_1p5();
            for line in lines {
                list = list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .text_size(px(12.5))
                        .line_height(px(18.))
                        .text_color(cx.theme().foreground.opacity(0.84))
                        .child(
                            div()
                                .mt(px(7.))
                                .w(px(4.))
                                .h(px(4.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(cx.theme().muted_foreground),
                        )
                        .child(div().flex_1().min_w_0().child(line)),
                );
            }
            notes_card = notes_card.child(list);
        }
    }

    let right_pane = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scrollbar()
        .px(px(22.))
        .py(px(18.))
        .pb_10()
        .child(
            div()
                .w_full()
                .max_w(px(720.))
                .flex()
                .flex_col()
                .gap_4()
                .child(preview_section)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Release Notes"),
                        )
                        .child(version_track),
                )
                .child(notes_card),
        );

    div()
        .flex()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(left_rail)
        .child(right_pane)
}

fn kv_row<T: 'static>(
    label: &str,
    value: &str,
    border: gpui_kit::Hsla,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().foreground)
                .truncate()
                .child(value.to_string()),
        )
}

fn kv_row_last<T: 'static>(label: &str, value: &str, cx: &Context<T>) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().foreground)
                .truncate()
                .child(value.to_string()),
        )
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{} MB", bytes / 1_000_000)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn format_date(value: &str) -> String {
    let mut parts = value.get(..10).unwrap_or(value).split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return value.to_string();
    };
    let month = match month {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        "12" => "Dec",
        _ => return value.to_string(),
    };
    format!("{month} {}, {year}", day.trim_start_matches('0'))
}

pub(super) fn note_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .filter_map(|line| {
            let cleaned = line
                .trim()
                .trim_start_matches('#')
                .trim()
                .trim_start_matches(['*', '-', '•'])
                .trim()
                .replace("**", "");
            let cleaned = cleaned
                .split(" in https://")
                .next()
                .unwrap_or(&cleaned)
                .trim();
            let lower = cleaned.to_ascii_lowercase();
            if cleaned.is_empty()
                || cleaned.starts_with("https://")
                || lower.starts_with("full changelog")
                || lower == "what's changed"
                || lower.starts_with("community batch")
                || lower.contains(" test")
                || lower.contains("runtime limit")
                || ["ci:", "chore:", "build:", "test:", "docs:", "refactor:"]
                    .iter()
                    .any(|prefix| lower.starts_with(prefix))
            {
                None
            } else {
                let cleaned = cleaned.split(" by @").next().unwrap_or(cleaned).trim();
                let cleaned = cleaned
                    .trim_end_matches(|ch: char| ch.is_whitespace() || ch == '.')
                    .trim();
                let cleaned = cleaned.rsplit_once(" (#").map_or(cleaned, |(text, _)| text);
                let cleaned = cleaned
                    .split_once(": ")
                    .filter(|(prefix, _)| {
                        let prefix = prefix.to_ascii_lowercase();
                        prefix.starts_with("fix")
                            || prefix.starts_with("feat")
                            || prefix.starts_with("m7")
                    })
                    .map_or(cleaned, |(_, text)| text);
                if cleaned.is_empty() {
                    None
                } else {
                    let mut chars = cleaned.chars();
                    let first = chars.next()?;
                    Some(format!("{}{}", first.to_uppercase(), chars.as_str()))
                }
            }
        })
        .take(12)
        .collect()
}
