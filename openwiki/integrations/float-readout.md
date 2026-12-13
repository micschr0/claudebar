---
type: integration-guide
title: Plain-text float readout
description: How claudebar emits a one-line ANSI-free status summary to ~/.claude/claudebar-float.txt on each live render — the ASCII-style, color-stripped, best-effort seam for piping the status line to tmux, a terminal status bar, or a menu-bar app.
tags: [integration, float-readout, plain-text, tmux, atomic-write, best-effort]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-5d948000f74b098b1187bdc9
    resource: repo://src/segment/update_notice.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Plain-text float readout

The float readout is a **side effect of the status render**: on every live
render, claudebar writes a single-line, ANSI-free summary of a configurable set
of segments to a plain text file. It exists so external tooling — tmux status
lines, terminal status bars, menu-bar apps — can show the same session state the
status line shows, without having to parse ANSI escapes or Nerd Font glyphs.
When the float is disabled, the status render is byte-for-byte unaffected.

It is deliberately a separate *output*, not a separate *pipeline*: rendering
reuses the exact same `Segment` implementations as the colored path, so the two
outputs cannot diverge in meaning. The float is just the same segments rendered
with the ASCII style and stripped of color.

## The pipeline: where it happens

The float write is one of the live-only side effects that run in `render_configured`
(whether a hook render is "live" vs a sample/preview). `render_line`, the live
hook path, calls `float::emit_float(...)` **iff** `cfg.thresholds.float` is set;
`render_sample`, `render_with`, tests, and the TUI preview never write a float
([`src/render/mod.rs`](repo://src/render/mod.rs#L51-L60)). This guarantees the
float appears exactly when the real status line does, and never from a dry-run
render.

```
render_line (live hook)
        │  ...resolves theme/style, HOME, tz_offset, update cache...
        │  └─ if thresholds.float ──► emit_float(input, cfg, now, home, tz)
        │                                 ├─ resolve_path (expand ~)
        │                                 ├─ render_float → plain-text string
        │                                 └─ write_atomic   (temp + rename)
        └─ render_resolved → ANSI status line to stdout
```

`emit_float` builds the path from `cfg.thresholds.float_file` (expanding a
leading `~` to `$HOME`; if a `~` is present but `$HOME` is unset/empty, the call
no-ops rather than guess a location), renders the plain-text line, and atomically
writes it — swallowing any I/O error so a float failure can never break the
status line ([`src/render/float.rs`](repo://src/render/float.rs#L28-L45)).

## Rendering: same segments, ASCII style, color stripped

`render_float` mirrors the colored path but with three deliberate differences:

1. **ASCII style.** It resolves the built-in `"ascii"` style (icons off,
   ASCII-only glyphs) rather than the user's configured `cfg.style`. This is the
   cleanest base for a non-terminal consumer: no Nerd Font private-use glyphs, no
   box-drawing separators. Colors are stripped regardless, so the output is
   stable no matter the user's theme.
2. **Segment selection.** Only the segments named in `cfg.thresholds.float_segments`
   (space-separated kebab-case `SegmentKind` names) are rendered — a subset the
   user controls independently of `cfg.segments`. Each name is resolved through
   the same serde `rename_all = "kebab-case"` mapping the TOML path uses, so a
   typo is a *silently dropped* token, never a parse error.
3. **No update badge.** The shared `RenderCtx` is built with `update: None`, so
   the `UpdateNotice` segment never renders. An update notice belongs on the
   status line; the float is a stable mirror of session state ([`src/render/float.rs`](repo://src/render/float.rs#L47-L86)).

Each selected segment renders into a fresh `SegmentWriter` under the ASCII style;
if it emitted anything, its buffer has ANSI stripped via `strip_ansi` and is
appended to the parts list. Empty/absent segments are dropped (they return
`false`), so the parts list only contains non-empty text. The parts are then
joined by `cfg.thresholds.float_sep` ([`src/render/float.rs`](repo://src/render/float.rs#L75-L86)).

### ANSI stripping

`strip_ansi` removes CSI escape sequences (e.g. `\x1b[38;5;33m`, `\x1b[0m`):
from ESC `[` it skips parameter bytes (0x30–0x3F) and intermediate bytes
(0x20–0x2F) up to and including the final byte (0x40–0x7E). A lone ESC not
followed by `[` drops itself and its single follower — a case the writer never
produces, but which is handled defensively ([`src/render/float.rs`](repo://src/render/float.rs#L93-L120)).

### Sharing the segment code

Because the float reuses `SegmentKind::as_segment()` and the same `Segment::render`
implementations, there is **no second rendering code path** — a given input under
the ASCII style produces the same text in the float that a plain/ASCII-styled
status line would show. The `burn` and `rate-limits` segments render through
their `live: true` modes exactly as in the colored path, so rate-limit syncing
and burn sampling still run when those segments are part of the float selection
([`src/segment/burn.rs`](repo://src/segment/burn.rs#L37-L47),
[`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L63-L69)).
This shared-path property is what makes marking a claim about the float's
content safety straightforward: fix the segment once and both outputs change
together.

## Example float content

With the defaults (`float_segments = "model context cost"`,
`float_sep = "  ·  "`), a mid-session render might write exactly:

```
claude-sonnet-4-5  ·  ##---- 42%  ·  12.40
```

The parts are the plain-text renderings of the selected segments: no
directory segment is selected, the context bar shows the ASCII fill/empty
glyphs (`#`/`-`, six cells by default) followed by the percentage, and the
cost appears with the same decimal places as the status line but without a
currency symbol.

Selection and separator are just stringification (`parts.join(sep)`):
- A single selected-and-emitted segment produces **no separator** — the `model`
  test asserts no `·` appears with one segment.
- Empty neighbors are dropped, leaving no dangling separator around the text
  present (`model` chosen but `cost` empty yields `claude-sonnet`, nothing else).
- A custom separator is honored verbatim (`"::"` yields `m::2.50`) ([`src/render/float.rs`](repo://src/render/float.rs#L371-L438)).

## Configuration

All float behavior lives under the `[thresholds]` table in the user TOML
([`src/model/config.rs`](repo://src/model/config.rs#L101-L137)):

| Key | Default | Meaning |
| --- | --- | --- |
| `float` | `false` | Enable writing the float file on each live render. |
| `float_segments` | `"model context cost"` | Space-separated kebab-case segment names to include. |
| `float_sep` | `"  ·  "` | Separator placed between adjacent non-empty float segments. |
| `float_file` | `~/.claude/claudebar-float.txt` | Destination path; a leading `~` expands to `$HOME`. |

It is opt-in: with `float = false` (the default) `emit_float` is never called,
and the status render is identical to a build without the feature.

## Atomic write and best-effort contract

The float file is a persistent artifact other processes read, so it is written
atomically through `write_atomic` (the shared helper):
the known destination is resolved (following valid symlinks via `canonicalize`),
the parent directory is created, a uniquely named temp file
(`.{name}.{pid}.{counter}.tmp`) is created exclusively with `create_new`
(counter-incremented on collision so concurrent writers cannot clobber each
other), content is written and `sync_all`ed, and the temp file is **renamed**
over the destination — a reader always sees either the old complete line or the
new complete line, never a torn one. Existing permissions are preserved (or a
default is applied on first creation), and the temp file is cleaned up on
failure ([`src/render/float.rs`](repo://src/render/float.rs#L140-L199)).

Two failure modes are deliberately silent, making the float a strict best-effort
side channel:

- **Path resolution failure** (a `~` with no `$HOME`) returns early and writes
  nothing.
- **Any I/O error on the write** is discarded with `let _ = write_atomic(...)`.

Either way the status line still renders correctly. This mirrors the broader
state-persistence rule — a cache or state write failure must never break the
render ([`src/render/float.rs`](repo://src/render/float.rs#L38-L41),
[`src/render/float.rs`](repo://src/render/float.rs#L28-L45)).

## Related

- [Render pipeline (hot path)](../architecture/render-pipeline.md) — the live
  side effects and `render_line`/`render_sample`/`render_with` split that gate
  the float write.
- [XDG paths and on-disk state](../architecture/state-and-paths.md) — the atomic
  write helper, path resolution, and best-effort semantics the float shares.
- [Segments catalog](../concepts/segments-catalog.md) — the `SegmentKind` set you
  can select into `float_segments`.
- [Themes and styles](../concepts/themes-and-styles.md) — why the ASCII style
  yields the cleanest plain-text base.
