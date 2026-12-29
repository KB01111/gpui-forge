<p align="center">
  <img src="assets/icon.svg" width="72" height="72" alt="GPUI Forge icon">
</p>

# GPUI Forge

**GPUI Forge** is a native Windows desktop component designer and studio for
[`gpui-kit`](https://crates.io/crates/gpui-kit) (the `gpui-component` UI catalog for GPUI).
Think *OpenDesign, rebuilt natively in Rust/GPUI*: instead of generating HTML/CSS mockups in a
browser, the live canvas renders **real, GPU-accelerated `gpui-kit` widgets** via DirectX 11 on
Windows — and exports clean, production-ready Rust code straight into your project folder.

Everything — the studio shell, the Layers tree, the Inspector, the AI Studio, **and** the live
component preview — is rendered by GPUI. There is no Electron, no Tauri, no WebView2, no HTML/CSS
iframe, no JS/DOM fallback, no `dlopen` plugins, and no Cargo recompile on every edit.

![GPUI Forge studio](docs/studio-design.png)

| Interactive mode | Generated Rust |
| --- | --- |
| ![Interactive mode](docs/studio-interactive.png) | ![Generated Rust](docs/studio-code.png) |

---

## Highlights

- **Zero-compile live preview.** A `ComponentDoc` JSON IR is walked directly inside GPUI's
  `render()` and materialized as real `gpui-kit` components (`Button`, `Input`, `Checkbox`, `Switch`,
  `Select`, `Slider`, `Table`, `Accordion`, `Alert`, `Tag`, `EmptyState`, `Progress`, …), layout flex
  trees, typography, and semantic design tokens. Edits repaint on the next frame.
- **Deterministic Rust codegen in real time.** Every IR edit re-emits a complete, formatted
  `gpui-kit` module (`impl Render`, `Entity<T>` state, `ActiveTheme` tokens, `accessibility_id` /
  `accessibility_label`, `// TODO: wire handler` stubs) plus a `theme.rs` generated from the design
  tokens and a unified diff of the last AI refinement.
- **Direct editing everywhere.** Click-to-select hit-testing on the canvas, hover highlights, a
  floating selection context bar (AI refine, Duplicate, Wrap in VStack/HStack, Delete), Layers tree
  with visibility/lock/reorder, drag-and-drop from the Insert Palette / Layers onto containers, and
  a full Inspector. Every edit is emitted as a typed `PatchOp` into an undo/redo stack — no AI call,
  no compile.
- **Design vs Interactive mode (`Ctrl+P`).** Design mode is a designer canvas; Interactive mode
  swaps in ephemeral live widget state so buttons, inputs, checkboxes, switches, tabs, dropdowns,
  sliders, dialogs, toasts, and tables actually work on the canvas.
- **Design System editor.** Semantic color tokens for light **and** dark mode, spacing, radius and
  typography scales, 5 built-in presets, JSON import/export. Editing a token updates every bound
  node, the live canvas, and the exported `theme.rs` instantly. The studio shell itself uses a fixed
  monochrome theme (charcoal in dark mode, paper white in light mode) so the editor stays calm
  whatever project preset is open.
- **AI Studio (BYOK, patch-first).** Anthropic Messages, OpenAI Chat Completions, Google Gemini,
  and any OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, OpenRouter…). API keys live in
  Windows Credential Manager. Prompts can *create* a component or *refine in place* by returning
  typed `PatchOp`s (scoped to the selected subtree when desired) with automatic schema validation
  and self-repair, live preview, Keep/Revert, and a unified diff.
- **Local coding agent / MCP bridge.** A companion stdio JSON-RPC 2.0 MCP server
  (`forge-app --mcp --project <folder>` or the `forge-mcp` binary) exposes project tools, and a
  `notify` file watcher reloads the live canvas when external tools write the JSON IR on disk.
- **Optional native sandbox build.** On demand, a minimal standalone Cargo project is generated in
  `.gpui-forge/sandbox/` and `cargo check` / `cargo run` output streams into the Problems panel to
  verify the exported Rust against real `gpui-kit 1.1`.
