# Release Desk — Design System & Developer Implementation Contract

> **Source of truth** paired with the live interactive prototype: [`redesign-app.html`](./redesign-app.html).
> **Scope:** Desktop UI/UX design & strict developer guardrails for the Rust GPUI app — **no `.rs` files modified**.

---

## 1. Native Desktop Window & Dialog Taxonomy (macOS AppKit/SwiftUI & WinForms/WPF)

Developers **must not** replace the main workspace window with wizards, settings, queues, or confirmation forms. Every surface belongs to exactly one native desktop window type:

| Surface | Window Type | macOS Equivalent | Windows Equivalent | Blocks Parent? | Size |
|---------|-------------|------------------|--------------------|----------------|------|
| **Projects Hub, Summary, Sources, Repositories, Releases, App Store, App Detail** | **Main Document Window** | `NSWindow` + `NavigationSplitView` | Main `Form` / `Window` | — | Resizable (bounded inner measures) |
| **First-Run Welcome / Onboarding** | **Standalone Utility Window** | Fixed-size `NSWindow` | Startup `Form` | Standalone (closes into Main) | `440px` fixed |
| **App Settings (`⌘,`)** | **Modeless Utility Window** | `Settings` scene (`NSToolbar` icon tabs: `General`, `Appearance`, `Security`) | Modeless `Form.Show()` | **No** (draggable, keeps open project intact) | `520px` fixed |
| **Activity / Transfers Queue** | **Modeless Utility Window** | Utility `NSPanel` (like Finder Copy / Safari Downloads) | Tool window `Form.Show()` | **No** (zero dimming scrim; user keeps working underneath) | `360px` floating |
| **New / Edit Project Wizard** | **Modal Sheet / Dialog** | `.sheet` / `beginSheet` | `ShowDialog()` wizard | Yes (floats over Hub/Properties) | `540px` fixed |
| **Project Properties** | **Modal Tabbed Dialog** | Inspector `.sheet` (`General`, `Maintenance`, `Danger Zone`) | Explorer Properties `TabControl` dialog | Yes | `520px` fixed |
| **Add Source** | **Modal Dialog** | Compact `.sheet` | `ShowDialog()` input box | Yes | `420px` fixed |
| **Choose Repositories & Clone Review** | **Stacked Modal Sheet** | Resizable `.sheet` (Next/Back step inside same flow) | `ShowDialog()` multi-select | Yes | `680px` max |
| **Import Local Repositories** | **Modal Dialog** | `.sheet` with handle input + repo checkboxes | `ShowDialog()` | Yes | `680px` max |
| **Screenshot Preview Lightbox** | **Modal Preview Window** | Quick Look-style panel | Modal viewer | Yes | `680px` max |
| **Delete / Trash / Remove Stale Lock** | **Native Alert / TaskDialog** | `NSAlert` (icon, title, consequence, optional type-name input, right-aligned `Cancel` / destructive button) | `TaskDialog` | Yes | `390px` fixed |
| **Command Palette (`⌘K`)** | **Transient Launcher** | Spotlight floating bar | Quick launcher | Dismisses on `Esc` / blur | `500px` fixed |

> **Why this matters:** Removing `Project Settings` as a duplicate sidebar page and turning `Settings… (⌘,)` + `Activity` into **separate modeless utility windows** prevents the user from losing their active repository, selection, or scroll position.

---

## 2. Non-Negotiable Developer Guardrails

Developers implementing this redesign in GPUI **must** enforce every rule below. Any PR violating these rules brings back the stretched layout and missing-artwork bugs seen in the old app.

### A. Real Icons & Avatars (NEVER Swap Images for Initials)

We audited `src/components/avatar.rs` and found **3 concrete bugs** developers must fix before wiring views:
1. **`source_avatar()` mismatch & stretching:** Wraps an image in `.rounded_full()` **without** `.object_fit(ObjectFit::Cover)`, and its `.with_fallback(...)` renders `repo_initials_badge(...)` (a **square** rounded box!) instead of a **circular** fallback.
2. **Missing inset ring:** Dark app icons disappear into dark backgrounds without a `1px` inset hairline (`rgba(255,255,255,0.12)` in dark, `rgba(0,0,0,0.10)` in light).
3. **Lazy initials everywhere:** Never pass `None` to `repo_icon_with_provider()` / `source_avatar()` when cached artwork exists on disk.

