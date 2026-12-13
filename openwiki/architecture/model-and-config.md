---
type: architecture-guide
title: Model, config, and input parsing
description: The shared data contract every segment, theme, and style is written against — InputData (Claude Code hook JSON), Config and Thresholds (user TOML), Theme and Style, and the boundary between the infallible-parse philosophy and the typed-error setup path.
tags: [architecture, data-model, configuration, parsing, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-6676bf05b7330b243f0ed91f
    resource: repo://src/model/palette.rs
  - id: openwiki-source-3cc7f3c7b930ee9387b11a58
    resource: repo://src/model/style.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-5e9d0d3a793adb710baab135
    resource: repo://src/segment/context.rs
  - id: openwiki-source-55299418ce7215e62b1fc874
    resource: repo://src/segment/cost.rs
  - id: openwiki-source-caed7c213e3bf4afc1854652
    resource: repo://src/segment/dev_context.rs
  - id: openwiki-source-4f00275a3586819a520cbe3d
    resource: repo://src/segment/duration.rs
  - id: openwiki-source-ac5b3d1ae4cbd2dfd024bd54
    resource: repo://src/segment/lines.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-551bfbd71774ea4fd0b8f063
    resource: repo://src/setup.rs
  - id: openwiki-source-c5d0aaf913f55a00eb2e5796
    resource: repo://src/styles/mod.rs
  - id: openwiki-source-079dcbc1bf8b946f21372942
    resource: repo://src/themes/mod.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Model, config, and input parsing

`src/model` owns no I/O and no rendering. It defines the data shapes that the
render path, the TUI, and every segment, theme, and style are written against:
parsed hook input, user configuration, thresholds, colors/themes, and styles.
The render line and the TUI configurator both build on this same contract, so a
live preview can never diverge from what the hook emits (see
[`src/lib.rs`](repo://src/lib.rs#L1-L9) and
[the segment system](segment-system.md)).

## The two halves of the contract

| Shape | Source | Philosophy |
|---|---|---|
| `InputData` | Claude Code hook JSON (stdin) | **Infallible parse** — every malformed field degrades, never aborts |
| `Config` / `Thresholds` | User TOML (`config.toml`) | Missing file ⇒ defaults; malformed file ⇒ `ConfigError::Parse` surfaced |
| `Theme` / `Style` | Built-in registries | Pure data, selected by name; unknown names fall back to the default |

The infallible-parse philosophy is deliberately **not** applied to the setup
path: `src/setup.rs` patches Claude Code's user-owned `settings.json`, and
malformed input there must surface as a typed `SetupError` per the project's
error-handling conventions, rather than silently degrading to a default
([`src/setup.rs`](repo://src/setup.rs#L1-L10)). The render path can afford to be
forgiving because it is a display-only best effort; setup mutates a foreign
file and must not guess.

## Config: user TOML

`Config` is a serde struct with `#[serde(default)]` on every field, persisted
as pretty TOML ([`src/model/config.rs`](repo://src/model/config.rs#L112-L137)):

```rust
pub struct Config {
    pub theme: String,      // default "tokyo-night"
    pub style: String,      // default "powerline"
    pub segments: Vec<SegmentKind>, // default: SegmentKind::DEFAULT (8 segments)
    pub thresholds: Thresholds,
}
```

Because of `#[serde(default)]`, a sparse config file is valid — every missing
key silently keeps its default. The default config renders the 8-segment
`SegmentKind::DEFAULT` layout with the Tokyo Night palette and Powerline style.

### `Config::load` semantics

`Config::load(path)` has three distinct outcomes
([`src/model/config.rs`](repo://src/model/config.rs#L139-L169)):

1. **File missing** ⇒ `Ok(Config::default())`. Config-less operation is a
   first-class, supported state — claudebar works with no config file at all.
2. **File present but unparseable** ⇒ `Err(ConfigError::Parse)`. The caller is
   expected to surface this.
3. **File present but unreadable** (permissions, I/O) ⇒ `Err(ConfigError::Io)`.

`Config::load_or_default` (used when no explicit path is given) swallows even
parse errors and returns defaults, while the CLI's `resolve_config` in
[`src/main.rs`](repo://src/main.rs#L54-L89) prints a warning to stderr and
falls back to defaults when a present file fails to parse. `Config::save`
writes atomically, using mode `0o600` when it creates the file (subject to the
umask), follows symlink chains (up to 40 links, rejecting cycles without
replacing the link), and preserves an existing file's permissions.

The default path is `$XDG_CONFIG_HOME/claudebar/config.toml`, falling back to
`$HOME/.config/claudebar/config.toml` — resolved by `src/paths.rs` per the XDG
base-directory spec, where an explicit-but-empty `XDG_*` variable counts as
unset ([`src/paths.rs`](repo://src/paths.rs#L1-L45)). `src/paths.rs` also owns
the cache directory used by the burn-rate samples and the rate-limit sync
store, so the three consumers cannot drift apart.

### Segments: presence and order

`Config.segments: Vec<SegmentKind>` encodes both *which* segments are enabled
(presence) and their *render order*. `SegmentKind` is serialized kebab-case
(`rate-limits`, `dev-context`), and `SegmentKind::from_kebab` reuses serde's
rename mapping so the name table lives in one place
([`src/model/config.rs`](repo://src/model/config.rs#L15-L84)).

- `SegmentKind::ALL` — canonical order of the 11 renderable segments.
- `SegmentKind::DEFAULT` — the 8 default segments (Directory, Git, Model,
  Context, Lines, RateLimits, Cost, Duration), mirroring the bash statusline's
  segment order (with `lines` placed between `context` and `rate-limits`),
  which deliberately differs from `ALL`; the parity is pinned by the
  `default_matches_bash_layout` test.
- `UpdateNotice` is retained for reading existing configurations but is never
  part of a user's list — the notice is automatic and appended at render time.

### Thresholds

`Thresholds` holds every numeric/behavioral knob
([`src/model/config.rs`](repo://src/model/config.rs#L86-L160)):

| Key | Default | Meaning |
|---|---|---|
| `warn` | `50` | Bar turns warn-colored at/above this percent |
| `crit` | `80` | Bar turns crit-colored at/above this percent |
| `weekly_show_at` | `75` | Weekly rate-limit window shown only once usage reaches this percent |
| `bar_width` | `6` | Width in cells of every progress bar |
| `cost_decimals` | `2` | Decimal places for the cost segment (0–4) |
| `clock_mode` | `"auto"` | Clock display: `auto`, `12h`, `24h`, or `off` |
| `burn_lookback` | `600` | Burn-rate lookback window in seconds (10 min) |
| `float` | `false` | Enable the plain-text float readout (best-effort side effect) |
| `float_segments` | `"model context cost"` | Segments rendered into the float readout |
| `float_sep` | `"  ·  "` | Separator between adjacent float segments |
| `float_file` | `~/.claude/claudebar-float.txt` | Where the float readout is written (`~` expands to `$HOME`) |
| `layout` | `"fixed"` | `fixed` (one line) or `auto` (responsive wrap) |
| `max_lines` | `3` | Auto only — max lines to wrap into |
| `wrap_margin` | `4` | Auto only — columns kept free on the right |
| `limit_sync` | `false` | Opt-in cross-session rate-limit sync |

Threshold consumers: `warn`/`crit` drive the context, rate-limits, and burn bar
coloring ([`src/segment/context.rs`](repo://src/segment/context.rs#L43-L52));
`bar_width` sizes every bar; `clock_mode` gates the clock segment; `burn_lookback`
defines the burn regression window ([`src/segment/burn.rs`](repo://src/segment/burn.rs#L1-L14));
`layout`/`max_lines`/`wrap_margin` select between `render_fixed` and the
responsive-wrap `render_auto` ([`src/render/mod.rs`](repo://src/render/mod.rs#L90-L95));
`limit_sync` switches the rate-limits segment from per-session snapshots to the
shared high-water-mark store ([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L104-L141)).

Neither `Config` nor `Thresholds` sets `deny_unknown_fields` — load-bearing:
retired keys (e.g. the never-read `name_max` and `model_show_effort`) and
unknown keys in real user config files must keep loading, pinned by the
`retired_and_unknown_threshold_keys_are_ignored` test
([`src/model/config.rs`](repo://src/model/config.rs#L238-L283)).

## InputData: the forgiving parse

`InputData` is the parsed shape of the JSON Claude Code writes to the hook's
stdin. Every field is optional and independently absent
([`src/model/input.rs`](repo://src/model/input.rs#L19-L49)):

| Sub-object | Fields | Consumed by |
|---|---|---|
| `cwd` | string | `directory`, `git` |
| `context_window` | `total_input_tokens`, `total_output_tokens`, `used_percentage` (can exceed 100) | `context` |
| `rate_limits` | `five_hour`/`seven_day` windows (`used_percentage`, `resets_at`) | `rate_limits`, `burn` |
| `model` | `display_name` | `model` |
| `effort` | `level` (`low`–`max`; absent for models without the param) | `model` |
| `pr` | `number`, `review_state` | `dev_context` |
| `worktree` | `name` | `dev_context` (via `worktree_name()`) |
| `workspace` | `git_worktree` (fallback when `worktree` absent) | `dev_context` (via `worktree_name()`) |
| `agent` | `name` (active sub-agent) | `dev_context` |
| `cost` | `total_cost_usd`, `total_lines_added`, `total_lines_removed`, `total_duration_ms` | `cost`, `lines`, `duration` |
| `output_style` | `name` | parsed but not consumed by any current segment |

The parse philosophy, mirroring jq's `tonumber? // <default>`
([`src/model/input.rs`](repo://src/model/input.rs#L1-L17)):

- Every numeric field is wrapped in `Coerce<T>`, a forgiving deserializer: a
  number, numeric string, or `null` becomes `Some`/`None`, and any other type
  (bool, array, object, unparseable string) degrades *that one field* to
  `None` instead of aborting the whole parse
  ([`src/model/input.rs`](repo://src/model/input.rs#L241-L285)).
- Optional strings (`optional_string`) and optional blocks (`optional_block`)
  treat unexpected types as absent — an array where a worktree object was
  expected yields `None`, not an error.
- `InputData::parse` never fails: invalid JSON falls back to
  `InputData::default()` so the caller still renders a (possibly empty) line
  ([`src/model/input.rs`](repo://src/model/input.rs#L211-L218)).

`Coerce<T>` performs deliberate, range-checked f64→integer conversions. The
guards reject the rounding gap exactly: `u64::MAX as f64` rounds up to 2^64
and `i64::MAX as f64` rounds up to 2^63, so those exact float values (which a
naive cast would silently wrap) are rejected with strict `<` bounds
([`src/model/input.rs`](repo://src/model/input.rs#L268-L335)). The coercion
contract is pinned at the trust boundary by the `coercion_table_is_unchanged`
corpus test. One deliberate hard-failure remains: a malformed JSON *token*
such as `1e400` is still a serde error that aborts the object parse, and
`InputData::parse` then falls back to `Default` — only
well-formed-but-wrong-typed values degrade field-locally.

Segments read `InputData` through a shared `RenderCtx`; the `worktree_name()`
helper resolves `worktree.name` first and falls back to
`workspace.git_worktree` ([`src/model/input.rs`](repo://src/model/input.rs#L219-L229)).

## Theme: a fixed struct of named color slots

A `Color` is a 256-color ANSI index rendered as `\e[38;5;<n>m`, written into
the buffer by `Color::write_fg` (test-only `fg()` builds an owned string)
([`src/model/palette.rs`](repo://src/model/palette.rs#L1-L35)).

A `Theme` is a **fixed struct** (not a map) of 21 named semantic color slots —
`dir`, `git_branch`, `ahead`, `behind`, `modified`, `untracked`, `token`,
`bar_ok`, `bar_warn`, `bar_crit`, `bar_track`, `separator`, `dim`, `reset`,
`model`, `stash`, `lines`, `cost`, `duration`, `clock`, `effort`, `burn`.
Adding a slot is a compile error in every theme that omits it, so a theme can
never silently miss a color ([`src/model/palette.rs`](repo://src/model/palette.rs#L37-L90)).

All built-in themes live in `src/themes/mod.rs` as `pub const` values (no
per-theme module, no merge-conflict surface), registered at the bottom by the
`registry!` macro. The macro generates `NAMES` (display order) and `get(name)`
(name lookup with a fallback to the default `TOKYO_NIGHT` for unknown names)
from a single list, so a name can never exist without a matching arm — the
`rounded` style once sat in `NAMES` with no arm in `get()`, silently resolving
to Powerline, a bug the macro now makes impossible
([`src/lib.rs`](repo://src/lib.rs#L42-L95),
[`src/themes/mod.rs`](repo://src/themes/mod.rs#L340-L353)).

## Style: pure data

A `Style` is pure data: the separator glyph, a `window_gap` glyph (lighter,
for joins *inside* one segment), an `icons` toggle, a `GlyphSet` of 23 glyphs
(branch, ahead/behind, context, token, clock, effort, worktree, PR markers,
agent, cost, duration, time, burn, ...), and bar characters (`bar_fill`,
`bar_empty`, and optional `bar_dots` quarter-step glyphs)
([`src/model/style.rs`](repo://src/model/style.rs#L1-L85)).

Segments never branch on the style — they only read these fields. With
`icons: false` (minimal/ASCII styles), `SegmentWriter::icon` becomes a no-op,
so glyph suppression needs no per-segment branching. The ASCII fallback style
is just a `GlyphSet` of ASCII characters with `#`/`-` bar chars. The style
registry in `src/styles/mod.rs` uses the same `registry!` macro with
`POWERLINE` as the fallback; `PartialEq` on `Style` lets the registry assert
every registered name resolves to a distinct style.

## The boundaries in practice

- **Render path**: stdin JSON → `InputData::parse` (never fails) + `Config`
  via `resolve_config` (warns and defaults on parse errors) → `render_line`
  ([`src/main.rs`](repo://src/main.rs#L99-L118)).
- **Setup path**: `src/setup.rs` deliberately diverges — `settings.json` is a
  foreign, user-owned file, and `SetupError::{Io, Parse, Changed}` surface
  real problems instead of degrading ([`src/setup.rs`](repo://src/setup.rs#L1-L10)).
- **Sanitization**: host-provided strings (`display_name`, `effort.level`,
  PR/worktree/agent names) are stripped of control bytes before emission — see
  [sanitization and formatting](../concepts/sanitization-and-formatting.md).
- **Themes and styles**: registry resolution by name with default fallback —
  see [themes and styles](../concepts/themes-and-styles.md) and the segment
  contract in [segment system](segment-system.md).

## Related

- [Segment system](segment-system.md) — `RenderCtx`, the `Segment` trait, and
  how `SegmentKind::as_segment` resolves kinds to implementations
- [Themes and styles](../concepts/themes-and-styles.md) — the registries and
  contributing new palettes/styles
- [Sanitization and formatting](../concepts/sanitization-and-formatting.md) —
  control-byte stripping and token formatting applied to `InputData` values
- [Setup statusline](../workflows/setup-statusline.md) — the typed-error path
  that intentionally diverges from the infallible parse philosophy
