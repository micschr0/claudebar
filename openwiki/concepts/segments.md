---
type: concept-reference
title: Segment catalog and per-segment contracts
description: The reference for every renderable status segment — Directory, Git, Model, Context, RateLimits, DevContext, Cost, Lines, Duration, Burn, Clock, UpdateNotice — documenting each one's input fields, emission contract, threshold gates, colors, glyphs, and live side effects.
tags: [segments, rendering, contract, reference, thresholds, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:04:31.708Z
sources:
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-f2f421f1f8e75ffcc5953da6
    resource: repo://src/segment/clock.rs
  - id: openwiki-source-5e9d0d3a793adb710baab135
    resource: repo://src/segment/context.rs
  - id: openwiki-source-55299418ce7215e62b1fc874
    resource: repo://src/segment/cost.rs
  - id: openwiki-source-caed7c213e3bf4afc1854652
    resource: repo://src/segment/dev_context.rs
  - id: openwiki-source-36efb8afd8dc119a86c1105b
    resource: repo://src/segment/directory.rs
  - id: openwiki-source-4f00275a3586819a520cbe3d
    resource: repo://src/segment/duration.rs
  - id: openwiki-source-0700af36d25875a20e6db044
    resource: repo://src/segment/git.rs
  - id: openwiki-source-5bbd145b1c6fe30cc93223a1
    resource: repo://src/segment/limit_sync.rs
  - id: openwiki-source-ac5b3d1ae4cbd2dfd024bd54
    resource: repo://src/segment/lines.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-5d948000f74b098b1187bdc9
    resource: repo://src/segment/update_notice.rs
  - id: openwiki-source-d6e43e19ed4d1ddc97fba7dc
    resource: repo://tests/render_golden.rs
generated: { by: "opencode", at: "2026-12-13T18:04:31.708Z" }
---

# Segment catalog and per-segment contracts

Each status segment is a zero-sized implementation of the `Segment` trait, and
its rendering is governed by an explicit, documented contract: which `InputData`
fields it reads, which `Thresholds` gate it, which theme slots and style glyphs
it uses, and when it returns `false` (emitting nothing). This catalog is the
reference for those per-segment contracts. See the [render
pipeline](../architecture/render-pipeline.md) for composition and
[cross-session state](../systems/cross-session-state.md) for cache files.

## The cross-cutting emission contract

Every segment obeys the same rule: **return `true` iff it emitted anything.**
The composer interprets the bool together with `!writer.is_empty()` and places
an inter-segment separator only *between two adjacent segments that both
emitted something* — an empty or absent segment returns `false` and takes its
separator with it
([`src/render/mod.rs`](repo://src/render/mod.rs#L129-L211)). Segments never emit
their own inter-segment separator or embed raw ANSI colors. `RenderCtx`
supplies `now`, home, timezone offset and any update version; Git and the
stateful segments also consult local process or filesystem state.

Two segments — `Burn` and `RateLimits` — implement `render_mode(ctx, out, live)`
and are dispatched specially in `render_segment` so the preview/TUI path
skips their live recording side effects while still rendering
([`src/render/mod.rs`](repo://src/render/mod.rs#L99-L107)). All other segments
use the same implementation in both modes.

## Thresholds and theme/style vocabulary used below

The numeric knobs referenced throughout (from `Thresholds`) are:
`warn` (default 50) and `crit` (default 80) color the progress bars;
`weekly_show_at` (default 75) gates the weekly rate-limit window;
`bar_width` (default 6) sizes every progress bar; `cost_decimals` (0–4, default
2) formats the cost; `clock_mode` (`auto`/`12h`/`24h`/`off`) controls the clock;
`burn_lookback` (default 600s) is the burn regression window; `limit_sync`
(default off) enables the cross-session rate-limit store
([`src/model/config.rs`](repo://src/model/config.rs#L82-L150)).

The default `SegmentKind::DEFAULT` layout is `Directory, Git, Model, Context,
Lines, RateLimits, Cost, Duration`. `SegmentKind::ALL` lists 11 selectable
segments, adding `DevContext`, `Burn`, and `Clock`; the TUI and
`claudebar list --list-segments` use that canonical order.
`UpdateNotice` is automatic; legacy entries are accepted but filtered out
before composition
([`src/model/config.rs`](repo://src/model/config.rs#L29-L61)).

---
---

## Directory

**Input:** `input.cwd` (and `ctx.home` for abbreviation).
**Hidden when:** `cwd` is absent or empty.
**Colors/glyphs:** the whole path in `theme.dir`; no icon.
**Thresholds:** none.

The abbreviated current working directory: fish-style abbreviation with `~` for
`$HOME`. The segment writes a leading space inside the colored run, then the
path. The path is host-provided,
so it is sanitized with `crate::sanitize::abbreviate_path` (which strips control
bytes).

```rust
let cwd = match ctx.input.cwd.as_deref() {
    Some(c) if !c.is_empty() => c,
    _ => return false,
};
let path = abbreviate_path(cwd, ctx.home);
out.colored_fmt(ctx.theme.dir, format_args!(" {path}"));
true
```
([`src/segment/directory.rs`](repo://src/segment/directory.rs#L17-L31))

The `strips_injection_bytes` test asserts an ESC embedded in `cwd` never leaks:
only the segment's own two SGR codes (dir color + reset) may carry an ESC byte
([`src/segment/directory.rs`](repo://src/segment/directory.rs#L57-L62)).

---
---

## Git

**Input:** `input.cwd` (must be a non-empty **absolute** path starting with `/`).
**Hidden when:** `cwd` is relative/absent, git is unavailable, `git status`
output is empty, or HEAD is detached (`## HEAD (no branch)`).
**Colors/glyphs:** branch icon + branch in `theme.git_branch`; `theme.stash`
+ stash glyph; `theme.ahead`/`theme.behind` + glyphs; `theme.modified` +
glyph; `theme.untracked` + glyph.
**Thresholds:** none.

The heaviest segment: it shells out to git twice, both scoped to `cwd`.

1. **Status** — `git --no-optional-locks -C <cwd> -c gc.auto=0 status --branch
   --porcelain` with stderr suppressed. The success gate is **non-empty stdout
   only, never the exit status** — git can print a valid `## ` line while
   exiting non-zero. `--no-optional-locks`
   and `-c gc.auto=0` keep the status probe from writing lock files or running
   background gc on every prompt.
2. **Stash count** (only after (1) confirms a branch, skipped for non-repos and
   detached HEAD) — `git -C <cwd> rev-list --walk-reflogs --count refs/stash`
   with `GIT_OPTIONAL_LOCKS=0`, tolerating any spawn/exit failure as 0.

`parse_status` parses the `## ` branch line:
- `## No commits yet on <branch>` → branch is `<branch>`.
- `## HEAD (no branch)` → detached → `None` (segment hidden).
- `## <branch>...<upstream> [ahead N, behind M]` → branch is the text before the
  first `...`; ahead/behind parsed from the bracketed counts (each optional).

Remaining porcelain lines are counted: `?? ` prefixes are untracked (`n_new`);
any other non-`## ` non-empty line is modified (`n_mod`). The branch name is
control-stripped (host-provided) before emission
([`src/segment/git.rs`](repo://src/segment/git.rs#L39-L100)).

Emission: branch icon then branch in `theme.git_branch`; a stash flag
immediately after the branch when the stash count > 0; then ` ↑N`, ` ↓M`, ` MN`,
and ` ?N` runs, each colored, for ahead/behind/modified/untracked when greater
than zero; returns `true` once a branch was emitted
([`src/segment/git.rs`](repo://src/segment/git.rs#L135-L176)).

---
---

## Model

**Input:** `input.model.display_name` and `input.effort.level`.
**Hidden when:** both are empty/`None`.
**Colors/glyphs:** model icon (dim) + name in `theme.model`; effort icon (dim) +
level colored by value.
**Thresholds:** none.

Strip control bytes from both host-provided strings, then render:
- Model name, if present: model glyph (dim) then the name in `theme.model`.
- Effort level, if present: a separating space first when a model name was also
  emitted, then the effort glyph (dim) + level colored by value —
  `low|medium → theme.dim`, `high → bar_ok`, `xhigh → bar_warn`, `max →
  theme.effort_max`, **anything else → theme.dim** the catch-all.

Effort is **absent for models without the param** — gate on presence, never on a
specific value, and never fabricate one. Returns `true` if anything was emitted
([`src/segment/model.rs`](repo://src/segment/model.rs#L31-L66)).

---
---

## Context

**Input:** `input.context_window.{total_input_tokens,total_output_tokens,used_percentage}`.
**Hidden when:** there is no usable token count **and** no in-range percentage.
**Colors/glyphs:** context glyph (dim) + bar + `<pct>%`; token glyph (dim) +
count in `theme.token`.
**Thresholds:** `warn`, `crit`, `bar_width`.

The "session tokens + context bar" block:

- A single available token count is labelled `in` or `out`; when both are
  present they are summed and formatted with `crate::sanitize::fmt_tokens`
  (saturating, so `u64::MAX + 1` does not wrap).
- The bar + percentage render **only** when `used_percentage` is present and, after
  rounding, lands in `0..=999` (the upper bound rejects a leaked epoch while
  still allowing over-limit values). Color: `pct > 100` or `pct >= crit →
  bar_crit`; `pct >= warn → bar_warn`; else `bar_ok`.
- Emission is `context glyph + bar(width bar_width, chosen color) + " " + <pct>%
  in the chosen color + " " + token glyph + count in theme.token`.

Returns `true` if either a bar or a count (or both) rendered
([`src/segment/context.rs`](repo://src/segment/context.rs#L31-L69)).

---
---

## RateLimits

**Input:** `input.rate_limits.{five_hour,seven_day}` (each a `Window` of
`used_percentage` + `resets_at`).
**Hidden when:** neither window has anything to show (no pct and no future reset
for 5h; 7d below the show threshold).
**Colors/glyphs:** clock glyph (dim) + bar; reset glyph (dim) + countdown in
`theme.reset`; weekly glyph (dim); `window_gap()` between the two windows.
**Thresholds:** `warn`, `crit`, `weekly_show_at`, `bar_width`, `limit_sync`.

One segment renders both rate-limit windows, joined via `SegmentWriter::window_gap()`
— a dim-colored glyph lighter than the composer's inter-segment separator, so
the pair reads as one grouped segment rather than a boundary.

**5-hour window** — shown whenever the window has a **percentage OR a future
resets_at**. If `used_percentage` is present and in `0..=999` (rounded), color by
`pct >= crit → bar_crit; pct >= warn → bar_warn; else bar_ok`, and emit
`clock glyph + bar + " " + <pct>% colored`. Then the reset countdown via
`crate::sanitize::fmt_reset(resets_at, now)`: if a countdown exists (reset in the
future), emit `" " + reset glyph + " " + <countdown> in theme.reset`.

**Weekly (7-day) window** — surfaced only once `used_percentage >= weekly_show_at`
(and `<= 999`). Color: `pct >= crit → bar_crit, else bar_warn`. Emit
`weekly glyph + bar + " " + <pct>% colored`, then its own reset countdown. When
shown after the 5h window, join them with `window_gap()`.

The percent range guard is shared: `pct_in_range(p)` rounds and accepts only
`0..=999`, rejecting a leaked epoch timestamp while still rendering over-limit
values (over 100% renders) ([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L44-L98)).

### limit_sync side effect

With `thresholds.limit_sync` enabled **and only on a live render**, the
session's own `(pct, resets_at)` snapshot is first **recorded** into the shared
store (`limit-5h` / `limit-7d`), then the shared **high-water mark** is preferred
for display when it still describes a live window (reset in the future);
otherwise the session's own values are shown. The 7-day window only contributes
to the store when its own usage crosses the show threshold. This lets an idle
session reflect another session's heavier usage
([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L102-L146)).
The store itself is documented in [limit_sync](#limit_sync-the-cross-session-store)
below and in [cross-session state](../systems/cross-session-state.md). The
`limit_sync_affects_live_renders_only` test pins that a preview/render (`live =
false`) must never seed the store.

---
---

## DevContext

**Input:** `input.worktree_name()` (fallback chain), `input.pr.{number,review_state}`, `input.agent.name`.
**Hidden when:** worktree name, PR number, and agent name are all absent.
**Colors/glyphs:** worktree glyph (dim) + dim name; pull-request glyph (dim) +
`#<n>` in `theme.git_branch` + review indicator; agent glyph (dim) + name in
`theme.effort_max`.
**Thresholds:** none.

Reads `worktree.name`, falling back to
`workspace.git_worktree` via `input.worktree_name()`
([`src/model/input.rs`](repo://src/model/input.rs#L220-L229)), plus the PR
number/review state and agent name from the hook JSON. Returns `false` when all
three sub-elements are absent. Emits sub-elements separated by a single space:

1. Worktree: worktree glyph + name in `theme.dim`.
2. PR: pull-request glyph + `#<n>` in `theme.git_branch`, then a review-state
   indicator if `review_state` is present — `approved → bar_ok + review_ok glyph`,
   `changes_requested → bar_crit + review_fail glyph`, `commented → dim ◦`,
   `pending → dim ·`; any other value emits no indicator.
3. Agent: agent glyph + name in `theme.effort_max`.

All host-provided strings are control-stripped
([`src/segment/dev_context.rs`](repo://src/segment/dev_context.rs#L29-L81)).

---
---

## Cost

**Input:** `input.cost.total_cost_usd`.
**Hidden when:** cost is absent or `<= 0.0`.
**Colors/glyphs:** cost glyph + value in `theme.cost`.
**Thresholds:** `cost_decimals` (clamped to 0–4).

Renders `$<value>` with the configured number of decimal places. Hides for zero
or absent cost ([`src/segment/cost.rs`](repo://src/segment/cost.rs#L12-L27)).

---
---

## Lines

**Input:** `input.cost.{total_lines_added,total_lines_removed}`.
**Hidden when:** both counts are zero or absent.
**Colors/glyphs:** a single `theme.lines` slot; no icon.
**Thresholds:** none.

Renders `+<added> −<removed>` (U+2212 minus), using a **single color slot**
(`lines`) — the `+`/`−` signs give visual distinction without borrowing
`modified` (semantically for modified files) or requiring a new theme slot. The
trailing and leading spaces are padding around the run
([`src/segment/lines.rs`](repo://src/segment/lines.rs#L14-L31)).

---
---

## Duration

**Input:** `input.cost.total_duration_ms`.
**Hidden when:** duration is absent or `<= 0`.
**Colors/glyphs:** duration glyph + value in `theme.duration`.
**Thresholds:** none.

Renders `⧖ 47m`, `⧖ 1h02m`, or `⧖ 42s` via `crate::sanitize::fmt_span`.
**Hours are never folded into days** — a 25-hour session renders `25h00m`, the
reason `fmt_span` takes a fold flag; sub-second sessions render `0s` as the
minimum granularity ([`src/segment/duration.rs`](repo://src/segment/duration.rs#L12-L25)).

---
---

## Burn

**Input:** `input.rate_limits.{five_hour,seven_day}` plus its own TSV cache.
**Hidden when:** neither window has a `used_percentage`.
**Colors/glyphs:** burn glyph (`style.glyphs.burn`); `theme.dim` for
warming/idle; `theme.burn` (red), `theme.bar_warn` (yellow), or `theme.bar_ok`
(green) for active urgency.
**Thresholds:** `burn_lookback` (default 600s).

Range-to-empty: projects the time until a rate-limit window hits 100% at the
recent burn rate. On **each live render** where `burn` is in the segment list, a
sample `(now, pct, resets_at)` is appended to a TSV cache file
(`burn-5h.tsv`), then a linear regression over the recent lookback window and the
current five-hour reset yields a slope (pct/sec). The ETA is
`(100 − current_pct) / slope`. Samples from **previous five-hour windows are
excluded** even when their timestamps fall inside the lookback. The file is
trimmed to ~1500 rows on write
([`src/segment/burn.rs`](repo://src/segment/burn.rs#L1-L59)).

`linear_slope` uses **centered timestamps** so epoch-sized values do not erase
small differences in the least-squares denominator, and returns 0 for fewer than
two samples. Computing an estimate:

- **Weekly exhaustion takes precedence** — a measured `7d` pct `>= 100` renders
  red `↗ 7d exhausted` (no ETA), overriding any reassuring 5h projection.
- **5h exhausted** — a 5h pct `>= 100` **and** (`reset` is missing **or** the
  slope is `<= 0`) renders red `↗ 5h exhausted`; with increasing history the ETA
  shrinks toward `0s` instead.
- **Warming** (no samples yet, fresh install): dim `↗ 5h …`.
- **Idle** (slope `<= 0`): dim `↗ 5h ✓`.
- **Active** (slope `> 0`): colored `↗ 5h ⇢ {eta}`, urgency colored —
  red if ETA < time-until-reset (would run dry first), yellow if within a 20%
  margin (`eta < time_to_reset * 1.2`), green otherwise.
- **7d stateless fallback** (no 5h data): weekly urgency without an ETA —
  red `>= 90%` or resetting within 1h, yellow `>= 75%`, else green. No weekly
  history is recorded or projected.

A far-future reset (> 6h ahead) is rejected before sampling — that is a
corrupt/sentinel snapshot, not real state. Sampling is also **appended, not
atomic**: the burn file uses `OpenOptions::append`, unlike the atomic writer used
by limit_sync ([`src/segment/burn.rs`](repo://src/segment/burn.rs#L340-L420)).
`CLAUDEBAR_BURN_FILE` overrides the path for testing.

---
---

## Clock

**Input:** none (uses `ctx.now` and `ctx.tz_offset_seconds`).
**Hidden when:** `clock_mode == "off"`, `ctx.now < 0`, or offset/time formatting fails.
**Colors/glyphs:** time glyph (dim) + value in `theme.clock`.
**Thresholds:** `clock_mode`.

Renders `◷ 02:45 pm` (12h) or `◷ 14:45` (24h) using the `time` crate — pure
computation, no subprocess. **Timezone offset** is detected once per process via
`UtcOffset::current_local_offset` (cached in a `LazyLock`, falling back to 0/UTC
if unavailable) and injected as `ctx.tz_offset_seconds`. The TUI supplies
zero offset for its fixed-time preview. **12h/24h preference** is detected from `LC_TIME` →
`LC_ALL` → `LANG` against a static country-code table (`TWELVE_H_COUNTRIES`,
with a `fr_CA` override to 24h; unknown locales and `C`/`POSIX` default to 24h)
([`src/segment/clock.rs`](repo://src/segment/clock.rs#L61-L142)).

`effective_clock_mode` resolves `auto` to the detected preference and passes
`12h`/`24h`/`off` through; an unknown value defaults to `12h`. `off` and negative
epoch return `false`.

---
---

## UpdateNotice

**Input:** `ctx.update: Option<Version>` (a cached release newer than the binary).
**Hidden when:** `ctx.update` is `None`.
**Colors/glyphs:** the `ahead` glyph (the same glyph Git uses for ahead counts) +
version in `theme.ahead`.
**Thresholds:** none.

A pure formatter: this segment does **no I/O** — it shows nothing when
`ctx.update` is `None`, and otherwise renders `↑ <version>` in `theme.ahead`.
`ctx.update` is read once per render and injected, never probed inside the
segment. Because `icon()` is a no-op in icon-less styles (which would leave a
bare version number with nothing marking it as an update), the glyph is written
as a raw run — the same ungated approach the Git segment uses for its
ahead/behind glyphs
([`src/segment/update_notice.rs`](repo://src/segment/update_notice.rs#L13-L25)).

The composer **filters `UpdateNotice` out of the configured list** and appends it
automatically at the end, so a legacy config entry never produces a
duplicate notice ([`src/render/mod.rs`](repo://src/render/mod.rs#L152-L155)).

---
---

## limit_sync: the cross-session store

`RateLimits`' `limit_sync` mode is backed by a dedicated read-modify-write store
in `src/segment/limit_sync.rs`. Semantic reason for existing: Claude Code only
re-renders a session's statusline while that session is active, so each session's
rate-limit numbers are its own last-seen snapshot and idle sessions drift stale.
The store shares the **high-water mark** across sessions on a host: each render
records its `(reset, pct)` for a window, and the displayed value is the highest
`pct` any session has seen for the *current* window (the highest reset).

**Storage:** one file per window under the cache dir — `limit-5h` and
`limit-7d`, each a single line `<reset>\t<pct>`. Writes go through the crate's
atomic writer (temp file + rename), so a concurrent reader sees either the old
contents or the new, never a torn line. `$CLAUDEBAR_LIMIT_SYNC_DIR` overrides
the directory (used for testing); otherwise the XDG cache dir is used.

**Recording** is read-modify-write and keeps the higher `(reset, pct)`, and it
skips writing when the stored mark already covers the snapshot (so idle sessions
don't touch the file every render). A **newer reset supersedes a previous
window's high-water mark** even when its percentage is lower, so a fresh window
is never masked by the last window's mark. Two sessions writing at the same
instant can both read the old value and let the lower write land last — a benign,
self-correcting lost-update race: the session holding the higher number
re-records it on its next render, at most one status-line refresh away. The
previous directory-based store avoided this via `mkdir` atomicity but at the cost
of a listing, a lexical-sort encoding, and a GC sweep on every read.

**Plausibility:** both reads and writes reject implausibly-far-future resets —
the 5-hour window at most 6 hours ahead, the 7-day window at most 8 days ahead.
All filesystem errors are swallowed; the cache is best-effort and never breaks
rendering ([`src/segment/limit_sync.rs`](repo://src/segment/limit_sync.rs#L1-L46)).
