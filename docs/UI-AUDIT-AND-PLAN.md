# Release Desk — Complete UI/UX Audit & Page-by-Page Fix Plan

> Grounded directly in the live macOS screenshots and full codebase audit.
> Every fix keeps modules small, single-responsibility, and verified with `cargo fmt`, `cargo clippy -- -D warnings`, and `cargo test`.

---

## Summary of Issues Found

| # | Area | Severity | Root Cause | Exact Fix |
|---|------|----------|------------|-----------|
| **1** | **Light Theme ("eye-stinging white")** | **Critical** | `src/styles/theme.rs` uses pure `#FFFFFF` on cards/surfaces and `#F6F6F5` on the floor — zero warm tonal depth, harsh glare. | Switch Light theme to **Warm Alabaster / Stone Paper**: window floor `#E7E5E0`, sidebar/toolbar `#DFDCD6`, cards/tables `#F2F0EB`, raised/inset wells `#DCD9D2`, borders `rgba(0,0,0,0.09)`, warm charcoal ink `#232220`. Zero pure `#FFFFFF` backgrounds. |
| **2** | **Accent Picker + Custom Color + Live Preview** | **High** | `settings_window.rs` & `settings.rs` show text-only segmented names (`Mono \| Copper \| Emerald`) with no color swatches, no custom color option, and no component preview. | Add `AccentPreset::Custom(u32)` (`#[serde(default)]` backwards-compatible hex value). Build modular `src/views/settings_window/appearance.rs` with **visual circular color swatches** (Mono, Copper, Emerald, Slate, Amber, Rose, Custom), **native Hue/Lightness slider + `#RRGGBB` hex input** for custom color, and a **Live Component Preview** panel directly underneath (Primary/Secondary buttons, Status badges, Segmented control, Progress bar, Checkbox). |
| **3** | **Pixelated / Jagged App Icons** | **Critical** | Cached PNGs on disk (`figcraft`, `craft-anything`, `effectcraft`, `PhotoCraft`, `PdfCraft`, `lightcraft`, `FilmCraft`, `SoundCraft`, `materialcraft`) are **1024×1024 high-res PNGs**, NOT low-res files! GPUI's single-level atlas sampler shrinks `1024→26px` (39:1 ratio) **without mipmaps**, producing harsh pixel-art aliasing while SVGs (`ArtCraft Studio`, `craft-launcher`) stay sharp. | Add `src/modules/icon_thumbnails.rs` (~100 lines): lazily generate & disk-cache **Lanczos3 high-quality Retina-2x thumbnails** (`96px` for `22–38px` slots, `160px` for `44–56px` slots) under `<project>/.release-desk/thumbs/` (or temp fallback). Pass SVGs straight through untouched for crisp native vector rendering. Wire into `src/components/avatar.rs`. |
| **4** | **New Project Modal Collapsed to 0px Body** | **Critical** | In `src/views/project_setup.rs`, the body wrapper used `.flex_1().min_h_0()` inside a parent with only `.max_h(px(620.))` (no explicit `h`). In Taffy/GPUI flexbox, `flex-basis: 0%` resolves to **`0px`** against an indefinite parent height, hiding the entire form! Also shows raw `MODAL SHEET` text in titlebar. | Remove the indefinite `.flex_1().min_h_0()` collapse: size the body cleanly with `p_4()` and `.max_h(px(460.)).overflow_y_scrollbar()` (or explicit height when overflowing). Remove the debug `MODAL SHEET` badge from the titlebar. Style inputs, folder picker, and visual `Flat`/`Grouped` folder trees cleanly. |
| **5** | **Unsafe Inline `Confirm remove` Delete Button** | **Critical** | In `src/views/project_workspace.rs`, clicking `Delete project…` swaps the SAME button inline to `Confirm remove` right under the user's cursor. An accidental double-click removes the project immediately with zero warning dialog. | Replace inline `delete_confirm` toggle with a **real modal `NSAlert`-style confirmation dialog** (`390px`, warning icon, project name & consequence clearly stated, **type-project-name input** required to enable the destructive button, right-aligned `Cancel` [default] / `Delete Project`). |
| **6** | **Settings Window Sizing & Duplicate Sidebar Settings** | **Medium** | Opening `Settings…` works as a real separate window (`520×360`), which leaves empty padding at the bottom and needs comfortable space (`540×540`) for the new color swatches, custom picker, and live preview. Also `Settings` still appears inside the project tree sidebar (`ProjectSection::Settings`) duplicating the concept — keep it clear as `Project Settings…` with clean spacing and zero inline destructive confirm. | Resize `SettingsWindowView` to `540×560` (resizable false), decompose cleanly into `src/views/settings_window/{mod.rs, appearance.rs, general.rs, security.rs}`, and keep `src/views/settings.rs` synced to the exact same swatch + custom color + preview component. |
| **7** | **Releases Table Typography & Width Polish** | **Low** | In `src/views/project_releases/table.rs`, `LOCAL` column can show long tag strings like `artcraft-studio-v...` slightly cramped next to `LATEST (DMG)`. Also `format_bytes` and `px` ring borders should adapt smoothly to the soft Light theme (`icon_ring_color(is_dark)` instead of hardcoded `white().opacity(0.12)`!). | Use theme-aware `icon_ring_color(is_dark)` inside `avatar.rs` so light-theme icons get a subtle dark hairline instead of invisible white ring. Give `Releases` table rows slight extra horizontal breathing room and clean `truncate()` padding. |
| **8** | **Modal Dialogs Consistency (`repository_action_dialog.rs`, `import_dialog.rs`, `project_sources/dialogs.rs`)** | **Low** | `repository_action_dialog.rs` and `import_dialog.rs` still use raw large headings (`20px` bold) and `bg(theme.background.opacity(0.72))` scrims instead of consistent native `390px–680px` dialogs with `black().opacity(...)` scrim, titlebar, and footer well. | Align `repository_action_dialog.rs` and the new `project_delete_dialog.rs` into one shared compact native alert pattern. Keep `import_dialog.rs` crisp with consistent hairline rings and `icon_ring_color`. |

