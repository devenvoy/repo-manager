# Release Desk — Expert Desktop Design Critique & V2 Redesign Rationale

> Grounded in **desktop app UI research**: Apple Human Interface Guidelines (HIG / `apple-design-skill`), `ui-skills.com` (`baseline-ui`, `improve-ui`, `fixing-accessibility`), and native developer tool benchmarks (**Fork, Tower, Raycast, Zed, Linear, Setapp**).
>
> **Palette Shift:** Completely retired the default bluish dark theme (`#0B0D12` + `#3B7BFF`). Replaced with **Carbon Monochrome** (Dark: true neutral `#111113` / `#161618` / `#1A1A1D` + crisp `#F2F2F3` ink primary CTA) and **Warm Paper** (Light: `#F6F6F5` / `#ECECEB` / `#FFFFFF` + `#18181B` charcoal CTA). Chromatic color is reserved **strictly for semantic meaning** (Emerald = clean/installed, Amber = update/behind/dirty, Coral = lock/error/destructive). Optional subtle accent modes (`Monochrome`, `Copper`, `Emerald`) are available in Settings.

---

## Global Desktop Critique: Why V1 Still Felt "Slightly Web-App"

1. **Default AI Dark-Blue Cliché:** Navy backgrounds + electric blue buttons instantly make a tool look like a generic SaaS template rather than a crafted native macOS utility.
2. **Marketing Copy Inside a Daily Tool:** Eyebrows and slogans (`"PROJECT FLEET HUB / Projects, all in one place."`, `"YOUR WORKSPACE / Your repositories, together."`) belong on a landing page — not inside an app you open 20 times a day.
3. **Cards-Inside-Cards Syndrome:** Floating bordered boxes with wide page margins (`max-width: 1120px`, `padding: 26px`) waste desktop pixels. Native desktop apps (**Fork, Tower, Finder, Xcode**) use **edge-to-edge split panes, hairline dividers, and tonal depth**.
4. **Vanity KPIs:** Giant metric tiles displaying `3 Projects` or `2 Sources` force users to scan 120px of chrome for data they can count in 0.2 seconds.

---

## Page-by-Page Expert Design Critique (All 11 Screens + Overlays)

### 1. App Shell & Sidebar
- **What could be improved?** In V1, the sidebar was still slightly spacious with blue active highlights. It also lacked clear keyboard navigation affordances.
- **Good enough or needs a better approach?** The expandable Projects tree works great structurally — it permanently fixes the old app's triple chrome (`~180px` → `44px`). What needed changing was **visual restraint**: tighter `26px–28px` native macOS row heights, crisp monochrome icons, subtle neutral tint (`rgba(255,255,255,0.08)`) for selection, and **badges only when actionable** (`26` amber behind count; zero clutter on clean projects).
- **Easy for a human to understand?** Yes — mirrors **Finder**, **Tower**, and **Linear**. You instantly see global modes (`Projects`, `App Store`), your project workspaces directly below, live `Activity` progress when active, and `Settings` anchored at the bottom.
- **Would an expert designer ship this?** Yes — this is the canonical macOS desktop navigation pattern.

### 2. First-Run Onboarding
- **What could be improved?** V1 looked like a centered Terms-of-Service card listing static paragraphs and non-editable paths. Users skim walls of text.
- **Good enough or needs a better approach?** Needs a **lighter, action-oriented welcome sheet**. Replace paragraph walls with a clean app mark, 1-line tagline, compact 3-item horizontal trust strip (`Local-first`, `Keychain`, `Offline JSON`), and **interactive folder path rows** so users can confirm or customize `~/Applications` and Library paths immediately.
- **Easy for a human to understand?** Instantly scannable in 2 seconds.
- **Would an expert designer ship this?** Yes — calm, trustworthy, respects the user's time (similar to Raycast / Zed first run).

