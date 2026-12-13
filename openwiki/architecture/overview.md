---
type: "Reference"
title: "Architecture overview"
description: "Layered module graph and invariants of the claudebar binary: model → render → segment → themes/styles, the single-render-path invariant, render-composition sub-layers (writer/bar/width/float), auto-layout, and tui feature gating."
tags: [architecture, render, segments, themes, feature-gating]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:19:34.701Z
sources:
  - id: openwiki-source-886fbb2336c3635ef8adb3c3
    resource: repo://.github/workflows/rust.yml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-f8dfbb6a10fc50e65133b3f7
    resource: repo://src/render/bar.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-ae1cea23e3748175b7a74fdf
    resource: repo://src/render/width.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-0700af36d25875a20e6db044
    resource: repo://src/segment/git.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-f1010f412e64365e722e378c
    resource: repo://src/tui/preview.rs
  - id: openwiki-source-0ecba5538b5fd9860f10332f
    resource: repo://src/update.rs
generated: { by: "opencode", at: "2026-12-13T18:19:34.701Z" }
---

# Architecture overview

## Layout model

claudebar is a single binary with a layered module graph:

```text
main.rs / cli.rs          argument parse, stdin read, now() injection
        │
        ▼
model/                    InputData, Config, SegmentKind, Thresholds,
                          Theme, Style, Coerce<T>
        │
        ▼
render/                   render_line / render_sample / render_with → shared compositor
   │   ├─ writer.rs       SegmentWriter — the single place segments emit
   │   │                  colored, glyph-decorated text
   │   ├─ bar.rs          write_bar / write_bar_dots progress bars
   │   ├─ width.rs        visible_width (ANSI-stripping column count)
   │   └─ float.rs        best-effort plain-text side file (emit_float)
   ▼
segment/                  Segment trait; 11 selectable implementations
   │                      (injected context; live segments can use local state)
   ▼
themes/ styles/           name → value registries (16 themes, 8 styles)
```

The TUI (`src/tui/`, feature-gated) depends on the same `model` and `render`
layers: the preview calls `render_with` with fixture input and disables live
state writes. Sample input and live state can differ.

## Render-composition sub-layers

`render/mod.rs` declares four composition helpers that segments build on:

- **`writer.rs`** — [`SegmentWriter`](repo://src/render/writer.rs) is the single
  place a segment emits colored, glyph-decorated text. A segment never embeds a
  raw ANSI code, never hardcodes a theme color, and never decides whether icons
  render; the active theme × style does the rest. Nested `colored_with` spans
  restore the innermost open color instead of leaving trailing text at the
  terminal default.
- **`bar.rs`** — `write_bar` appends a self-colored `width`-cell bar for `pct`
  percent, and `write_bar_dots` a quarter-resolution variant using a 5-level
  `levels` array; both clamp over-limit percentages and guarantee at least one
  filled cell when `pct > 0`.
- **`width.rs`** — `visible_width(s)` uses the float readout's shared ANSI
  stripper, then counts terminal columns with `unicode-width`.
- **`float.rs`** — `emit_float` writes a one-line ANSI-free summary of the
  selected segments to a file (e.g. for tmux / menu-bar piping). It is a
  best-effort side effect of the status render: any I/O error is silently
  swallowed so a float failure can never break the status line.

## Single-render-path invariant

`render_line(input, cfg, now)` is the **only** entrypoint for the hook output.
It resolves the configured theme/style/`$HOME`, reads any cached update
version, builds a `RenderCtx`, and delegates to `render_resolved`, which
dispatches to one of two compositors. The TUI preview
([`src/tui/preview.rs`](repo://src/tui/preview.rs)) calls `render_with` directly
with already-resolved theme/style and fixed `now` (`FIXED_NOW`) and home
(`PREVIEW_HOME`). `render_sample` also uses the shared compositor, resolving
theme and style from the config for CLI sample output.

`render_line` also triggers the float readout side effect when
`cfg.thresholds.float` is set; `render_with` (used by the TUI and tests) does
not — it only builds the status line.

## Segments

Each segment is a zero-sized struct implementing the `Segment` trait:

```rust
fn render(&self, ctx: &RenderCtx, out: &mut SegmentWriter) -> bool
```

- Returns `true` if it emitted anything, `false` to skip (e.g. no git repo,
  zero cost, no dev context).
- Segments never know about their neighbors; separators are inserted by the
  composition layer only between two non-empty segments.
- `RenderCtx` carries `now`, home, timezone offset and any newer update
  version. The live render reads the update cache once. Git and the opt-in
  stateful segments have their own process or filesystem interactions.
- `SegmentKind::ALL` enumerates **11** selectable segments (Directory, Git, Model,
  Context, RateLimits, DevContext, Cost, Lines, Duration, Burn, Clock);
  `DEFAULT` contains eight segments. The compositor appends the
  update notice automatically if a newer version is known.

## Layout: fixed vs auto

`render_resolved` selects the compositor from `cfg.thresholds.layout`:

- **fixed** — `render_fixed` writes every enabled segment in order onto a single
  line, inserting separators between non-empty segments and skipping empty ones
  (the default).
- **auto** — `render_auto` is the responsive layout: it renders each segment
  into its own `String`, drops empty ones, then greedily packs segments onto up
  to `max_lines` lines using `visible_width`. A wide segment or the last allowed
  line can exceed the target width. Terminal width comes from `$COLUMNS`, then
  `stty size`, else 0 (unknown terminal), which disables wrapping and falls
  back to a single line.

## Feature gating

The `tui` feature (default-on) adds `ratatui`/`crossterm`/`ansi-to-tui` and the
whole `src/tui/` module (`lib.rs`). These dependencies are optional. `cargo build
--no-default-features` produces a **render-only hook** with no TUI dependency —
the render/float/hook path must stay TUI-free. `claudebar config` without the
feature exits 1 with a message pointing at the TOML config. This is declared in
`Cargo.toml` (`features`/optional deps); CI tests both feature configurations.

## Data flow (render subcommand)

<!-- openwiki: mermaid below restored after rephrasing the Coerce<T> label that previously failed to parse. -->
```mermaid
sequenceDiagram
    participant CC as Claude Code
    participant CB as claudebar
    CC->>CB: render (JSON session state on stdin)
    CB->>CB: InputData::parse (infallible, Coerce type-coercion)
    CB->>CB: Config::load (TOML, defaults on missing)
    CB->>CB: render_line: resolve theme/style, inject now/home
    CB->>CB: render_resolved: fixed or auto layout
    CB->>CB: iterate segments via SegmentWriter
    CB->>CC: ANSI status line on stdout
```

A side effect: `render_line` calls `float::emit_float` when `thresholds.float`
is enabled (best-effort plain-text file; see
[Cross-session state](../systems/cross-session-state.md)).

## Key architectural constraints

- **Threading:** none — single-threaded render and TUI event loop. The only
  concurrency is the background update check, which spawns a detached child and
  never blocks the render.
- **Global state:** none — theme/style registries return owned values; `App` in
  the TUI holds all mutable configurator state.
- **Forgiving parse:** `InputData::parse` defaults an unreadable JSON payload;
  numeric inputs of the wrong type generally degrade to `None`.
- **External I/O:** live rendering can use git, terminal width detection,
  caches, and the optional float file. Network checks run in a child
  (`update --check`) with daily backoff, outside the foreground render.
- **Deterministic tests:** `now`/`home`/`tz_offset` injection makes every
  render reproducible; golden snapshots (`tests/render_golden.rs`) pin exact
  output across the theme × style matrix.

## What to watch out for

- Do not add a second render path; extend `render_resolved` and the
  `Segment` trait.
- Keep the render/float/hook path free of `tui`-feature dependencies.
- When adding a segment: enum variant + label + `as_segment` wiring + module +
  writer conventions + unit tests + golden coverage (see
  [Segments](../concepts/segments.md)).
