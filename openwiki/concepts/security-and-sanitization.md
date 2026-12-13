---
type: concept-guide
title: Sanitization and formatting helpers
description: The pure string transforms shared by every status segment — strip_control terminal-injection hardening, fish-style path abbreviation, and the number/time formatters (tokens, reset countdown, compact spans) — plus the locale-driven 12h/24h clock detection, all living in src/sanitize.rs and src/segment/clock.rs.
tags: [sanitization, formatting, security, terminal-injection, segments, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:19:34.701Z
sources:
  - id: openwiki-source-5c39d26440648d6fcf80937e
    resource: repo://fixtures/injection.json
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-ae1cea23e3748175b7a74fdf
    resource: repo://src/render/width.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-caed7c213e3bf4afc1854652
    resource: repo://src/segment/dev_context.rs
  - id: openwiki-source-36efb8afd8dc119a86c1105b
    resource: repo://src/segment/directory.rs
  - id: openwiki-source-0700af36d25875a20e6db044
    resource: repo://src/segment/git.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d6e43e19ed4d1ddc97fba7dc
    resource: repo://tests/render_golden.rs
generated: { by: "opencode", at: "2026-12-13T18:19:34.701Z" }
---

# Sanitization and formatting helpers

Every status segment consumes host-provided data and renders numbers, times,
and paths. Rather than letting each segment reimplement those transforms, the
foundation owns them in one module of pure, allocation-only functions:
`src/sanitize.rs`. The rule across the whole crate is stated in that module's
doc header ([`src/sanitize.rs`](repo://src/sanitize.rs#L1-L4)):

> Pure helpers shared by segments: injection-hardening and number/time
> formatting. No I/O, no color — just string transforms.

That purity is a hard architectural constraint, not a style preference: the
same helpers must produce identical bytes in the live hook render, the CLI
smoke render, the TUI live preview, and the plain-text float readout — all of
which pass through the same `Segment` implementations (see
[the render pipeline](../architecture/render-pipeline.md)). The helpers are
unit-tested in-module (with property-style differential tests), take no
environments reads, and never panic.

Two related mechanisms sit just outside `sanitize.rs` but belong to the same
story: the ANSI stripper (`strip_ansi`) defined in `src/render/float.rs` and
shared with visible-width computation, and the locale-driven 12h/24h clock
detection in `src/segment/clock.rs`.

## The injection-hardening boundary: `strip_control`

`strip_control` filters a string down to its non-control characters —
`c.chars().filter(|&c| !c.is_control()).collect()`. Terminal control
characters are the delivery vehicle for terminal injection: a hostile git
branch name like `master\x1b]0;rm -rf ~\x07` (an OSC title sequence) or a
crafted `cwd` containing an ESC would otherwise be echoed verbatim into the
user's terminal and could rewrite the window title or simulate keystrokes.
`strip_control` removes them — every C0/C1 control code — while **preserving
printable Unicode**, so CJK paths, emoji, and combining sequences survive
unchanged ([`src/sanitize.rs`](repo://src/sanitize.rs#L5-L12)).

The guarantees are pinned by tests: `"ab\x1b[31mcd\x07ef\rgh\nij"` becomes
`"ab[31mcdefghij"` (the ESC *and its follower* are both removed, so no
byte-sequence game can smuggle an escape), and `"雪🧭\x08\té\u{200d}"` keeps
its printable characters and combining joiner
([`src/sanitize.rs`](repo://src/sanitize.rs#L171-L184)).

### Where it is applied

`strip_control` is applied at the **segment read boundary**, on every
host-provided string before it can reach `SegmentWriter`:

- **Directory** — the current working directory (`abbreviate_path` runs
  `strip_control` on its result; the directory segment's own test proves the
  only remaining ESC bytes in a poisoned-cwd render are the two SGR codes the
  renderer itself emits)
  ([`src/segment/directory.rs`](repo://src/segment/directory.rs#L1-L7),
  [`src/segment/directory.rs`](repo://src/segment/directory.rs#L54-L59)).
- **Git** — the porcelain-parsed branch name is stripped immediately after
  parsing; an empty result (a branch that was *only* control bytes) returns
  `None` and the segment is skipped
  ([`src/segment/git.rs`](repo://src/segment/git.rs#L63-L70)).
- **Model + effort** — `display_name` and `effort.level` are stripped, then
  filtered empty
  ([`src/segment/model.rs`](repo://src/segment/model.rs#L1-L8),
  [`src/segment/model.rs`](repo://src/segment/model.rs#L21-L34)).
- **Dev context** — worktree name (with `workspace.git_worktree` fallback),
  PR `review_state`, and agent name are each stripped
  ([`src/segment/dev_context.rs`](repo://src/segment/dev_context.rs#L22-L59)).

The rule is enforced as a documented contract of the emission point itself:
`SegmentWriter::colored` emits text **verbatim**, and its doc comment states
that callers must pre-sanitize host-provided strings with `strip_control`
([`src/render/writer.rs`](repo://src/render/writer.rs#L38-L46)). So the
sanitization convention is: a segment may pass any *locally computed* string
(numbers, counts) to the writer, but every string that originated in the
hook JSON or a subprocess output must pass through `strip_control` first.
Segments that were already pure formatters of numeric data (`Context`,
`RateLimits`, `Burn`, `Duration`, `Cost`) need no sanitization because they
never forward a host string.

## Fish-style path abbreviation: `abbreviate_path`

The directory segment renders the current working directory abbreviated the
way the bash statusline did — fish-style shortening, with `$HOME` collapsed to
`~`. `abbreviate_path(cwd, home)` implements the transform
([`src/sanitize.rs`](repo://src/sanitize.rs#L15-L64)):

1. **`~` folding** — a `cwd` equal to `$HOME` becomes `"~"`; a `cwd` that starts
   with `$HOME` followed by `/` becomes `"~"` plus the remainder. A `~`-prefix
   without the directory boundary (e.g. `$HOME` is `/home/me` and `cwd` is
   `/home/me2/...`) is deliberately **not** folded — the prefix must be a full
   path-component boundary, which keeps sibling directories from being
   mistaken for home.
2. **Component shortening** — every component except the last is reduced to
   its first character; a component beginning with `.` keeps the dot plus the
   first character (`.config` → `.c`), so hidden directories stay visually
   distinct. The final component is always kept in full.
3. **Root preservation** — leading empty components (from root-absolute paths)
   re-emit the `/`, so `/var/log/syslog` becomes `/v/l/syslog` rather than
   `v/l/syslog`.
4. **Control stripping** — the abbreviated result passes through
   `strip_control` before returning, so even the abbreviation step cannot leak
   an ESC from a hostile path.

Worked examples from the tests:
`/home/me/projects/claude-code-statusline` → `~/p/statusline`,
`/home/me/p/c/statusline` → `~/p/c/statusline`,
`/var/log/syslog` (no home) → `/v/l/syslog`,
`/home/me/.config/statusline` → `~/.c/statusline`, and a bare relative
component `"tmp"` passes through unchanged
([`src/sanitize.rs`](repo://src/sanitize.rs#L186-L213)).

The directory segment is the only consumer. It emits the abbreviated path in
`theme.dir` with a leading space inside the colored run (matching the bash
`printf "${C_DIR} %s"`), and renders nothing when `cwd` is absent or empty
([`src/segment/directory.rs`](repo://src/segment/directory.rs#L9-L28)).
`home` comes from `RenderCtx` — injected by the render entry points, never read
inside the segment — so the TUI preview and the live hook abbreviate against
the same value ([`src/segment/mod.rs`](repo://src/segment/mod.rs#L20-L47)).

## Number and time formatters

### `fmt_tokens`: token totals with k/M scaling

`fmt_tokens(total: u64)` formats a token count the way the bash version did
([`src/sanitize.rs`](repo://src/sanitize.rs#L66-L74)):

- `< 1000` → verbatim (`0`, `999`)
- `>= 1000` → one-decimal `N.Nk` (`1000` → `1.0k`, `42300` → `42.3k`)
- `>= 1_000_000` → one-decimal `N.NM` (`1_550_000` → `1.6M`)

The scaling arithmetic in `fmt_scaled` is deliberately integer-only and
round-half-up: `dec = (rem * 10 + unit / 2) / unit`, carrying into the integer
part when the decimal reaches 10 (`9960` → `10.0k`). A carry that crosses the
`k` ceiling promotes the whole value to `M` (`999_950` → `1.0M` — the *old*
formatter would have said `1000.0k`); `M` is the top unit and never promotes,
so `999_950_000` renders `1000.0M`
([`src/sanitize.rs`](repo://src/sanitize.rs#L76-L95)). The boundary cases are
pinned explicitly: `999_949` stays `999.9k` while `999_950` jumps to `1.0M`
([`src/sanitize.rs`](repo://src/sanitize.rs#L227-L234)).

The only consumer is the context segment, which labels a window with `in N`,
`out N`, or the sum (with `saturating_add`) and renders the count in
`theme.token` ([`src/segment/context.rs`](repo://src/segment/context.rs#L25-L31)).

Note the sibling contract: **percentages** elsewhere in the context and
rate-limits segments are *not* passed through `fmt_tokens` — they go through a
local `pct_in_range` guard that accepts only `0..=999` after rounding, which
rejects a leaked epoch timestamp (e.g. `1_900_000_000` appearing as a percent)
while still allowing over-limit values
([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L40-L44),
[`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L281-L285)).
Both arms of the contract exist to keep hostile or corrupt input from
rendering as unbounded numbers.

### `fmt_reset`: the ticking countdown

`fmt_reset(target, now)` formats an adaptive "time until reset" countdown for
a future `resets_at` timestamp, both in epoch seconds
([`src/sanitize.rs`](repo://src/sanitize.rs#L98-L135)):

| Remaining | Shape | Example |
|---|---|---|
| ≥ 1 day | `Nd Nh` | `1d1h` |
| ≥ 1 hour | `Nh Nm` | `2h13m` |
| ≥ 1 minute | `Nm Ns` | `2m10s` |
| < 1 minute | `Ns` | `5s` |

It returns `None` when the target is missing (`<= 0` here means "no value") or
already in the past — so a countdown never renders a negative or zero
remainder. The `diff <= 0` guard and its exact 0/1 boundary are pinned by a
CR-16 regression test (`fmt_reset(now, now)` → `None`; `fmt_reset(now + 1,
now)` → `"1s"`) ([`src/sanitize.rs`](repo://src/sanitize.rs#L329-L336)).

The rate-limits segment uses it for both its 5-hour and weekly windows: each
window renders its reset countdown in `theme.reset` only when `fmt_reset`
returns `Some`, so a window whose `resets_at` is absent or past shows its
percentage without a countdown
([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L46-L66),
[`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L150-L165)).

### `fmt_span`: the compact duration

`fmt_span(secs, with_days)` renders a positive second count compactly
([`src/sanitize.rs`](repo://src/sanitize.rs#L137-L171)):

- `with_days: true` — spans ≥ 24h become `Nd Nh` (`90_000` → `1d1h`); below
  that, `HhMMm` with a zero-padded two-digit minute (`1h58m`), `Nm`, or `Ns`.
- `with_days: false` — hours never fold into days: a 25-hour session renders
  `25h00m` rather than `1d1h`. This is the shape the session-duration readout
  wants — wall-clock time keeps counting up in hours.
- Zero or negative input clamps to `0s`.

The flag exists because the two consumers want different granularity at the
day boundary, and the doc comment explicitly contrasts `fmt_span` with
`fmt_reset` ([`src/sanitize.rs`](repo://src/sanitize.rs#L137-L148)):

> Distinct from `fmt_reset`, which shares the arithmetic but not the shape: it
> leaves the minute unpadded and carries seconds alongside minutes (`2m10s`),
> because a countdown ticking toward zero wants the finer grain.

Consumers: the **burn** segment renders its range-to-empty ETA with
`with_days: true`, clamped by `eta_secs.min(time_to_reset)` so the projection
never outlives the current window
([`src/segment/burn.rs`](repo://src/segment/burn.rs#L156-L158)); the
**duration** segment renders session wall-clock with `with_days: false`
([`src/segment/duration.rs`](repo://src/segment/duration.rs#L15-L25)).

`fmt_span` replaced two *former* formatters — `segment::burn::fmt_eta` and
`segment::duration::fmt_duration` — and the module keeps their verbatim
implementations as `reference` fixtures for differential, property-style
tests: every second in `0..10_000_000` (stepped by 97, roughly 116 days of
granularity) must format byte-identically to the originals, and the day/hour
boundaries (`1, 59, 60, 61, 3599, 3600, 3601, 86_399, 86_400, 86_401`) are
hit explicitly ([`src/sanitize.rs`](repo://src/sanitize.rs#L246-L322)). This
is the strongest guarantee in the module: a refactor that is "close enough"
visually fails the tests.

## The ANSI stripper: one stripper, two consumers

The status renderer emits ANSI SGR codes (colors and resets) and — in icon-ful
styles — Unicode glyphs. Two downstream consumers need to see through those
codes to the *visible* text: the **auto layout's width computation** and the
**plain-text float readout**. Both use the same `strip_ansi`
([`src/render/float.rs`](repo://src/render/float.rs#L90-L117)):

- Any CSI sequence (ESC `[`, then parameter bytes `0x30–0x3F` and intermediate
  bytes `0x20–0x2F`, up to the final byte `0x40–0x7E`) is removed entirely.
  It terminates at its first final byte, not specifically at `m` — the width
  test `\x1b[31abc` measures `2` columns because the sequence ends at `a`.
- A lone ESC not followed by `[` drops itself and its single follower (the
  writer never emits these).

`visible_width` documents the identity explicitly: it strips via
`crate::render::strip_ansi` — *"the same stripper the plain-text float readout
uses, so the two cannot disagree about what counts as visible"* — and then
counts columns with the `unicode-width` crate
([`src/render/width.rs`](repo://src/render/width.rs#L1-L23)). This matters
because the auto layout's wrap decisions and the float's byte count must agree
on what `\x1b[38;5;33m` contributes (nothing) and what `⚡` contributes (two
columns, per the migration from the hand-maintained width table documented in
[the render pipeline](../architecture/render-pipeline.md)).

## Locale-based clock detection

The clock segment renders the current time as `◷ 02:45 pm` (12h) or
`◷ 14:45` (24h), controlled by `thresholds.clock_mode` with four modes:
`"auto"` (default), `"12h"`, `"24h"`, and `"off"`
([`src/segment/clock.rs`](repo://src/segment/clock.rs#L1-L10)).

Under `"auto"` the 12h/24h preference is detected from the environment, but —
consistently with the crate's determinism rule — only at the *segment's*
boundary via a once-per-process `LazyLock`:

- The **locale** is read from `LC_TIME`, falling back to `LC_ALL`, then
  `LANG`; `C`, `POSIX`, and `C.UTF-8`-style locales resolve to 24h
  ([`src/segment/clock.rs`](repo://src/segment/clock.rs#L57-L77)).
- The **language** and **country** are parsed from the locale string
  (`en_US.UTF-8` → `en`, `US`): language is the part before `_`/`.`, country
  the two ASCII characters after the first `_` (a multibyte country must yield
  `None`, never a panic)
  ([`src/segment/clock.rs`](repo://src/segment/clock.rs#L44-L55)).
- A static `TWELVE_H_COUNTRIES` table lists the ~47 countries whose dominant
  convention is 12-hour; the one notable exception is `fr` + `CA` (Canadian
  French), which prefers 24h and is overridden explicitly
  ([`src/segment/clock.rs`](repo://src/segment/clock.rs#L26-L42)).

Rendering itself is time-crate arithmetic with no syscalls: the offset comes
from `ctx.tz_offset_seconds` (injected by the render entry point, whose live
path obtains it once from `UtcOffset::current_local_offset` with a 0-UTC
fallback) ([`src/segment/clock.rs`](repo://src/segment/clock.rs#L96-L108)),
and the format uses const `format_description!` templates
([`src/segment/clock.rs`](repo://src/segment/clock.rs#L111-L118)). The segment
returns `false` (emits nothing) when the mode is `off`, `now` is negative, or
the injected offset/`now` cannot form a valid local time
([`src/segment/clock.rs`](repo://src/segment/clock.rs#L121-L143)). Because
`tz_offset_seconds` travels in `RenderCtx`, the TUI preview and the live hook
agree on the displayed hour even when the system timezone changes between
renders.

## Architecture: purity, determinism, and the test story

The module is deliberately free of I/O and environment reads — `now`, `home`,
and `tz_offset_seconds` are injected through `RenderCtx` precisely so these
helpers see deterministic inputs in every caller (live hook, smoke render, TUI
preview, float). The unit tests in-module cover the formatter contracts
inline, and the module's differential tests against the verbatim pre-merge
reference implementations make byte-identical behavior a property of the suite
rather than a claim.

This is also why there is **no sanitization at the writer**: `SegmentWriter`
emits verbatim, and `strip_control` is applied once, at the read boundary of
each host-provided string. Keeping the two roles separate means the writer
never has to guess which strings are hostile, and the sanitizer never has to
know what the writer will paint around them — a hostile branch name cannot
slip through a path that only emits it, and a numeric formatter cannot
accidentally preserve a control byte.

### Related pages

- [Render pipeline (hot path)](../architecture/render-pipeline.md) — where the helpers are called: segment composition, auto layout width math, and the float readout.
- [Segment system](segments.md) — the `Segment` seam, `RenderCtx`, and the sanitization contract of `SegmentWriter`.
- [Segments catalog](segments.md) — per-segment contracts, including which segments sanitize which host fields.