**Required Priority Chain:**
1. **Always load the real image first:**
   - Repositories / Releases / App Store → `presentation.icon_path` / `item.icon_path` (from `icon_agent` cache or app catalog).
   - Sources / Profiles → `source.avatar_cache_request()` / `avatar_path`.
   - App Store Previews → `item.images` with `ObjectFit::Contain` inside a fixed `16:10` container.
2. **Strict image framing:**
   - Square icons: explicit `w(px(s)).h(px(s)).flex_shrink_0().overflow_hidden().rounded(px(radius))` + **`ObjectFit::Cover`** + `1px` inset border ring.
   - Circular avatars: explicit `w(px(s)).h(px(s)).flex_shrink_0().overflow_hidden().rounded_full()` + **`ObjectFit::Cover`** + `1px` inset border ring.
   - Allowed icon sizes: `22px` (rows/modals), `26px` (rail/table), `32px` (hub cards), `38px` (store cards/repo header), `44px` (spotlight), `56px` (detail/onboarding).
3. **Initials strictly as a last-resort error/missing fallback:**
   - Circular avatars must fall back to a **circular** initials chip.
   - Square icons must fall back to a **square** rounded initials chip with concentric radius (`round(size * 0.22)`).
   - Never use identical flat `#27272A` boxes for every repo when real artwork can be loaded or regenerated via `Recreate icons`.

### B. Anti-Stretch Layout Contract (NO Bloated Full-Width UI)

Every view must maintain tight desktop proportions even on 1440px–2560px monitors:

| Rule | Do | Never Do |
|------|----|----------|
| **App Window** | Cap outer workspace readability & use edge-to-edge **only** for split panes (`Repositories`, `App Detail`). | Stretch reading/form cards edge-to-edge across ultrawide windows. |
| **Buttons** | Intrinsic width (`width: auto`, `flex_shrink_0`, `white-space: nowrap`). Heights: `sm (26px)`, `md (28px)`, `lg (34px)`. | Put `w_full()` on `Edit project setup`, `Delete project`, or `Install` (like old `ss-08`, `ss-09`, `ss-10`). |
| **Card Grids** | Cap card widths (`Hub: 260–310px`, `Sources: 300–380px`, `Store: 320–440px`) using `auto-fill`. | Let 2 cards stretch to 750px wide each across the screen. |
| **Settings / Forms** | Fixed `max_w(px(660.))` grouped table; label left (`flex_1 min_w_0`), control right (`flex_shrink_0`). | Leave 900px blank gap between a setting label and its toggle. |
| **Data Tables (`Releases`, `History`)** | Fixed column widths (`Releases`: App `200px`, Local `155px`, Latest `155px`, Released `86px`, Status `92px`, Action `118px`). | Let columns float apart proportionally on wide screens. |
| **Flex Truncation** | Every truncating text child gets `min_w_0` + ellipsis; every sibling icon/badge/button gets `flex_shrink_0`. | Allow branch chips (`mai`, `mair` in `ss-04`) or buttons to squeeze and clip. |
| **Scroll Ownership** | Exactly **one** scroll container per pane (`min_h_0` + `overflow_hidden` on parent). | Nest scrollable cards inside scrollable pages (causes clipped bottom banners like `ss-04`). |
| **Sheets & Modals** | Fixed widths: Alert/Confirm `420px`, Add Source `500px`, Choose/Review/Import/Lightbox `680px`, Onboarding `440px`, Wizard `560px`. | Stretch modals to fill the viewport width. |

### C. Per-Page Maximum Container Widths

| Page | Max Width | Layout Mode |
|------|-----------|-------------|
| Projects Hub | `980px` (List: `860px`) | Bounded grid (`260–310px` cards) or list |
| Project Summary | `920px` | 2-col (`1.05fr / 0.95fr`) triage table |
| Sources | `820px` (Grid: `300–380px` cards) | Compact directory rows or capped grid |
| Repositories | Full-bleed split (`284px` rail + flex inspector); inspector inner capped at `780px` (`Details` / `Manage` `660px`) | Edge-to-edge Fork/Tower split |
| Releases | `940px` | Fixed-column expandable table |
| App Store | `960px` (`320–440px` cards) | Spotlight strip + capped 2-col grid |
| App Detail | `260px` sticky rail + `720px` content | Split column |
| Project / App Settings | `660px` | macOS grouped 2-column table |
| Onboarding / Wizard | `440px` / `560px` centered | Fixed native sheet |