- **Starter templates and a populated sample project.** The first launch creates the
  *GPUI Forge Starter* project with a real `Dashboard` and a reusable `StatusBadge` component
  referenced via `ComponentRef`. Six templates are built in: Settings Page, Data Table Dashboard,
  Command Palette / Modal, Form + Validation, Sidebar + Main Workspace, and Card Grid.

---

## Workspace layout

Cargo workspace (`resolver = "2"`, edition 2024) with a clean split between testable domain logic
and the native desktop app:

```text
gpui-forge/
├── Cargo.toml                  # workspace root
├── rust-toolchain.toml         # stable, x86_64-pc-windows-msvc
├── crates/
│   ├── forge-core/             # ComponentDoc IR, DesignTokens (4 presets), PatchOp engine,
│   │                           # atomic apply + inverse undo/redo, validator + a11y audit,
│   │                           # ComponentRegistry, project I/O, templates, verified icon catalog
│   ├── forge-codegen/          # deterministic IR -> gpui-kit Rust + theme.rs, unified diff,
│   │                           # sandbox / starter app generators
│   ├── forge-ai/               # AiProvider trait, Anthropic/OpenAI/Gemini/Compatible streaming
│   │                           # clients, keyring store, prompt builders, JSON extraction,
│   │                           # schema validation + self-repair loop
│   ├── forge-mcp/              # stdio MCP server + tools operating on a project folder
│   └── forge-app/              # native Windows GPUI app (gpui-kit = "1.1" only)
│       └── src/
│           ├── main.rs         # windows_subsystem in release, CLI / --mcp dispatch, window boot
│           ├── state.rs        # ForgeApp state, patch pipeline, AI orchestration, watcher
│           ├── shell.rs        # custom titlebar, toolbar, resizable dock workspace, command
│           │                   # palette, settings modal, actions + shortcuts, toasts
│           ├── renderer.rs     # zero-compile IR -> real gpui-kit widgets materializer
│           ├── canvas.rs       # pan/zoom stage, dot-grid, artboard, state matrix, inline edit,
│           │                   # selection context bar, interactive modal overlay
│           ├── inspector.rs    # direct-editing Inspector + token/icon pickers
│           ├── panels/         # Components, Layers Tree, Design Tokens editor, Insert Palette
│           ├── bottom_dock.rs  # AI Studio, syntax-highlighted code/diff viewer, Problems
│           ├── sandbox.rs      # async cargo check / cargo run runner + output streaming
│           ├── settings.rs     # %APPDATA%\GPUIForge\settings.json, keyring helpers, MCP config
│           ├── assets.rs       # composite Lucide asset source (default bundle + full catalog)
│           └── theme.rs        # studio chrome theme palette, token -> Hsla bridge + global theme sync
└── docs/                       # screenshots
```

Only `forge-app` depends on `gpui-kit = "1.1"` (never an independent `gpui` crate — a single
GPUI type identity). It enables the `inspector` and `syntect` features, and exposes an optional
`hot-reload` feature (`hot-reload = ["gpui-kit/hot-reload"]`).

---

## Requirements & quick start

- Windows 10/11 x64
- Rust stable (`rustup` — the checked-in `rust-toolchain.toml` pins `stable` with the MSVC target;
  `gpui-kit 1.1` needs a current toolchain)
- Network access for the first Cargo dependency fetch

```powershell
# Build
cargo build -p forge-app

# Run the studio (debug builds keep a console for logs; release is windows_subsystem = "windows")
cargo run -p forge-app

# Run with a specific project folder
cargo run -p forge-app -- --project C:\path\to\project

# Headless MCP server on a project folder
cargo run -p forge-app -- --mcp --project C:\path\to\project
# or the standalone binary
cargo run -p forge-mcp -- C:\path\to\project
```

On first launch without a project argument, GPUI Forge creates or opens the starter project at
`%APPDATA%\GPUIForge\projects\starter-project` and opens the **Dashboard** sample. The project
folder is plain JSON + tokens + generated Rust — you own every file.

### Verification gates

