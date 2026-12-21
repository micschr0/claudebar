---
type: concept
title: Themes and styles
description: How claudebar separates color (Theme) from glyph/decoration (Style), the registry! macro that keeps name tables and match arms in sync, and the theme × style resolution that flows into SegmentWriter.
tags: [theme, style, rendering, registry, config, glyphs, colors]
verified:
  - by: openwiki/0.10.1
    at: 2026-12-21T03:31:23.086Z
sources:
  - id: openwiki-source-058fc071169e55002128500a
    resource: repo://CONTRIBUTING-themes.md
  - id: openwiki-source-f317ee207e1653d2033c81a4
    resource: repo://CONTRIBUTING.md
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-6676bf05b7330b243f0ed91f
    resource: repo://src/model/palette.rs
  - id: openwiki-source-3cc7f3c7b930ee9387b11a58
    resource: repo://src/model/style.rs
  - id: openwiki-source-f8dfbb6a10fc50e65133b3f7
    resource: repo://src/render/bar.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-caed7c213e3bf4afc1854652
    resource: repo://src/segment/dev_context.rs
  - id: openwiki-source-c5d0aaf913f55a00eb2e5796
    resource: repo://src/styles/mod.rs
  - id: openwiki-source-079dcbc1bf8b946f21372942
    resource: repo://src/themes/mod.rs
  - id: openwiki-source-d498d54938db40c967e5c84b
    resource: repo://src/tui/app.rs
  - id: openwiki-source-f1010f412e64365e722e378c
    resource: repo://src/tui/preview.rs
generated: { by: "opencode", at: "2026-12-21T03:31:23.086Z" }
---

# Themes and styles

claudebar splits everything that controls how the status line looks into two
orthogonal, pure-data concepts:

- **Theme** — the *color* of every semantic role (`dir`, `git_branch`, `ahead`,
  …). A theme knows nothing about glyphs or separators.
- **Style** — the *glyphs and decoration*: separator characters, icon toggle,
  bar characters, and the full glyph set. A style knows nothing about color.

This separation lets any theme be combined with any style: `powerline` in
`tokyo-night` looks different from `powerline` in `dracula`, and `ascii` in
`tokyo-night` renders the same semantic data without Nerd Font icons. Neither
the theme registry nor the style registry is aware of the other.

## Style — pure data, no branching