---

## 3. Color System — Carbon Monochrome & Warm Paper (No Default Blue)

All bluish `#0B0D12` / `#3B7BFF` tokens are **retired**. Primary actions use high-contrast monochrome ink/off-white (with optional subtle **Copper** or **Emerald** presets in App Settings). Chromatic color is reserved strictly for semantic status.

| Token | Role | Carbon Dark | Paper Light |
|-------|------|-------------|-------------|
| `--bg-app` | Main workspace floor | `#111113` | `#F6F6F5` |
| `--bg-sidebar` / `--bg-toolbar` | Chrome | `#161618` | `#ECECEB` / `#EFEFEE` |
| `--bg-surface` | Cards / tables / sheets | `#1A1A1D` | `#FFFFFF` |
| `--bg-surface-raised` | Hover / table heads / thumb | `#222226` | `#F4F4F2` |
| `--bg-surface-inset` | Inputs / tracks / wells | `#0E0E10` | `#EAEAE7` |
| `--border-subtle` | Row dividers | `rgba(255,255,255,0.065)` | `rgba(0,0,0,0.07)` |
| `--border-default` | Surface & control outlines | `rgba(255,255,255,0.10)` | `rgba(0,0,0,0.11)` |
| `--icon-ring` | Inset hairline on all icons/avatars | `rgba(255,255,255,0.12)` | `rgba(0,0,0,0.10)` |
| `--fg-primary` | Titles / primary text | `#F2F2F3` | `#18181B` |
| `--fg-secondary` | Body / secondary labels | `#B4B4BB` | `#43434A` |
| `--fg-muted` | Captions / meta (WCAG AA+) | `#84848E` | `#65656F` |
| `--accent` / `--accent-fg` | Primary CTA (**Mono default**) | `#F2F2F3` / `#111113` | `#18181B` / `#FAFAFA` |
| `--ok` / `--warn` / `--bad` | Status only (clean / behind / lock) | `#4ADE80` / `#F59E0B` / `#F87171` | `#15803D` / `#B45309` / `#B91C1C` |

Optional accents: **Copper** (`#D97745` dark / `#C25E2C` light) · **Emerald** (`#22C55E` dark / `#15803D` light).

---

## 4. Navigation & Component Rules

1. **Single Integrated Chrome:** `42px` toolbar + `224px` sidebar with expandable Projects tree (`Summary`, `Sources`, `Repositories`, `Releases`, `Project Settings`). Eliminates the old stacked Titlebar + Breadcrumb + Header + Subtabs (~130px saved).
2. **One Queue Surface:** Unify `git_update_queue.rs` and `project_releases.rs` snackbars into one right-side **Activity Queue** drawer (`Git Updates` + `Downloads` tabs).
3. **Never Use `.disabled()` for Active Selection:** Use an inset segmented track (`--bg-surface-inset`) with a raised thumb (`--bg-surface-raised`) for active tabs/filters (`App Store`, `Settings`, `Repositories` filters, `Choose Repos`).
4. **Smart Contextual Actions:** In `Repositories`, the single primary button beside the title adapts to repo state (`Pull (↓4)` when behind, `Clone` when remote, `Remove lock…` when locked, `Open in VS Code` when clean).
5. **Quiet When Healthy:** Show status banners/notices **only** when action is required (behind, dirty tree, stale `.git` lock). Clean repos stay calm.
6. **Zero Glowing Shadows on Static UI:** Reserve shadows strictly for floating popovers, menus, modals, drawers, and the `⌘K` Command Palette.
7. **Concentric Radii & Tabular Numerals:** Window/Modal `12px`, Card `9px`, Control `6px`, Chip `5px`, Pill `9999px`. Apply `tabular-nums` to all counts, SHAs, sizes, versions, and dates.
8. **Motion & A11y:** Compositor-only (`transform`, `opacity`), `110ms–160ms`, `prefers-reduced-motion` honored, explicit `aria-label` + tooltip on every icon button.
