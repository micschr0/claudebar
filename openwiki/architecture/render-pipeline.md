---
type: architecture-guide
title: Render pipeline (hot path)
description: The end-to-end flow that turns Claude Code hook JSON on stdin into an ANSI status line and an optional plain-text float file — render_line vs render_sample vs render_with, fixed vs auto layout, SegmentWriter emission, width computation, and where live side effects happen.
tags: [architecture, rendering, hot-path, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:04:31.708Z
sources:
  - id: openwiki-source-6676bf05b7330b243f0ed91f
    resource: repo://src/model/palette.rs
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
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-f2f421f1f8e75ffcc5953da6
    resource: repo://src/segment/clock.rs
  - id: openwiki-source-0700af36d25875a20e6db044
    resource: repo://src/segment/git.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-5d948000f74b098b1187bdc9
    resource: repo://src/segment/update_notice.rs
  - id: openwiki-source-c5d0aaf913f55a00eb2e5796
    resource: repo://src/styles/mod.rs
  - id: openwiki-source-079dcbc1bf8b946f21372942
    resource: repo://src/themes/mod.rs
  - id: openwiki-source-f1010f412e64365e722e378c
    resource: repo://src/tui/preview.rs
  - id: openwiki-source-0ecba5538b5fd9860f10332f
    resource: repo://src/update.rs
  - id: openwiki-source-d6e43e19ed4d1ddc97fba7dc
    resource: repo://tests/render_golden.rs
generated: { by: "opencode", at: "2026-12-13T18:04:31.708Z" }
---

# Render pipeline (hot path)

The render pipeline is the core hot path: it consumes the JSON Claude Code
writes to the hook's stdin and emits a single Powerline-style status line, plus
an optional plain-text "float" file for piping into tmux or a menu-bar app. It
is central to any behavior-preserving change because **it is where live side
effects happen** — burn sampling, cross-session rate-limit sync, update checks,
and the float write — and where the composition rules (separators, layout,
wrapping, width) live.

## The shared composition

`src/render` and `src/segment` together build one status line. Segments never
know their neighbors, never emit a separator, and never embed a raw color; the
composer owns ordering, separators, layout, and width. The TUI configurator
builds on the same composition (`render_sample`/`render_with`), so a live
preview cannot diverge from what the hook emits ([`src/render/mod.rs`](repo://src/render/mod.rs#L1-L14)).

### render_line vs render_sample vs render_with

These entrypoints share composition and differ in how they resolve inputs and
whether live side effects run:

- `render_line` — the live hook path. Renders the full status line, spawns a
  background update check when one is due, and emits the float file if enabled.
- `render_sample` — renders sample input with the configured theme/style but
  **without** recording burn samples, syncing rate limits, launching an update
  check, or writing the float. Used for the CLI `smoke`/preview path.
- `render_with` — takes resolved theme, style, `now`, home, timezone offset
  and update state. It skips live writes and refreshes. The Git segment,
  auto-layout width and Burn history can still consult the local environment.

Both `render_line` and `render_sample` funnel through `render_configured`,
which resolves the theme/style, reads `$HOME` and the timezone offset, and — in
live mode only — reads the update cache, kicks off a background refresh, and
emits the float ([`src/render/mod.rs`](repo://src/render/mod.rs#L17-L67)).
`render_with` skips all of that and calls `render_resolved` directly.

### RenderCtx: injecting determinism

Everything a segment needs travels in a `RenderCtx`: the parsed input, the
resolved theme and style, thresholds, `now` (epoch seconds, injected), `$HOME`
(for path abbreviation), the local timezone offset, and the cached update
version. **`now`, `home`, and `tz_offset` are injected, never read from the
environment inside a segment**, so rendering is deterministic and testable —
segments can't depend on ambient clock/`$HOME` state that would change between
the live hook and the TUI preview ([`src/segment/mod.rs`](repo://src/segment/mod.rs#L20-L47)).

## Entry: from stdin to one line

The hook binary reads all of stdin, parses it, resolves config, and prints one
line. `run_render` reads stdin to a string, calls `InputData::parse`, resolves
config (applying `--theme`/`--style`/`--segments` overrides), computes `now`
from the system clock, and prints `render_line` output ([`src/main.rs`](repo://src/main.rs#L93-L110)).

`resolve_config` loads the user TOML (or defaults), warns on stderr when the
config file exists but is malformed, and applies theme/style/segment overrides;
unknown theme/style names fall back to `tokyo-night`/`powerline` with a warning,
and unknown segment names are dropped with a warning ([`src/main.rs`](repo://src/main.rs#L25-L68)).

### Infallible input parsing

`InputData::parse` deserializes the hook JSON and falls back to
`InputData::default()` on any failure, so a render still happens on bad input.
Every numeric field is wrapped in `Coerce`, a forgiving deserializer that
degrades *that one field* to `None` when the JSON value is wrong-typed or
unparseable, mirroring jq's `tonumber? // <default>`. A malformed *token* (e.g.
`1e400`) is still a hard serde error and falls back to empty input; only
well-formed-but-wrong-typed values degrade per-field ([`src/model/input.rs`](repo://src/model/input.rs#L1-L18), [`src/model/input.rs`](repo://src/model/input.rs#L224-L233)).

```mermaid
sequenceDiagram
    participant Hook as Claude Code hook
    participant Bin as claudebar binary (run_render)
    participant Parse as InputData::parse
    participant Cfg as resolve_config
    participant Render as render_line → render_configured
    participant Seg as segments (SegmentWriter)
    participant Side as side effects

    Hook->>Bin: session JSON on stdin
    Bin->>Parse: InputData::parse(&buf)
    Bin->>Cfg: resolve_config(cli) — theme/style/segment overrides
    Bin->>Render: render_line(input, cfg, now)
    Render->>Side: read update cache, refresh_in_background
    Render->>Seg: render_resolved → render_fixed / render_auto
    Seg-->>Render: ANSI status line
    Render->>Side: emit_float (best-effort) when thresholds.float
    Render-->>Bin: line
    Bin-->>Hook: println!("{}", line)
```

## Composition: render_resolved dispatch

`render_resolved` dispatches on `cfg.thresholds.layout`:

- **fixed** — the original behavior: a single line, segments joined by
  separators, used whenever `layout` is not `"auto"`.
- **auto** — a responsive layout that wraps segments across up to `max_lines`
  lines so each line stays within `terminal_width − wrap_margin`. Greedy: each
  line takes as many segments as fit, and remaining segments pack onto the last
  line. A width of 0 (unknown terminal) disables wrapping and behaves like the
  fixed path.

Both iterate the configured segment list with `UpdateNotice` appended
automatically at the end (and filtered out if the user configured it, so a
legacy entry never duplicates the automatic notice). Each segment renders into
its own `SegmentWriter`; a segment that emits nothing is dropped and never costs
a line or a separator ([`src/render/mod.rs`](repo://src/render/mod.rs#L115-L211)).

`render_segment` has a special `live` branch: `Burn` and `RateLimits` render in
"mode" mode so that a sample/`render_with` call skips their recording side
effects while still rendering, while every other kind goes through
`kind.as_segment().render(...)` ([`src/render/mod.rs`](repo://src/render/mod.rs#L108-L114)).

### The separator rule

A separator is inserted **only between two adjacent segments that both emitted
something** — an empty/absent segment takes its separator with it. The separator
is `" " + glyph (painted in theme.separator) + " "` for non-empty styles, and a
single space for the lean style's empty glyph ([`src/render/mod.rs`](repo://src/render/mod.rs#L277-L294)). In the auto
layout the width math accounts for a separator only when a segment is *not*
first on a line, so a wrapped line never leads with a stray separator.

## SegmentWriter: the single emission point

`SegmentWriter` is the only place segments emit colored, glyph-decorated text.
Centralizing emission means **a segment never embeds a raw ANSI code, never
hardcodes a theme color, and never decides whether icons render** — it calls
these methods and the active theme × style does the rest
([`src/render/writer.rs`](repo://src/render/writer.rs#L1-L8)).

Emission methods:

- `colored(color, text)` — text in `color`, terminated by a reset. Text is
  emitted verbatim; callers pre-sanitize host-provided strings.
- `colored_with(color, f)` / `colored_fmt(color, args)` — composed/format
  variants that avoid throwaway `String` allocations. `colored_with` tracks the
  innermost open span in `active` so a nested `icon()` or further-nested
  `colored_with` restores the enclosing color instead of leaving trailing text
  at the terminal default.
- `dim(text)` — a run in the theme's dim color (secondary symbols).
- `icon(glyph)` — a leading dim glyph followed by a space, but only when the
  style enables icons. With icons off it is a no-op, so minimal/ASCII styles
  drop glyphs without per-segment branching.
- `raw(text)` / `raw_fmt(args)` — raw already-formed text (e.g. a separating
  space).
- `bar(...)` / `bar_pct(...)` — a progress bar. `bar` picks `write_bar_dots` or
  `write_bar` depending on whether the style defines quarter-resolution bar dots
  (see below); `bar_pct` owns the bar-to-percent gap convention in one place.
- `window_gap()` — a dim-colored intra-segment separator (e.g. between the
  rate-limits' 5h/weekly gauges), deliberately lighter than the composer's
  inter-segment separator so the pair reads as one grouped unit.

### Progress bars

`write_bar` builds a self-colored bar of `width` cells for `pct` percent: a
filled run in `fill`, an empty track in `track`, and a reset. `pct` may exceed
100 (over-limit) and the filled run clamps to `width`; a non-zero `pct` always
shows at least one filled cell so it stays visually distinct from an empty bar
([`src/render/bar.rs`](repo://src/render/bar.rs#L1-L56)). `write_bar_dots` is the
quarter-resolution variant (`levels[0]` = empty cell, `levels[4]` = full cell),
rounding half up with integer-only arithmetic and the same non-zero-visibility
and clamping contract ([`src/render/bar.rs`](repo://src/render/bar.rs#L58-L119)).

## Visible-width computation

`visible_width` strips ANSI escapes (via the same `strip_ansi` the float
readout uses, so the two cannot disagree about what counts as visible) and then
counts terminal columns with the `unicode-width` crate, which is generated from
the UCD and covers CJK Extension C/D/E, the East-Asian Ambiguous class, and ZWJ
emoji sequences ([`src/render/width.rs`](repo://src/render/width.rs#L1-L19)).

The width used to come from a hand-maintained range table that drifted out of
date. The legacy table is kept verbatim and a differential test sweeps the whole
assigned codepoint space against `unicode-width`, pinning that every glyph
claudebar actually emits measures the same under both — with exactly one
intentional fix: `⚡` (U+26A1) is `Emoji_Presentation=Yes` and takes two columns,
which the old table under-measured. Tests also pin CJK/kana/hangul/emoji at two
columns, combining marks and variation selectors at zero, and that ASCII is one
column ([`src/render/width.rs`](repo://src/render/width.rs#L74-L284)).

Terminal width for the auto layout comes from `$COLUMNS` first, then `stty
size`, else 0 (unknown, disabling wrapping) ([`src/render/mod.rs`](repo://src/render/mod.rs#L247-L271)).

## Where live side effects happen

Only the live path (`render_line` → `render_configured(live=true)`) and live
segment renders trigger side effects:

- **Update check** — `render_configured` reads the update cache once, and in
  live mode calls `update::refresh_in_background`, which spawns a detached
  `claudebar update --check` when the cache is missing or older than the
  refresh interval. The caller never waits and never sees the child's output;
  the same cache read also feeds the `UpdateNotice` badge, so the file is never
  read twice per render ([`src/render/mod.rs`](repo://src/render/mod.rs#L28-L40), [`src/update.rs`](repo://src/update.rs#L374-L413)).
- **Burn sampling** — on each live render with `burn` in the segment list, a
  `(now, pct, resets_at)` sample is appended to a TSV cache file
  (`$XDG_CACHE_HOME/claudebar/burn-5h.tsv`, fallback `~/.cache/claudebar`,
  trimmed to ~1500 rows). Samples from previous five-hour windows are excluded.
  In non-live mode (`render_mode(ctx, out, false)`) the segment still computes
  the projection from existing samples but does **not** record a new one
  ([`src/segment/burn.rs`](repo://src/segment/burn.rs#L1-L20), [`src/segment/burn.rs`](repo://src/segment/burn.rs#L38-L59)).
- **Cross-session rate-limit sync** — with `thresholds.limit_sync` on, the live
  `RateLimits` render records its session's `(reset, pct)` high-water mark for
  each window into a single-line cache file (`limit-5h`, `limit-7d`) and
  displays the highest value any session has seen for the *current* window.
  Writes go through the atomic writer (temp file + rename) and reject
  implausibly-far-future resets. In non-live mode recording is skipped and only
  existing synced values are read ([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L106-L148), [`src/segment/limit_sync.rs`](repo://src/segment/limit_sync.rs#L1-L38)).
- **Float readout** — after building the status line, live mode calls
  `float::emit_float` when `cfg.thresholds.float` is enabled
  ([`src/render/mod.rs`](repo://src/render/mod.rs#L59-L65)).

## The float readout

The float is a plain-text, ANSI-free one-line summary written to a file — the
seam for piping the status to tmux, a terminal status bar, or a menu-bar app. It
renders the segments named in `float_segments` (space-separated kebab-case
names) using the **ASCII style** (`icons: false`, ASCII-only glyphs) and then
strips ANSI color, so the result is stable regardless of the user's configured
theme/style, and it **reuses the exact same `Segment` implementations** as the
colored path — there is no second render code path
([`src/render/float.rs`](repo://src/render/float.rs#L1-L18)).

Unknown segment names in `float_segments` are silently dropped (parsed by
deserializing a JSON string through `SegmentKind`'s kebab-case rename mapping,
reusing the config name table). Segments that emit nothing are dropped so no
dangling separator remains, and the remaining parts are joined by `float_sep`
([`src/render/float.rs`](repo://src/render/float.rs#L29-L83)).

`emit_float` resolves the `float_file` path (expanding a leading `~` via
`$HOME`; a `~` with no `$HOME` skips the write) and writes **atomically**:
staging file in the same directory with `create_new` (a pid+counter loop keeps
concurrent writers from clobbering each other), `sync_all`, then `rename`,
following valid symlinks and preserving permissions. It is best-effort — **any
I/O error is silently swallowed** so a float failure can never break the status
render ([`src/render/float.rs`](repo://src/render/float.rs#L112-L200)).

`strip_ansi` removes any CSI sequence (ESC `[` then parameter bytes 0x30–0x3F,
intermediate bytes 0x20–0x2F, up to and including the final byte 0x40–0x7E), so
it does not terminate only at `m`. A lone ESC not followed by `[` drops only
itself and its single follower ([`src/render/float.rs`](repo://src/render/float.rs#L90-L110)).

## Failure handling summary

- **Input parse** — invalid JSON ⇒ `InputData::default()`; wrong-typed numeric
  field ⇒ that field degrades to `None` (`Coerce`); wrong-typed block/string ⇒
  absent. Rendering always succeeds.
- **Config** — missing file ⇒ defaults; malformed file ⇒ warn on stderr and use
  defaults; unknown theme/style/segment overrides ⇒ warn and fall back/drop.
- **Segment data** — absent data ⇒ segment returns `false` and is skipped with
  its separator.
- **Side-effect I/O** — burn samples, rate-limit sync, float writes, and update
  cache writes are all best-effort; filesystem errors are swallowed and never
  break rendering.

## Extension points

- A new segment is a zero-sized struct implementing `Segment::render`, wired in
  `SegmentKind::as_segment`, listed in `SegmentKind::ALL`, and given a kebab-case
  name; it emits exclusively through `SegmentWriter` (see
  [the segment system](../concepts/segments.md)).
- A segment that must behave differently on the live hook vs the read-only
  preview path (e.g. `Burn`, `RateLimits`) implements a `render_mode(ctx, out,
  live)` method and is matched specially in `render_segment`.
- A new theme or style is registered in the theme/style registries and selected
  by name; `SegmentWriter` reads colors/glyphs from them, so no segment needs to
  change.