A [`Style`](../../src/model/style.rs#L35-L85) is a plain `Copy` struct of
`&'static str` and `char` fields:

- **`separator`** — glyph placed between adjacent non-empty segments, painted
  in the theme's `separator` color with a space on each side.
- **`window_gap`** — glyph marking the join between two related "windows"
  inside one segment (e.g. rate-limits' 5-hour/weekly gauges), painted in the
  theme's `dim` color — deliberately lighter than `separator`.
- **`icons`** — when `false`, icons are suppressed entirely (minimal /
  pure-text styles).
- **`glyphs`** — the [`GlyphSet`](../../src/model/style.rs#L8-L34), a
  fixed struct of 23 semantic glyph slots (`branch`, `ahead`, `behind`,
  `modified`, `untracked`, `context`, `token`, `clock`, `weekly`, `reset`,
  `model`, `effort`, `worktree`, `pull_request`, `review_ok`, `review_fail`,
  `agent`, `stash`, `lines`, `cost`, `duration`, `time`, `burn`), stored as
  `&'static str` because several glyphs are multi-byte.
- **`bar_fill`** / **`bar_empty`** — the two binary bar cells.
- **`bar_dots`** — `Option<[char; 5]>`: `None` selects the binary fill/empty
  bar; `Some` selects the quarter-step dot-meter bar.

The design rule is that **segments never branch on the style** — they only read
these fields. The ASCII fallback, for instance, is just a `GlyphSet` of ASCII
characters with `icons = false` and `#`/`-` bar chars. `GlyphSet` derives
`PartialEq` specifically so the registry test can assert that every registered
name resolves to a distinct style.

### Built-in styles

All styles live as `pub const` values in
[`src/styles/mod.rs`](../../src/styles/mod.rs), with no per-style module (and
therefore no merge-conflict surface). The built-ins are:

| name | separator | icons | notes |
|------|-----------|-------|-------|
| `powerline` | U+E0B1 (PUA) | yes | Nerd Font glyphs |
| `lean` | *none* | yes | shares `POWERLINE.glyphs` |
| `plain` | `\|` | no | byte-identical to `ascii` except `worktree` `+` |
| `rounded` | U+E0B5 (PUA) | yes | shares `POWERLINE.glyphs` |
| `minimal` | `·` | no | review markers are real Unicode (`√`, `×`), not PUA |
| `unicode` | `❯` | yes | full Unicode glyph set, no PUA |
| `ascii` | `\|` | no | pure ASCII, empty where no icon fits |
| `dots` | U+E0B1 | yes | powerline decoration with quarter-step dot-meter bars |

`plain` is documented as byte-identical to `ascii` apart from `worktree`;
spelling out all 23 glyphs again would be a second copy to keep in sync, so it
uses struct-update syntax `{ worktree: "+", ..ASCII.glyphs }`. `minimal` overrides
only `review_ok`/`review_fail` because those markers bypass
`SegmentWriter::icon` and so must not be Nerd Font PUA even in an icons-off
style.

## Theme — a fixed struct of color slots

A [`Theme`](../../src/model/palette.rs#L49-L90) is deliberately a **fixed
struct, not a map**: adding a slot is a compile error in every theme that omits
it, so a theme can never silently miss a color. Every slot is a
[`Color(u8)`](../../src/model/palette.rs#L8-L9) — a 256-color ANSI index
rendered as `\e[38;5;<n>m`. `Color::write_fg` appends the SGR sequence into an
existing buffer (the render hot path avoids allocating); a test-only
`Color::fg` builds an owned escape string for assertions. The shared
`RESET` constant (`\x1b[0m`) ends every colored run.

The semantic slots are: `dir`, `git_branch`, `ahead`, `behind`, `modified`,
`untracked`, `token`, `bar_ok`, `bar_warn`, `bar_crit`, `bar_track`,
`separator`, `dim`, `reset`, `model`, `stash`, `lines`, `cost`, `duration`,
`clock`, `effort`, and `burn`. The three `bar_*` thresholds form the
warn/crit/track gradient used by progress bars.

### Built-in themes

All themes live as `pub const` values in
[`src/themes/mod.rs`](../../src/themes/mod.rs), again with no per-theme
module. The built-ins are `tokyo-night` (the default), `ayu-mirage`,
`catppuccin`, `cobalt2`, `everforest-dark`, `github-dark`, `gruvbox`,
`kanagawa-wave`, `moonfly`, `night-owl`, `nord`, `one-dark`, `dracula`,
`rose-pine`, `sonokai`, and `solarized-dark`.

The theme registry carries an extra test — `bar_thresholds_distinct` — that
for every registered name asserts `bar_ok`, `bar_warn`, and `bar_crit` are all
pairwise distinct, so a palette can never produce an invisible bar gradient.

## The `registry!` macro keeps names and arms in sync

Both registries are declared by the same
[`macro_rules! registry`](../../src/lib.rs#L46-L92) in `src/lib.rs`, invoked
as `crate::registry! { Style, POWERLINE, "powerline" => POWERLINE, … }`. From
one list of entries it generates:

- **`NAMES`** — every built-in name in display order.
- **`get(name)`** — a match that resolves a name to its value, with `_ =>
  $fallback` for unknown names (used by `run_init`/`run_edit` default handling
  and by the config path).
- An injected **test** (`every_name_resolves_to_a_distinct_value`) that walks
  `NAMES`, calls `get` on each, and panics if any name resolves to the same
  value as another — i.e. if a name's match arm is missing.

The macro exists because that failure mode was not hypothetical: `rounded` sat
in `styles::NAMES` with no arm in `get()` for its entire life, silently
resolving to Powerline, and the per-field tests of the day could not see it.
Generating `NAMES` and `get()` from the same list means a name can never exist
without a matching arm, and the distinctness test closes the loop so a name
cannot silently collapse onto its fallback.

## Adding a theme or style

Follow [`CONTRIBUTING-themes.md`](../../CONTRIBUTING-themes.md) for a theme:
copy a `pub const` in `src/themes/mod.rs`, fill every color slot, add one
`registry!` arm, then preview across the eight styles. Regenerating the promo
gallery needs Bash 4 or newer and Python 3; a new theme adds six rows to
`tests/golden/render_matrix.txt`, regenerated with
`UPDATE_MATRIX=1 cargo test --test render_matrix`. The general PR gate
(formatting, all-feature Clippy, and tests) lives in `CONTRIBUTING.md`. For a
style, add a `Style` constant (and a `GlyphSet` if needed) in
`src/styles/mod.rs` and add one arm to its registry. Both derive their names
and lookup from that single registration.

## Theme × style resolution and the render path

Resolution happens at the top of the render path in
[`render_configured`](../../src/render/mod.rs#L32-L62):

```rust
let theme = themes::get(&cfg.theme);
let style = styles::get(&cfg.style);
```

Both are pulled from the active `Config` (which defaults to
`theme: "tokyo-night"` and `style: "powerline"` in
[`Config::default`](../../src/model/config.rs#L156-L164)). The resolved pair
is stored in a `RenderCtx` and handed to
[`SegmentWriter`](../../src/render/writer.rs#L10-L24), the single place
segments emit colored, glyph-decorated text. Centralizing emission there means
a segment never embeds a raw ANSI code, never hardcodes a theme color, and
never decides whether icons render — it just calls `SegmentWriter` methods
(`colored`, `colored_with`, `icon`, …) and the active theme × style does the
rest. `SegmentWriter::new` takes `&Theme` and `&Style` together, so every
rendered segment automatically composes the configured pair.

The same `themes::get`/`styles::get` pattern is used wherever a sample is
rendered: the live status line, the TUI preview (`src/tui/preview.rs`), width
measurement (`src/render/width.rs`), and the float emitter.

## No-Nerd-Font fallback

When claudebar cannot detect a Nerd Font it falls back to the `unicode` style,
which needs no PUA glyphs. Both `run_init` and `run_edit` share
[`default_config_with_font_check`](../../src/main.rs#L184-L196): it builds a
default `Config`, calls `claudebar::setup::check_nerd_font()`, and — if no
Nerd Font is found — overrides `cfg.style = "unicode"` and returns that a
fallback was applied so the caller can print the "install a Nerd Font" hint
(including a `brew install --cask font-hack-nerd-font` suggestion on macOS).
A test in `main.rs` asserts the fallback leaves `cfg.style == "unicode"`.

## Related pages

- [Sanitization and formatting](security-and-sanitization.md) — the
  pre-render control-character stripping that runs before `SegmentWriter` emits.
- [Segments catalog](segments.md) — the segments whose glyphs and
  colors the theme × style pair decorates.