---

## Page-by-Page Execution Checklist

### Phase 1 — Foundations (Theme, Accent System, & Crisp Icon Pipeline)
- [ ] **1A. Soft Warm Stone Light Theme** (`src/styles/theme.rs`)
  - No pure `#FFFFFF` or harsh `#F6F6F5`. Comfortable reading contrast all day.
  - Fix `icon_ring_color` & `avatar.rs` to use dark hairline on Light mode and subtle white hairline on Dark mode.
- [ ] **1B. Accent Color Model + Custom Color** (`src/styles/theme.rs`, `src/settings.rs`)
  - Add `AccentPreset::Slate`, `Amber`, `Rose`, and `Custom(u32)` with automatic WCAG-aware foreground ink selection (`#111113` vs `#FAFAFA`) based on relative luminance.
- [ ] **1C. Crisp Retina Thumbnail Pipeline** (`src/modules/icon_thumbnails.rs`, `src/components/avatar.rs`)
  - Downsample raster icons (`PNG`/`ICO`/`WEBP`/`JPG`) > `2x` target size using `image::imageops::FilterType::Lanczos3` to cached `96px` / `160px` PNG thumbnails so `1024×1024` icons look silky-smooth at `22–56px`.
  - Keep `.svg` files untouched so GPUI/`resvg` renders native crisp vectors.

### Phase 2 — Settings Window & In-App Appearance Page
- [ ] **2A. Modular Settings Window** (`src/views/settings_window/{mod.rs, appearance.rs, general.rs, security.rs}`)
  - Visual circular **color swatches** (Mono, Copper, Emerald, Slate, Amber, Rose, Custom).
  - **Custom color picker** with hue slider bar, lightness slider / preset tones, and live hex input (`#D97745`) that applies immediately.
  - **Live Component Preview** panel directly below showing Primary/Secondary/Ghost buttons, Warning/Success/Danger pills, Segmented control, Progress bar, and Checkbox updating in real time.
- [ ] **2B. Keep `src/views/settings.rs` synced** using the shared appearance swatch + preview helper so both paths behave identically.

### Phase 3 — New / Edit Project Modal Sheet
- [ ] **3A. Fix collapsed 0px body** (`src/views/project_setup.rs`)
  - Remove indefinite `.flex_1().min_h_0()` inside `.max_h(...)` parent.
  - Remove `MODAL SHEET` debug text.
  - Ensure both Step 1 (`Name`, `Folder`, clickable `Flat`/`Grouped` visual folder trees) and Step 2 (`Provider & API Access`) render cleanly with comfortable height, crisp inputs, and working scrolling.

### Phase 4 — Safe Destructive Confirmation Dialogs
- [ ] **4A. Dedicated Project Delete Confirmation Dialog** (`src/views/project_delete_dialog.rs`)
  - Replace inline `Confirm remove` toggle in `src/views/project_workspace.rs` with a real centered `390px` `NSAlert`-style modal requiring the user to type the exact project name to enable `Delete Project`, with `Cancel` as the safe secondary default.
- [ ] **4B. Align `src/views/repository_action_dialog.rs`** to the same crisp `400px` native alert chrome.

### Phase 5 — Main Pages Polish (One-by-One Audit)
- [ ] **5A. Projects Hub** (`src/views/hub.rs`) — Verify card contrast on soft Stone Light, crisp icons, balanced spacing.
- [ ] **5B. Releases** (`src/views/project_releases/`) — Verify crisp Lanczos3 icons, no clipped columns, smooth light-theme table borders.
- [ ] **5C. Sources** (`src/views/project_sources/`) — Verify circular avatars use light/dark hairline ring and crisp thumbnails.
- [ ] **5D. Repositories** (`src/views/project_repository_status/`) — Verify rail & inspector icons are razor-sharp, soft Light theme contrast is calm.
- [ ] **5E. App Store & Detail** (`src/views/store/`) — Verify Spotlight strip, card icons, and detail rail look balanced in both Carbon Dark and Stone Light.
- [ ] **5F. Onboarding, Activity Panel & `⌘K` Palette** — Verify soft Light theme contrast and zero visual artifacts.

### Phase 6 — Final Verification & Relaunch
- [ ] Run `cargo fmt --check`, `CARGO_INCREMENTAL=0 cargo clippy --offline --all-targets -- -D warnings`, and `CARGO_INCREMENTAL=0 cargo test --offline --lib -- --skip remote_probe --skip c4_stale_index_policy`.
- [ ] Kill old daemon (`task-560`), relaunch updated `repo-manager`, and verify visually.