### 3. Projects Hub
- **What could be improved?** V1 wasted ~150px on 4 giant KPI cards (`3`, `13`, `65`, `31`) right above 3 project cards showing the same numbers.
- **Good enough or needs a better approach?** **Kill the KPI card row.** Put the rollup inline in the quiet header subtitle (`3 projects · 65 repos · 31 updates`). Make the project cards denser and more operational: name + provider, path, **proportional health bar + explicit breakdown** (`26 behind · 1 lock · 2 clean`), last checked, and a subtle dashed **`+ Add or import project`** affordance. Default **List/Table** toggle makes it scale seamlessly from 3 projects to 30.
- **Easy for a human to understand?** Dramatically faster — you immediately see *which* project needs attention instead of reading generic numbers.
- **Would an expert designer ship this?** Yes — resembles **Xcode's Project Launcher** combined with **Tower's Bookmarks**.

### 4. Project Overview (Repurposed to Triage Summary)
- **What could be improved?** Both the original app (`ss-02.png`) and V1 repeated static counts (`2 Sources · 100 Discovered · 29 Selected`) with little reason to visit Overview at all.
- **Good enough or needs a better approach?** An Overview page *only* justifies existing if it acts as a **Triage & Action Hub**. Replaced the 4 KPI boxes with:
  - A crisp **top summary bar** (`26 behind · 1 stale lock · 1 dirty · 1 installer update`) with a single **`Pull 26 updates`** CTA.
  - A **2-column hairline workspace**: Left = **Needs Attention** (exact blockers with 1-click fixes: inspect lock, open dirty repo, pull behind); Right = **Project Snapshot** (connected sources summary, installer update available, offline backup status, `Scan folder` / `Add source` / `Reveal in Finder`).
- **Easy for a human to understand?** Yes — answers *"What needs my attention right now?"* in one glance.
- **Would an expert designer ship this?** Yes — zero filler metrics, 100% actionable.

### 5. Sources
- **What could be improved?** Big profile cards with generous padding and 2 orphaned icon buttons waste half the screen once you have 5–10 sources.
- **Good enough or needs a better approach?** **Dense Source List (with compact Grid option).** Each source row/card shows avatar, name + `@handle`, bio (1 line), **clear tracked ratio bar** (`25 / 82`), and clean actions (`Manage repos…`, refresh, remove). Clear hierarchy without giant glowing buttons.
- **Easy for a human to understand?** Yes — tracking ratio + `Manage repos…` directly maps to the user's mental model.
- **Would an expert designer ship this?** Yes — scales cleanly from 1 source to 25+.

### 6. Repositories (Core Daily Screen)
- **What could be improved?** V1 still felt slightly "GitHub web profile inside a box" — big hero icon, horizontal chips, bordered path box, loud green/blue banners, and tall commit rows.
- **Good enough or needs a better approach?** Completely refactored to **Fork / Tower / Linear desktop density**:
  - **Edge-to-edge master–detail split** (no outer margins!).
  - **Left Rail (288px):** Search + tight filter pills (`All`, `Behind`, `Issues`, `Clean`) + **ultra-scannable 2-line rows** (icon, name + concise status token like `↓4`, `! Lock`, `✓`; muted line `owner · main · v0.20.0`). Doubles how many repos fit above the fold!
  - **Right Inspector:** Compact title row with **smart contextual primary CTA** (shows `Pull (↓4)` when behind, `Clone` when uncloned, `Open` when clean — *the button adapts to the state!*), split `Open in ▾` picker (VS Code, Cursor, Xcode, Android Studio, Zed, Terminal, Finder), and quiet `⋯` menu.
  - **Zero shouting green banners:** Only display a notice strip when *action is required* (stale lock, dirty working tree, behind, uncloned). Clean repos stay calm.
  - **Clean hairline tabs:** `History` (Fork-style tight commit table with clickable SHA copy) · `Details` (description, path with reveal, remote, languages stacked bar) · `Danger Zone` (isolated destructive controls).
  - **Subtle keyboard hint bar** along the bottom (`↑↓ Navigate · ↵ Open · ⌘P Pull · ⌘K Jump`).
- **Easy for a human to understand?** Effortless — developers immediately recognize the Fork/Tower mental model.
- **Would an expert designer ship this?** **100% yes.** This is the single biggest upgrade in the entire redesign.