```powershell
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

Unit tests in `forge-core`, `forge-codegen`, `forge-ai` and `forge-mcp` cover JSON round-trips,
token resolution and presets, patch apply/reject/undo/redo inversion, validator and accessibility
checks, template validation, Rust codegen output, unified diffs, AI JSON extraction and
validation/self-repair (with a scripted mock provider), MCP JSON-RPC handling and file operations.

The codegen examples are handy during development:

```powershell
cargo run -p forge-codegen --example dump            # writes generated code + JSON to the scratch dir
cargo run -p forge-codegen --example sandbox_write -- C:\tmp\forge-sandbox
```

---

## The studio

### Top titlebar & toolbar

- Native custom titlebar (`gpui-kit` `TitleBar` with Windows minimize/maximize/close controls),
  app logo, project switcher (recent projects menu, **New Project…**, **Open Folder…**), breadcrumb
  (`project › Component`), Undo/Redo, Save, **Export Rust**, Settings.
- Toolbar: viewport presets (**Auto**, **Desktop 1440×900**, **Compact 1024×720**, **Panel 420×680**,
  **Modal 520×400**, **Custom** with editable W×H), zoom **− / + / Fit / percentage** (50%–200%),
  **Design / Interactive** toggle, **Reset state** in Interactive mode, State Simulator pills
  (**Default, Hover, Active, Disabled, Loading, Empty, Error**), **State matrix** toggle, Light/Dark
  toggle, active token preset shortcut, **Check Rust**, **Run Sandbox**, and dock collapse toggles.

> Zoom note: GPUI 0.3 has no public subtree transform, so zoom scales the artboard frame plus all
> token-derived lengths/typography/borders in the live renderer; `gpui-kit` control chrome keeps its
> native sizing. It is a best-effort design-time preview scale, while codegen always emits unscaled
> values.

### Left dock

- **Components** — project components (click to switch) plus the six starter templates, each with
  an **Add** action. New components can be created from the `+ New component` chip or command palette.
- **Layers** — searchable virtualized hierarchy with kind icons, click-to-select, visibility eye and
  lock toggles, root/duplicate/delete chips, drag rows to reorder/insert (including dropping
  `InsertDrag` items from the palette), and auto-expand-on-filter ancestors.
- **Tokens** — Design System editor: 5 built-in presets, semantic palette rows for the current
  mode (Light/Dark), typography families + size scale, spacing scale, radius scale, JSON export and
  file import.
- **Insert** — categorized palette of all 39 registered native `gpui-kit` kinds: click to insert
  into the selected container, or drag onto any container on the canvas / Layers row.

### Center stage — live native canvas

- Dot-grid pannable, zoomable stage framing the artboard (`document.name · W×H · zoom`).
- **Design mode:** each IR node is wrapped in a real GPUI element with a transparent interaction
  overlay: hover shows an outline and a `Hover · Kind · meta` readout in the context bar; click
  selects (Shift+click selects the parent); double-click a text/button node opens an inline text
  editor; `Enter` drills into the first child; `Esc` steps up. Selected nodes get an accent ring and
  the floating **context bar** above the canvas: `Kind · meta`, **AI refine**, **Duplicate**,
  **Wrap in VStack**, **Wrap in HStack**, **Delete**. Drop targets light up with an accent ring.
- **Interactive mode:** the exact same tree, but interactive widgets are backed by ephemeral live
  state: real `Input`/`Textarea`/`Select`/`Slider`/date pickers are instantiated with GPUI entities
  so focus rings, typing, dropdowns and keyboard entry work; checkboxes, switches, radio groups,
  tabs, lists and accordions update local preview state; table headers sort rows (with ↑/↓
  indicator), rows/cells toggle single or multi-select, and `Dialog`/`Popover` triggers open a
  native modal overlay while `Notification` triggers call `window.push_notification(...)`.
- **Simulator & state matrix:** selecting a state pill re-renders the tree with each node's
  `state_overrides` for that state applied (colors, opacity, text/icon overrides, hidden, disabled,
  loading, empty/error content replacement). The optional state matrix strip below the stage renders
  five mini artboards side-by-side for `Default`, `Hover`, `Disabled`, `Loading` and `Error`.

### Right dock — Inspector

Collapsible, context-sensitive sections. Every edit emits a `PatchOp` immediately through the
undo/redo stack:

- **Component** — rename component (also updates the exported struct name), state variable list
  with remove/add (`+ Add state var`).
- **Component & Props** — registry-driven fields per kind: text/multiline inputs, numeric fields,
  variant and size chips, searchable icon picker, boolean switches, option/table-row/section/tree
  JSON editors, list/label textareas, `ComponentRef` target chips, and `prop_overrides` (`key=value`
  lines).
- **Layout** — direction chips, visual **3×3 align/justify picker** plus Between/Around/Evenly/
  Stretch chips, gap token field, linked/unlinked **padding** and **margin** box-model editors,
  width/height sizing (`Hug`, `Fill`, `Fixed px`), min/max constraints, flex grow/shrink, overflow
  and wrap.
- **Appearance** — token pills for fill / text color / border color (click opens the semantic token
  picker with swatches and a raw hex/token override field), border width, radius, shadow level,
  opacity.
- **Typography** — family (`inherit`/`sans`/`mono`), size token, weight, line height, alignment,
  truncation.
- **State & Events** — per-state override editor (background/foreground/border tokens, opacity,
  text override, icon override, hide/force-disabled toggles, clear override), state bindings with
  kind-aware presets (`loading ← is_loading`, `checked ← is_checked`, `value ← text_value`, …),
  event handler stubs (`on_click`, `on_change`, `on_submit`, `on_row_click` with generated unique
  handler names).
- **Rust Preview Snippet** — read-only generated Rust for just the selected subtree.
- With no selection, the Inspector shows component-level info, state variables and a hint to select
  a node.

### Bottom dock

- **AI Studio** — mode chips (`Refine in place` / `Create new`), scope chips (`Whole component` /
  `Selected node`), provider/model readout, streaming transcript, quick-action chips
  (`Empty / Loading / Error states`, `Tighten spacing`, `Convert colors to tokens`,
  `Add a11y labels`, `Split into reusable`), prompt input + Send + `Ctrl+Enter`, friendly
  "No API key configured" onboarding with an **Open Settings** button, a failure panel with raw JSON
  viewer/copy, and **Keep / Revert / View diff** controls for the live AI preview.
- **Generated Rust** — tree-sitter/syntect syntax-highlighted `Editor` (read-only) with sub-tabs
  **generated.rs**, **ComponentDoc JSON**, **Theme Tokens RS**, and **Unified Diff** (the diff of the
  last AI refinement). Header shows the file path and line count; actions: **Copy**,
  **Copy Cargo.toml**, **Export Starter App**, **Write to Project**.
- **Problems / Compiler** — live IR validation (errors/warnings) + accessibility findings with
  click-to-select navigation, plus streamed `cargo check` / `cargo run` diagnostics and Sandbox
  build controls.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+S` | Save project (JSON IR, tokens, manifest, history snapshot) |
