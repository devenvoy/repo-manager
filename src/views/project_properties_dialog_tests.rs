use super::*;
use crate::views::project_workspace::settings::disk_layout_label;
use crate::workspace::ProviderChoice;
use gpui_kit::{AppContext as _, Render, TestAppContext, VisualTestContext};
use release_desk_core::project::DiskLayout;
use std::path::PathBuf;

struct DialogHarness {
    project: WorkspaceProject,
    tab: ProjectPropertiesTab,
}

impl Render for DialogHarness {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .child(render_project_properties_dialog(
                ProjectPropertiesProps {
                    project: &self.project,
                    tab: self.tab,
                    auto_refresh_stale_index: false,
                    cache_status: None,
                },
                ProjectPropertiesActions {
                    on_tab: |this: &mut Self, tab, cx| {
                        this.tab = tab;
                        cx.notify();
                    },
                    on_close: |_, _| {},
                    on_edit: |_, _, _, _| {},
                    on_import: |_, _, _, _| {},
                    on_clear_cache: |_, _, _| {},
                    on_recreate_icons: |_, _, _| {},
                    on_toggle_stale_refresh: |_, _, _| {},
                    on_request_delete: |_, _, _, _| {},
                },
                cx,
            ))
    }
}

fn sample_project() -> WorkspaceProject {
    WorkspaceProject {
        id: 1,
        name: "ArtCraft".to_string(),
        directory: PathBuf::from("/Volumes/Devansh2/codes/ArtCraft"),
        provider: ProviderChoice::GitHub,
        account: "storytold".to_string(),
        custom_host: None,
        credential_ref: None,
        disk_layout: DiskLayout::Grouped,
        sources: Vec::new(),
        repository_list_mode: Default::default(),
    }
}

#[test]
fn properties_tabs_cover_general_maintenance_and_danger_zone() {
    let labels: Vec<&str> = ProjectPropertiesTab::ALL
        .into_iter()
        .map(ProjectPropertiesTab::label)
        .collect();
    assert_eq!(labels, vec!["General", "Maintenance", "Danger Zone"]);
    assert_eq!(disk_layout_label(DiskLayout::Flat), "Flat");
    assert_eq!(disk_layout_label(DiskLayout::Grouped), "Grouped");
}

#[gpui_kit::test]
async fn properties_dialog_renders_visible_body_on_all_tabs(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(
            gpui_kit::WindowOptions {
                window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds::new(
                    gpui_kit::point(px(0.), px(0.)),
                    gpui_kit::size(px(1200.), px(760.)),
                ))),
                ..Default::default()
            },
            cx,
            |_, cx| {
                cx.new(|_| DialogHarness {
                    project: sample_project(),
                    tab: ProjectPropertiesTab::General,
                })
            },
        )
        .unwrap()
    });

    let mut vcx = VisualTestContext::from_window(window, cx);
    for tab in ProjectPropertiesTab::ALL {
        view.update(&mut vcx, |this, cx| {
            this.tab = tab;
            cx.notify();
        });
        vcx.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
        });
        vcx.run_until_parked();

        let sheet_bounds = vcx
            .debug_bounds("project-properties-sheet-box")
            .unwrap_or_else(|| panic!("sheet bounds missing for tab {tab:?}"));
        let scroll_bounds = vcx
            .debug_bounds("project-properties-scroll")
            .unwrap_or_else(|| panic!("scroll bounds missing for tab {tab:?}"));
        let body_bounds = vcx
            .debug_bounds("project-properties-body")
            .unwrap_or_else(|| panic!("body bounds missing for tab {tab:?}"));
        assert!(
            body_bounds.size.height > px(60.),
            "expected non-collapsed body height on {tab:?}, got {:?}",
            body_bounds.size.height
        );
        assert!(
            scroll_bounds.size.height > px(60.),
            "expected non-collapsed scroll container on {tab:?}, got {:?} (body={:?}, sheet={:?})",
            scroll_bounds.size.height,
            body_bounds.size.height,
            sheet_bounds.size.height
        );
        assert!(
            sheet_bounds.size.height >= px(180.),
            "expected sheet to include header + tabs + body + footer on {tab:?}, got {:?}",
            sheet_bounds.size.height
        );
        let visible_expected = body_bounds.size.height.min(px(BODY_MAX_H));
        assert!(
            scroll_bounds.size.height + px(2.) >= visible_expected,
            "scroll container clipped body on {tab:?}: scroll={:?}, body={:?}, sheet={:?}",
            scroll_bounds.size.height,
            body_bounds.size.height,
            sheet_bounds.size.height
        );
    }

    let _ = window;
}
