# Release Desk — UI/UX Audit Status & Modularization Log

> Updated after the 20 per-page design & engineering sessions and the follow-up cleanup & modularization pass at `/Users/devanshpc/Developer/repo manager`.

---

## Status of Original 8 Issues

| # | Area | Status | Current Implementation |
|---|------|--------|------------------------|
| **1** | **Light Theme ("eye-stinging white")** | **Fixed** | `src/styles/tokens.rs` + `src/styles/theme.rs`: Soft Warm Stone / Alabaster Paper (`#E6E3DC` floor, `#EFECE6` surface, `#DAD6CE` muted, `#232220` warm charcoal ink, zero `#FFFFFF`). Carbon Dark (`#111113` / `#19191C` / `#222226`). Verified by WCAG AA contrast unit tests including tinted status pills. |
| **2** | **Accent Picker + Custom Color + Live Preview** | **Fixed** | `src/styles/accent.rs` + `src/views/settings_window/{appearance.rs, color_state.rs, preview.rs, rows.rs}`: Labeled circular color swatches, Hue + Tone custom color picker, live hex validation, WCAG contrast badge, and interactive Live Component Preview. `src/views/settings.rs` reuses the same swatch & preview primitives. |
| **3** | **Pixelated / Jagged App Icons** | **Fixed** | `src/modules/icon_thumbnails/{mod.rs, cache.rs, image_ops.rs}` + `src/components/avatar/{mod.rs, frame.rs, initials.rs}`: Size/mtime-validated memory cache + atomic disk cache, center-cropped Lanczos3 Retina thumbnails for raster PNG/ICO/WEBP, native SVG passthrough for crisp vectors, and theme-aware `1px` inset rings. |
| **4** | **New Project Modal Collapsed to 0px Body** | **Fixed** | `src/views/project_setup.rs` + `src/views/project_setup/validation.rs`: Explicit viewport-bounded `compute_body_max_height()`, no `"MODAL SHEET"` debug text, field-level & endpoint inline validation, and sanitized visual Flat/Grouped folder tree previews. |
| **5** | **Unsafe Inline `Confirm remove` Delete Button** | **Fixed** | `src/views/project_delete_dialog.rs`: Dedicated `NSAlert`-style modal with `"Kept on disk"` path preview, exact-name confirmation gating, `"Matches"` check indicator, save-error surfacing, and click debounce. |
| **6** | **Settings Window Sizing & Duplicate Project Settings** | **Fixed + Tuned** | `src/views/settings_window/mod.rs`: Dynamic per-tab window resize (`General: 232`, `Appearance: 648` [bumped from `596` to prevent hex-error clipping], `Security: 348`). Added modal tabbed `src/views/project_properties_dialog.rs`. |
| **7** | **Releases Table Typography & Width Polish** | **Fixed** | `src/views/project_releases/{mod.rs, table.rs, queue.rs}`: Fixed column widths, table-matched skeleton loaders, crisp Lanczos3/SVG icons, expandable rows, and clean Light/Dark borders. |
| **8** | **Modal Dialogs & Provider Badge Consistency** | **Fixed** | `src/views/repository_action_dialog.rs`, `src/views/import_dialog.rs`, `src/views/project_sources/dialogs/{mod.rs, chrome.rs, forms.rs, picker.rs, review.rs}` share `modal_scrim_color()`, native alert/sheet chrome, and `animate_sheet_enter()`. Duplicated dark-ink provider badge logic consolidated into `src/components/provider_icon.rs`. |

---

## Completed Follow-Up Cleanups & Modular Splits

- [x] **Consolidated dark-ink provider badge logic** into `src/components/provider_icon.rs` (`DARK_INK_PLATE_RGB`, `is_dark_ink_provider`, `provider_badge_glyph`, `provider_plate_chip` + unit test) and updated `src/views/project_sources/avatar.rs` and `src/views/import_dialog.rs` to reuse it.
- [x] **Tuned `SettingsTab::Appearance` height** (`596.` → `648.`) in `src/views/settings_window/mod.rs`.
- [x] **Verified `import_dialog.rs` flex sizing** (explicit `h(px(sheet_height))` on outer sheet).
- [x] **Extracted `src/views/project_sources/tests.rs`** from `src/views/project_sources/mod.rs`.
- [x] **Extracted `src/views/store/tests.rs`** from `src/views/store/mod.rs`.
- [x] **Extracted `src/views/project_workspace/settings_tests.rs`** from `src/views/project_workspace/settings.rs`.
- [x] **Extracted `src/views/project_repository_status/tests.rs`** from `src/views/project_repository_status/mod.rs`.
- [x] **Extracted `src/views/project_setup/validation.rs` & `src/views/project_setup/tests.rs`** from `src/views/project_setup.rs` (explicit non-glob imports for zero clippy warnings).

---

## Pending Verification & Optional Legacy Retirements

Run from `/Users/devanshpc/Developer/repo manager` (re-open this folder as the active workspace so the agent shell can run commands directly):

```bash
cargo fmt --check
CARGO_INCREMENTAL=0 cargo clippy --offline --all-targets --target-dir /tmp/release-desk-target -- -D warnings
CARGO_INCREMENTAL=0 cargo test --offline --lib --target-dir /tmp/release-desk-target -- --skip remote_probe --skip c4_stale_index_policy
```

- [ ] **Optional legacy surface retirement** (after tests pass in the active workspace):
  - `src/views/settings.rs` (legacy in-window Settings tab alongside `settings_window/`)
  - `src/views/git_update_queue.rs` (legacy snackbar modal alongside `activity_panel.rs`; extract shared helpers `GitJobCounts`, `classify_git_job`, `format_error_detail` to a small pure model module first)
  - `ProjectSection::Settings` in `src/views/project_workspace.rs` (coexists with `project_properties_dialog.rs`)