| `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` | Undo / Redo (typed inverse `PatchOp`s) |
| `Ctrl+D` | Duplicate selected node subtree |
| `Delete` | Remove selected node |
| `Ctrl+K` | Command palette (filters as you type, `Enter` runs) |
| `Ctrl+P` | Toggle Design / Interactive mode |
| `Ctrl+Enter` | Send AI prompt (also triggers from the prompt input) |
| `Enter` / `Esc` | Drill into child / close overlay or step selection up |
| `Ctrl+Shift+E` | Export Rust (`src/generated/`) |
| `Ctrl+Shift+M` | Toggle state matrix strip |
| `Ctrl+Shift+T` | Toggle Light/Dark theme |
| `Ctrl+Shift+B` | Run Sandbox `cargo check` |

Standard Windows text editing (`Ctrl+Insert`, `Shift+Insert`, `Shift+Delete`, `Ctrl+A`, copy/paste)
works inside inputs.

---

## Project format

A project is just a folder you own:

```text
my-gpui-project/
├── forge.json                 # metadata, viewport defaults, component index
├── tokens/
│   └── default.tokens.json    # light & dark semantic design tokens + scales
├── components/
│   ├── dashboard.json         # ComponentDoc IR (pretty, human-diffable JSON)
│   └── status_badge.json
├── src/generated/             # exported Rust (one module per component + theme.rs + mod.rs)
│   ├── mod.rs
│   ├── theme.rs
│   ├── dashboard.rs
│   └── status_badge.rs
├── src/                       # optional starter app (Cargo.toml, main.rs) when exported
└── .gpui-forge/
    ├── history/               # pre-change snapshots per component for AI/agent revert
    └── sandbox/               # generated minimal Cargo app for on-demand native compile
```