### 7. Releases & Downloads
- **What could be improved?** V1 stacked 3 verbose metadata lines (`Latest DMG`, `Downloaded`, `Previous`) inside huge cards for every single app — impossible to scan quickly across 15+ apps.
- **Good enough or needs a better approach?** **Needs a table!** Replaced tall cards with a **column-aligned native table** (App · Local · Latest · Released · Status · Action), just like **Homebrew / Setapp / Sparkle**. Clicking any row **expands inline** to reveal **previous versions, exact `.dmg` filenames, and download sizes**.
- **Easy for a human to understand?** 5× faster scanning — immediately spots `wordcraft: v0.21.0 → v0.22.0`.
- **Would an expert designer ship this?** Yes — tables beat repeating stacked cards for version comparisons every single time.

### 8. App Store
- **What could be improved?** Large gradient Featured Hero banners feel like consumer marketing, pushing real apps below the fold.
- **Good enough or needs a better approach?** **Editorial, restrained Setapp / Raycast Store layout:**
  - Compact top header with crisp inset segmented filter (`Discover`, `Updates 1`, `Installed 2`, `Available`).
  - **Slim Monochrome Spotlight Strip** (half the height of V1, zero neon blue gradient) so the app grid sits **comfortably above the fold**.
  - Uniform 2-column app cards with concise meta + consistent action (`Install` / `Update` / `Open`).
  - **2-Column App Detail Page:** Left sticky metadata column (icon, title, primary CTA, crisp key-value info table: Version, Category, Project, Format, Source Repo) + Right content column (horizontal preview strip + changelog with version list).
- **Easy for a human to understand?** Instant clarity — no disabled-looking tabs, no awkward 260px button.
- **Would an expert designer ship this?** Yes.

### 9. New / Edit Project Wizard
- **What could be improved?** Step 2 dumped 9 provider cards + Keychain banner + Saved Accounts + 3 auth tabs + token field + note all simultaneously — high cognitive load!
- **Good enough or needs a better approach?** **Centered Calm Sheet + Progressive Disclosure:**
  - Step 1: Name, Folder picker, **clickable side-by-side visual diagrams** for **Flat** vs **Grouped** disk layout (no radio text guessing!).
  - Step 2: Compact provider selector strip → **one prominent recommended action** (`Connect @devenvoy from Keychain`) → subtle expandable disclosure (**`"Use a different sign-in method (Token, Device Code, Webview)…"`**) so power users get 100% of every auth flow without visually overwhelming 90% of users.
- **Easy for a human to understand?** Much calmer and faster to finish.
- **Would an expert designer ship this?** Yes — classic Apple/Linear progressive disclosure.

### 10. Project Settings & App Settings
- **What could be improved?** Visually very close already — just needed true **neutral Carbon/Paper chrome**, tighter macOS **System Settings** row proportions, and an **accent preference** so users aren't locked to blue (`Monochrome`, `Copper`, `Emerald`).
- **Good enough or needs a better approach?** Keep the native 2-column grouped table — it is the gold standard on macOS. Isolate destructive `Delete project…` inside a clearly demarcated Danger group launching the unified AlertDialog.
- **Easy for a human to understand?** Instant familiarity for any Mac user.
- **Would an expert designer ship this?** Yes.

### 11. Modals, Unified Activity Queue & AlertDialogs
- **Choose Repositories:** Live search + `All / Selected / Unselected` filter + bulk select + exact disk state badges (`Already cloned`, `Empty folder · ready`, `Ready to clone`, `Incomplete folder`).
- **Clone Destination Review:** Clean pre-flight path table before disk mutation.
- **Import Local Repos:** Editable source handle + selectable detected repos.
- **Unified Activity Drawer:** Single calm right-side drawer replacing the two colliding bottom-right snackbars (`Git Updates` + `Downloads` tabs).
- **Unified Destructive AlertDialog:** Consistent risk signaling across `Delete checkout`, `Move incomplete folder to Trash` (with contents preview), `Remove stale .git locks`, `Remove source`, and `Delete project`.
- **Command Palette (`⌘K`):** Fast neutral Raycast-style keyboard launcher.
