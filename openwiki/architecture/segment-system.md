---
type: architecture-guide
title: Segment system
description: The Segment trait, RenderCtx, and SegmentKind registry that bind every status segment to the render pipeline — the seam a new segment implements, the separator/emission contract, and how a new SegmentKind gets wired from enum to renderer.
tags: [architecture, segments, rendering, extension-point, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-0700af36d25875a20e6db044
    resource: repo://src/segment/git.rs
  - id: openwiki-source-5bbd145b1c6fe30cc93223a1
    resource: repo://src/segment/limit_sync.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-d498d54938db40c967e5c84b
    resource: repo://src/tui/app.rs
  - id: openwiki-source-a6fdc4ded58d02706bae607e
    resource: repo://src/tui/ui.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Segment system

The segment system is the seam between *data* and *display*: each status
segment is a zero-sized implementation of the `Segment` trait that reads a
`RenderCtx` and writes into a `SegmentWriter`, returning `true` iff it emitted
anything. A `SegmentKind` registry binds those implementations to the user
config (kebab-case names, order, defaults) and to the render pipeline's
composition loop. The whole contract is stated at the top of
[`src/segment/mod.rs`](repo://src/segment/mod.rs#L1-L14):

> Segments never know their neighbors, never emit a separator, and never embed
> a raw color — they read `ctx.theme` / `ctx.style` through the writer.

Everything else — which segments are enabled, their order, the separators
between them, layout and wrapping, and live side effects — belongs to the
composer in `src/render` (see
[the render pipeline](render-pipeline.md)). The TUI, the CLI preview, the float
readout, and the live hook all reuse the same `Segment` implementations, so no
second render code path can diverge.

## The Segment seam

```mermaid
classDiagram
    class RenderCtx {
        +input: &InputData
        +theme: &Theme
        +style: &Style
        +th: &Thresholds
        +now: i64
        +home: Option<&str>
        +tz_offset_seconds: i32
        +update: Option<Version>
    }
    class Segment {
        <<trait>>
        +render(ctx: RenderCtx, out: SegmentWriter) bool
    }
    class SegmentWriter {
        +colored(color, text)
        +colored_with(color, f)
        +colored_fmt(color, args)
        +dim(text)
        +icon(glyph)
        +raw(text)
        +raw_fmt(args)
        +bar_pct(pct, width, color)
        +window_gap()
        +as_str() str
    }
    class SegmentKind {
        <<enum kebab-case>>
        +ALL: 11 canonical members
        +DEFAULT: 8 bash-parity members
        +from_kebab(s) Option<SegmentKind>
        +as_segment() &'static dyn Segment
        +label() &'static str
    }

    Segment --> RenderCtx : reads
    Segment --> SegmentWriter : writes
    SegmentKind ..> Segment : as_segment resolves
    SegmentKind --> SegmentKind : ALL / DEFAULT are const arrays of it
```

The seam is deliberately narrow: a segment is a struct (conventionally
zero-sized, e.g. `pub struct Git;`) implementing
`fn render(&self, ctx: &RenderCtx, out: &mut SegmentWriter) -> bool`
([`src/segment/mod.rs`](repo://src/segment/mod.rs#L49-L62)). The bool is the
**emission contract**: return `true` iff anything was written, so the composer
knows whether to place a separator before the next segment. An empty or absent
segment returns `false` and is skipped — taking its separator with it.

### RenderCtx: everything injected, nothing ambient

`RenderCtx` carries everything a segment may need
([`src/segment/mod.rs`](repo://src/segment/mod.rs#L20-L47)):

| Field | Meaning |
|---|---|
| `input: &InputData` | The parsed Claude Code hook JSON — the segment's data source |
| `theme: &Theme` | Resolved palette; segments read colors like `theme.model`, `theme.dim` |
| `style: &Style` | Separator, glyph set, icon toggle, bar characters |
| `th: &Thresholds` | Numeric knobs: `warn`/`crit`, `bar_width`, `clock_mode`, `burn_lookback`, `cost_decimals`, `limit_sync` |
| `now: i64` | Current time in epoch seconds (for reset countdowns) |
| `home: Option<&str>` | `$HOME`, for path abbreviation |
| `tz_offset_seconds: i32` | Local timezone offset in seconds east of UTC; `0` = UTC fallback |
| `update: Option<Version>` | A cached release newer than the running binary, read once per render |

The last four are **injected, never read from the ambient environment inside a
segment**: a segment must not call the system clock, read `$HOME`, or probe the
timezone itself, so rendering is deterministic and testable — the TUI preview
(which passes fixed values) cannot diverge from the live hook (which resolves
them once in `render_configured`). `now` and `tz_offset_seconds` also feed the
only place segments legitimately do I/O: the live `Burn` and `RateLimits`
renderers that record cache samples keyed to `ctx.now` (see
[side effects in the render pipeline](render-pipeline.md)).

### The emission contract

All colored, glyph-decorated output flows through `SegmentWriter`, the single
emission point ([`src/render/writer.rs`](repo://src/render/writer.rs#L1-L8)):

- `colored(color, text)` — text in `color`, terminated by a reset; text is
  emitted verbatim, so callers pre-sanitize host-provided strings with
  `crate::sanitize::strip_control` (terminal-injection hardening).
- `colored_with(color, f)` / `colored_fmt(color, args)` — composed/format
  variants that avoid throwaway `String` allocations. `colored_with` tracks the
  innermost open span so a nested `icon()` or nested `colored_with` restores the
  enclosing color instead of leaving trailing text at the terminal default.
- `dim(text)` — a run in the theme's dim color (secondary symbols).
- `icon(glyph)` — a leading dim glyph followed by a space, but only when the
  style enables icons; with icons off it is a no-op, so minimal/ASCII styles
  drop glyphs without per-segment branching.
- `raw(text)` / `raw_fmt(args)` — raw already-formed text (e.g. a separating
  space inside a segment).
- `bar_pct(pct, width, color)` — a progress bar plus its percentage, owning the
  bar-to-percent gap convention in one place.
- `window_gap()` — a dim-colored intra-segment separator (rate-limits' 5h/weekly
  gauges), deliberately lighter than the composer's inter-segment separator so
  the pair reads as one grouped unit.
- `as_str()` — the accumulated segment body.

Because of this, **a segment never embeds a raw ANSI code, never hardcodes a
theme color, and never decides whether icons render** — the active theme ×
style does the rest. Represented segments such as `Git`, `Model`, `Context`,
`RateLimits`, and `Burn` each carry a documented per-segment contract (input
fields read, threshold gates, glyphs and theme slots used, when to return
`false`); those contracts are catalogued in
[the segments catalog](../concepts/segments-catalog.md).

## SegmentKind: the registry

`SegmentKind` is the serde enum that names segments in the user config and
resolves them to implementations. It lives in `src/model/config.rs` because the
config's `segments: Vec<SegmentKind>` encodes both *which* segments are enabled
(presence) and their *render order*
([`src/model/config.rs`](repo://src/model/config.rs#L15-L60)):

- `#[serde(rename_all = "kebab-case")]` — config files and `float_segments`
  spell segments as `rate-limits`, `dev-context`, `update-notice`.
- **`SegmentKind::ALL`** — the canonical order of the **11 renderable
  segments**: `Directory`, `Git`, `Model`, `Context`, `RateLimits`,
  `DevContext`, `Cost`, `Lines`, `Duration`, `Burn`, `Clock`. `ALL` is the
  registry invariant: every member must resolve to a live implementation (see
  below). The TUI lists and orders segments by it
  ([`src/tui/app.rs`](repo://src/tui/app.rs#L187-L195)), and the CLI `list
  --list-segments` listing and `sync` migration walk it
  ([`src/main.rs`](repo://src/main.rs#L367-L376),
  [`src/main.rs`](repo://src/main.rs#L424-L452)).
- **`SegmentKind::DEFAULT`** — the **8 default segments** `Directory`, `Git`,
  `Model`, `Context`, `Lines`, `RateLimits`, `Cost`, `Duration`, mirroring the
  bash statusline's segment order (with `lines` placed between `context` and
  `rate-limits`). It deliberately differs from `ALL`; the parity with the bash
  layout is pinned by the `default_matches_bash_layout` test
  ([`src/model/config.rs`](repo://src/model/config.rs#L255-L263)).
- **`UpdateNotice`** — retained for reading existing configurations, but never
  part of a user's list: the notice is automatic and appended at render time
  (see below).

### Name resolution

`from_kebab(s)` parses a kebab-case name into a `SegmentKind` by deserializing
`"\"{s}\""` as a JSON string, which reuses serde's `rename_all = "kebab-case"`
mapping — the name table lives in one place. The float readout reuses the same
trick for its `float_segments` list, so unknown names are silently dropped
([`src/render/float.rs`](repo://src/render/float.rs#L74-L91)).

`label()` is the human-readable name for the TUI segment list and the CLI
listing ([`src/model/config.rs`](repo://src/model/config.rs#L62-L78)); the TUI's
toggle/help text and the `sync` migration messages render it
([`src/tui/ui.rs`](repo://src/tui/ui.rs#L366-L372),
[`src/main.rs`](repo://src/main.rs#L451)).

### Resolution to implementations

`as_segment(self)` matches every variant to a zero-sized `Segment`
implementation and returns `&'static dyn Segment`
([`src/segment/mod.rs`](repo://src/segment/mod.rs#L64-L83)). The render
pipeline calls it per configured segment; the float readout calls it directly
for each named float segment.

Two segments deviate from plain `as_segment().render(...)`: `Burn` and
`RateLimits` implement an extra `render_mode(ctx, out, live)` and are matched
specially in `render_segment`, so that the pure preview/TUI path skips their
live recording side effects while still rendering
([`src/render/mod.rs`](repo://src/render/mod.rs#L99-L107)). Every other kind
renders identically live and pure.

### The every_kind_resolves guard

`every_kind_resolves_and_renders_empty_input` in
[`src/segment/mod.rs`](repo://src/segment/mod.rs#L87-L103) iterates
`SegmentKind::ALL`, resolves each via `as_segment`, and renders it against
`InputData::default()` with a real theme/style and `now: 0`. A new variant that
is never wired into `as_segment` — or one that panics on missing data — fails
here, so the registry invariant is enforced by a test rather than convention.

## How a new segment gets wired

Adding a segment touches exactly these places, and the `every_kind_resolves`
test guards the wiring:

1. **Implementation** — add `src/segment/<name>.rs` with a struct
   implementing `Segment::render` (plus `pub mod <name>;` in
   `src/segment/mod.rs`). All emission goes through `SegmentWriter`; read
   `ctx.input` and `ctx.th`, never the environment.
2. **Enum variant** — add the variant to `SegmentKind`. Serde's kebab-case
   rename derives the config spelling automatically.
3. **Registry lists** — add it to `SegmentKind::ALL` (canonical order) and, if
   it should ship enabled, to `SegmentKind::DEFAULT`.
4. **Resolution** — add the `SegmentKind::<Name> => &<name>::<Name>` arm to
   `as_segment`.
5. **Label** — add the human label to `label()` for the TUI and CLI.
6. **Optional: live/pure split** — if the segment records samples or syncs
   state only on the live hook (like `Burn` and `RateLimits`), give it a
   `render_mode(ctx, out, live)` and add a `(kind, live)` arm in
   `render_segment`; the default is the pure path.

Wiring is also *discovered* by the registry: the TUI lists disabled segments in
`ALL` order, `claudebar list --list-segments` prints every `ALL` member with its kebab name
and a `[default]` mark, and `claudebar sync` inserts missing `ALL` segments at
their canonical position relative to already-configured neighbors
([`src/main.rs`](repo://src/main.rs#L424-L452)).

## The separator/emission contract with the composer

The composer (`render_fixed`, `render_auto`) is where ordering, separators, and
layout live ([`src/render/mod.rs`](repo://src/render/mod.rs#L129-L211)):

- Each segment renders into **its own** `SegmentWriter`; the composer joins the
  accumulated bodies.
- A separator is inserted **only between two adjacent segments that both
  emitted something** — the bool return plus `!w.is_empty()` decides; an
  empty/absent segment takes its separator with it.
- The separator itself is `" " + glyph (painted in `theme.separator`) + " "` for
  non-empty styles, or a single space for the lean style's empty glyph
  ([`src/render/mod.rs`](repo://src/render/mod.rs#L254-L274)). Segments never
  emit it — that is the composer's exclusive job.
- `UpdateNotice` is filtered out of the configured list and appended
  automatically at the end, so a legacy config entry never duplicates the
  automatic notice.

## Invariants segment authors must respect

1. **Never know neighbors** — no segment reads or writes another segment's
   state; each renders from `ctx` alone and returns a bool.
2. **Never emit a separator** — inter-segment separators belong to the
   composer. The closest a segment gets is `window_gap()`, a deliberately
   dimmer intra-segment join.
3. **Never embed a raw color** — all color goes through `SegmentWriter`
   methods with theme slots (`theme.model`, `theme.bar_warn`, ...); no ANSI
   codes, no hardcoded palettes.
4. **Never read the ambient environment** — `now`, `home`, and
   `tz_offset_seconds` are injected via `RenderCtx`; a segment that reads the
   clock or `$HOME` itself would make the TUI preview diverge from the live
   hook and break the deterministic-render tests.

The one sanctioned exception to "no I/O" is live-mode side effects inside
`Burn`/`RateLimits` (sample/sync writes), and those are gated on the `live`
flag so the pure render path stays deterministic
([`src/segment/burn.rs`](repo://src/segment/burn.rs#L36-L59),
[`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L104-L148)).

## Failure semantics

- A segment with absent data returns `false` and is skipped with its separator.
- Host-provided strings (`cwd`, git branch, model name, effort level) are
  control-stripped before emission to block terminal injection
  ([`src/sanitize.rs`](repo://src/sanitize.rs#L1-L12)).
- Segment cache I/O (burn samples, rate-limit sync) is best-effort: filesystem
  errors are swallowed and never break rendering
  ([`src/segment/limit_sync.rs`](repo://src/segment/limit_sync.rs#L35-L40)).
- The `every_kind_resolves` test catches unwired or panicking variants on empty
  input before they reach users.

## Extension points

- **New segment** — the six wiring steps above; the registry and the
  `every_kind_resolves` test make a partially-wired segment fail loudly.
- **New theme or style** — registered in the theme/style registries and
  selected by name; `SegmentWriter` reads colors/glyphs from them, so no
  segment needs to change.
- **Live/pure divergence** — a segment that must behave differently on the
  live hook vs the preview implements `render_mode` and is matched in
  `render_segment`, keeping `render_with` fully pure.