### Exported Rust guarantees

- Compiles cleanly against **`gpui-kit = "1.1"`** with zero studio dependencies (plus `jiff = "1"`
  when `DatePicker` nodes appear).
- Imports only what the component uses; re-exported theme palette `Palette::for_mode(cx.theme().mode)`,
  `theme::apply(cx)` token overrides, spacing/radius/font helpers.
- `pub struct <Name>` implementing `Render`; `pub fn new(window, cx)` builds real state entities
  (`InputState`, `TextareaState`, `SliderState`, `SelectState<SearchableVec<String>>`,
  `DatePickerState`); `#[derive(Clone)]` state fields from `state_vars` and `state_bindings`
  (`self.is_loading` wired into `Button::loading`, `Checkbox::checked`, `value` defaults, …);
  handler stubs with `// TODO: wire handler`; `accessibility_label` / `aria_label` on interactive
  controls; `TabBar`, `List` rows, table header sorting, and icon buttons produce real clickable
  `cx.listener(...)` closures.
- Unknown Lucide icon names are neutralized to a valid `IconName::Square` in codegen, and the
  validator reports them, so exported code always compiles even after hand-edited IR.
- `ComponentRef` nodes are inlined at export with `prop_overrides` applied to the referenced root
  (and cycle/dangling checks live in the validator).

Cargo dependency snippet (also available via **Copy Cargo.toml** in the Generated Rust tab):

```toml
[dependencies]
gpui-kit = "1.1"
jiff = "1"   # only needed when the project uses DatePicker
```

**Export Starter App** writes a minimal `Cargo.toml`, `src/main.rs` (opens a window hosting the
first component with the token theme applied and `Assets` registered) and `src/generated/`.

**Write to Project / Save** saves `forge.json`, `tokens/default.tokens.json`, all component JSON
files and `.gpui-forge/history/<timestamp>-save.json` snapshots, then exports to `src/generated/`.

### The sample project (first launch)

`Dashboard` (built from the *Data Table Dashboard* template) includes a header with Heading + Live
Tag + a `ComponentRef` to the reusable `StatusBadge` component (with a `prop_overrides` label),
Refresh/New project buttons (state bindings + events), three live stat `Card`s with `Progress`,
a search `Input`, `Select` status filter, filter `IconButton`, a sortable striped multi-select
`Table` with realistic rows, two `Alert`s, and a footer with an Export button. `StatusBadge` is a
reusable component you can insert into any other component from the Insert palette.

---

## Built-in registry (39 kinds)

Every kind has a single `ComponentSpec` in `forge-core::registry` driving schema/defaults,
Inspector fields, palette metadata, live renderer and codegen:

- **Layout:** `box`, `v_stack`, `h_stack`, `scroll_area`, `divider`, `card`, `resizable_split`,
  `tab_bar`
- **Typography & Display:** `label`, `heading`, `text` (Markdown-lite paragraphs/headings/bullets),
  `badge`/Tag, `avatar`, `icon` (Lucide, 1,800+ verified variants), `progress`, `skeleton`,
  `empty_state`
- **Inputs & Actions:** `button`, `icon_button`, `input`, `textarea`, `checkbox`, `switch`,
  `radio_group`, `select`, `slider`, `number_input`, `date_picker` (jiff), `tooltip`
- **Data & Overlays:** `table`, `list`, `tree`, `accordion`, `alert`, `dialog`, `notification`,
  `popover`, `chart` (native bar primitive + `canvas`/`PathBuilder` line & area primitive — GPUI's
  chart plot API is not used, keeping the fallback fully native and dependency-free)
- **Composition:** `component_ref` (`target_id` + `prop_overrides`) for nesting user-created
  components

Component kinds, `Props`, `Layout`, `Style`, `StateOverride` and `PatchOp` use strict serde
(`deny_unknown_fields` + defaults) so invalid AI or agent edits fail loudly with exact schema errors.

### Design tokens

`DesignTokens` contain light & dark `SemanticColors` (`bg.canvas`, `bg.surface`, `bg.elevated`,
`bg.muted`, `bg.accent`, `fg.primary`, `fg.secondary`, `fg.muted`, `fg.on_accent`, `accent.default`,
`accent.hover`, `accent.active`, `danger.*`, `success.*`, `warning.*`, `info.*`, `border.default`,
`border.strong`, `ring.default`, `chart.1`–`chart.5`), spacing scale (`space.xs`…`space.3xl`),
radius scale (`radius.none`…`radius.full`) and typography (sans/mono families + `font.xs`…`font.3xl`).
Node values reference token names first (e.g. `"bg.surface"`, `"space.md"`, `"radius.lg"`, `"font.md"`)
or raw `#rrggbb[aa]` / `px` overrides.

Presets: `neutral_mono` (*Monochrome*, the starter default), `shadcn_slate` (*Shadcn Slate*),
`high_contrast_dev` (*High-Contrast Dev*), `warm_editorial` (*Warm Editorial*),
`compact_windows_utility` (*Compact Windows Utility*).

### Patch operations

`forge-core::patch::PatchOp` (`#[serde(tag = "op", rename_all = "snake_case")]`):

`insert_node`, `update_props`, `update_layout`, `update_style`, `replace_subtree`, `move_node`,
`remove_node`, `update_token` (RFC 7386 merge patch with exact inverse), `add_state_var`,
`remove_state_var`, `update_node_meta`, `rename_component`, `set_state_override`,
`set_state_bindings`, `set_events`.

`apply_ops` is atomic: on the first failure it rolls back already-applied ops in reverse and returns
a structured `PatchError` with the op index and message. Each inverse is computed exactly (including
removed subtrees, move parent/index, full previous Props/Layout/Style, token diffs) so undo/redo is
lossless.

### Validation & accessibility audit

The validator reports structured issues (`severity`, `code`, `message`, `component`, `node_id`)
including: empty/invalid component names, duplicate node ids/names/component names, children on
non-container kinds, unknown color/length/icon references, invalid numeric ranges (opacity, border
width, font weight, slider min/max, row width mismatch, selection index out of range, invalid dates,
chart label/value mismatch), dangling or cyclic `ComponentRef`s, unused props, low-contrast token
pairs, and missing accessible labels on interactive controls / table captions / icons.

---

## AI Studio

- **Providers:** Anthropic Messages API (`/v1/messages`, SSE `content_block_delta`), OpenAI Chat
  Completions (`/chat/completions`, SSE), Google Gemini
  (`/v1beta/models/{model}:streamGenerateContent?alt=sse`), and OpenAI-compatible custom endpoints
  (default base URL `http://localhost:11434/v1`, key optional). Configurable model, base URL,
  max tokens and temperature live in Settings.
- **Storage:** API keys are stored only in Windows Credential Manager via `keyring`
  (service `GPUIForge`, account `api-key:anthropic|openai|gemini|open_ai_compatible`). Project
  folders and `settings.json` never contain keys. Settings JSON lives at
  `%APPDATA%\GPUIForge\settings.json` (AI config, recent projects, theme mode, state-matrix pref).
- **Create from Prompt:** sends the instruction + active design-token summary + compact registry
  catalog (kind, category, accepts_children, Inspector field controls, options, icon notes, token
  names) and expects `{"summary": "...", "component": ComponentDoc}` (raw `ComponentDoc` also
  accepted). Component names/ids are de-duplicated on import; validation errors feed an automatic
  repair loop (up to 2 retries) before surfacing a failure with raw JSON.
- **Refine in Place (patch-first):** sends the full `ComponentDoc` JSON — or just the selected
  subtree plus parent id when scoped to selection — and expects
  `{"summary": "...", "ops": [PatchOp…]}`. Responses are parsed, validated on a clone via
  `validate_ops` with the same self-repair loop, then applied through the undo/redo stack with a
  live preview and **Keep / Revert** controls. The unified diff of the last refinement is shown in
  the Code tab's Diff view. The AI never regenerates the whole screen for a detail change.
- **Streaming:** deltas stream into the AI Studio transcript while the task runs on a background
  thread; the UI stays responsive and errors are surfaced as structured messages.

---

## Local coding agents & MCP

- Run `gpui-forge --mcp --project <folder>` (or `forge-mcp <folder>`). The server speaks
  newline-delimited JSON-RPC 2.0 over stdio, implements `initialize`, `notifications/initialized`,
  `ping`, `tools/list`, `tools/call`, and exposes:
  - `list_components` — component ids/names/descriptions/node counts/state var counts
  - `get_component { name }` — full `ComponentDoc` JSON (name or uuid)
  - `get_tokens` — project `DesignTokens` JSON
  - `apply_patch { component, ops, summary? }` — validates/applies `PatchOp`s atomically, writes
    changed tokens and component JSON, saves a pre-change history snapshot; errors are returned as
    `isError: true` and nothing is written
  - `export_rust { write? }` — deterministic gpui-kit Rust + `theme.rs` into `src/generated/`
    (or returned inline with `write: false`)
  - `validate_project` — validation + accessibility findings and counts
- **Settings → Copy MCP Config** produces a ready-to-paste JSON snippet:

```json
{
  "mcpServers": {
    "gpui-forge": {
      "command": "C:\\path\\to\\gpui-forge.exe",
      "args": ["--mcp", "--project", "C:\\path\\to\\project"]
    }
  }
}
```

- The studio watches the open project folder recursively with `notify` (debounced) and reloads the
  live canvas when JSON IR or tokens change on disk — whether written by Claude Code, Codex, Cursor,
  Gemini CLI or MCP `apply_patch`. External edits are compared against in-memory state to avoid
  redundant reloads from the studio's own saves.

---

## Sandbox build

- **Check Rust / Run Sandbox** (toolbar, Problems panel, command palette) regenerates
  `.gpui-forge/sandbox/` (Cargo.toml pinned to `gpui-kit 1.1` with `inspector` + `syntect` features
  and `jiff`, `src/main.rs` hosting the first component, and `src/generated/*`) and runs
  `cargo check` or `cargo run` on a background thread using a Tokio current-thread runtime,
  streaming stdout/stderr line-by-line into the Problems panel.
- Builds share `%LOCALAPPDATA%\GPUIForge\sandbox-target` so dependencies compile once across
  projects; subsequent checks are incremental. A `cargo run` opens the exported native app window
  for manual verification.
- Verified during development: exported `Dashboard` + `StatusBadge`, all six templates, and an
  all-widgets kitchen-sink document compile cleanly against real `gpui-kit 1.1` via `cargo check`.

---

## Notes & limitations

- GPUI 0.3 does not expose arbitrary subtree transforms, so canvas zoom scales the artboard frame
  and token-derived layout/typography/borders in the renderer; native `gpui-kit` controls keep their
  standard chrome sizing at non-100% zoom.
- `Dialog`/`Popover`/`Notification` are exported with real `gpui-kit` `Dialog`/`Popover`/`Notification`
  wiring; on the live canvas, Interactive mode uses a native GPUI modal overlay and
  `window.push_notification` so the behavior is testable without leaving the studio.
- `ResizableSplit` renders children with a native separator in the preview/export; interactive
  drag-resizing of that split is left as a wiring TODO in exported code.
- AI features without a configured key remain fully usable in onboarding mode; no network calls
  happen until you add a key in Settings.
