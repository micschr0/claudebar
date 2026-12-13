---
type: workflow-guide
title: TUI configurator (feature-gated)
description: How `claudebar config` runs the ratatui/crossterm configurator — the two-panel edit model over segments, themes, styles and thresholds, the real-render-path live preview, the guarded reset/quit/reorder states, and the atomic TOML save back to the config path.
tags: [tui, configurator, ratatui, crossterm, config, preview, keybindings, feature-gate]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:19:34.701Z
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-d498d54938db40c967e5c84b
    resource: repo://src/tui/app.rs
  - id: openwiki-source-344d0ae26e653accaaef1142
    resource: repo://src/tui/mod.rs
  - id: openwiki-source-f1010f412e64365e722e378c
    resource: repo://src/tui/preview.rs
  - id: openwiki-source-2cbce1a3d1f3f268d3a01667
    resource: repo://src/tui/sample.rs
  - id: openwiki-source-a6fdc4ded58d02706bae607e
    resource: repo://src/tui/ui.rs
  - id: openwiki-source-e6078ff042c5d55219bff634
    resource: repo://tests/cli_config_commands.rs
generated: { by: "opencode", at: "2026-12-13T18:19:34.701Z" }
---

# TUI configurator (feature-gated)

`claudebar config` opens an interactive, full-screen configurator for
`config.toml`. It is the only command that writes claudebar's own config
through a UI: everything it edits is the same [`Config`](repo://src/model/config.rs#L147-L154)
the render path consumes, and the preview it shows comes from the same
rendering code; only the environment they inject and the live-only side
effects differ (see [Preview pipeline](#preview-pipeline)).

## Feature gate and entry point

The configurator is behind the `tui` cargo feature, which is in `default`
([`Cargo.toml`](repo://Cargo.toml#L18-L22)). A `--no-default-features` build
still renders, but `config` refuses to start and points at the TOML route
([`src/main.rs`](repo://src/main.rs#L111-L134)):

```
claudebar: built without the `tui` feature — configurator unavailable.
Edit the TOML config directly (see `claudebar init --print`).
```

On a `tui` build, `run_config` resolves the path from the `--config` override
(top-level or subcommand-level, via `effective_overrides`) and falls back to
[`Config::default_path`](repo://src/model/config.rs#L171-L173), then calls
`claudebar::tui::run(path)` ([`src/main.rs`](repo://src/main.rs#L111-L134)).

## Startup, load, and terminal lifecycle

`run` loads the config **before** touching the terminal
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L80-L92)): a missing file yields
`Config::default()`, while a present-but-malformed file surfaces as
`ConfigError::Parse` and the process exits `1` without ever entering the
alternate screen. The test `malformed_config_is_returned_before_entering_terminal`
pins exactly that, and also asserts the broken file is left byte-for-byte
untouched ([`src/tui/mod.rs`](repo://src/tui/mod.rs#L510-L535)).

Terminal state is owned by a RAII guard ([`src/tui/mod.rs`](repo://src/tui/mod.rs#L36-L71)):
it enables raw mode, enters the alternate screen, enables mouse capture, and
its `Drop` disables raw mode, mouse capture and the alternate screen again —
so an early `?` or a returned error attempts to restore the user's terminal.
Cleanup is best effort: every step in `Drop` ignores its own error, so a
failing restore step leaves that part of the terminal state behind. One case the guard
cannot cover is a panic in a release build: `release` (and `dist`) set
`panic = "abort"`, so the process aborts without unwinding and `Drop` never
runs ([`Cargo.toml`](repo://Cargo.toml#L44-L53)).

The event loop draws, polls for 200 ms, dispatches key or mouse events, and
exits when `app.should_quit` is set
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L94-L116)).

## Layout and the four sections

The screen is a two-panel layout with a preview strip
([`src/tui/ui.rs`](repo://src/tui/ui.rs#L55-L110)): a left menu showing each
section's current value, and the right detail list for the selected section.
The menu title gains a `●` marker while the config differs from the last
loaded-or-saved snapshot ([`src/tui/ui.rs`](repo://src/tui/ui.rs#L108-L127),
[`src/tui/app.rs`](repo://src/tui/app.rs#L123-L126)). The four sections are
fixed by `menu_cursor` 0–3 — **Segments**, **Theme**, **Style**,
**Thresholds** — and each section's item list length comes from `detail_len`
([`src/tui/app.rs`](repo://src/tui/app.rs#L336-L344)): all `SegmentKind::ALL`
variants, `themes::NAMES` (16 palettes), `styles::NAMES` (the 8
glyph/decoration styles), and six threshold fields.

## Key map

| Key | Effect |
| --- | --- |
| `h` / `←`, `l` / `→`, `Tab`, `Shift-Tab` | Switch panel focus (both tab directions toggle) |
| `j` / `↓`, `k` / `↑` | Move within the focused panel |
| `g`, `G` | Jump to the first / last item of the detail panel |
| `1`–`4` | Jump to a section and focus the detail panel |
| `Space` | Toggle the segment under the cursor (Segments section, right panel) |
| `m` | Enter reorder mode for an enabled segment (Segments section, right panel) |
| `-`, `=`, `_`, `+` | Nudge the threshold under the cursor by −1, +1, −5, +5 (Thresholds section, right panel) |
| `Space` / `Enter` | Cycle `clock_mode` (`auto → 12h → 24h → off`) and `layout` (`fixed ↔ auto`) |
| `s` | Save |
| `r` | Reset to defaults (two-press guard) |
| `p`, `P` | Cycle the preview sample forward / backward |
| `?` | Toggle the help overlay |
| `q`, `Esc` | Quit (confirmation when the config is dirty) |

Two details are easy to miss. `g`/`G` only move the cursor — unlike `j`/`k`
they do **not** apply the highlighted theme or style, because that
move-is-select step lives on the arrow/`j`/`k` paths
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L297-L340)). And the segment and
threshold keys are gated on the right panel being focused *and* on the matching
section, so they do nothing while the menu has focus
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L340-L400)).

Mouse support is deliberately thinner than the keyboard model: a click selects
a menu section or a detail row, and the wheel moves the **focused** panel, not
the panel under the pointer. Mouse events are dispatched directly to the mouse
handler and therefore bypass the keyboard guards described below — a click on
a theme row selects that theme even while the help overlay is open
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L104-L111),
[`src/tui/mod.rs`](repo://src/tui/mod.rs#L448-L490)).

## Editing semantics

- **Segments.** `Space` toggles a segment's presence in `config.segments`,
  which is also its render order. Reordering is explicit: `m` arms reorder
  mode for an enabled segment, `j`/`k` move it, and `m`/`Enter` commits; `Esc`
  commits with a confirmation banner. Pressing `m` on a disabled segment only
  warns — enable it first
  ([`src/tui/mod.rs`](repo://src/tui/mod.rs#L240-L273),
  [`src/tui/mod.rs`](repo://src/tui/mod.rs#L365-L381)).
- **Theme and style.** These sections are *move-is-select*: moving with
  `j`/`k` or the arrow keys applies the highlighted name immediately (`g`/`G`
  move the cursor without selecting)
  ([`src/tui/app.rs`](repo://src/tui/app.rs#L269-L284)), so the preview updates
  as you browse and `s` persists the current choice.
- **Thresholds.** Moving `warn` or `crit` first normalises both values into
  their valid relation — `crit` in `2..=99`, `warn` in `1..crit-1` — before the
  step is applied; `weekly_show_at` is clamped to `1..=99` and `bar_width` to
  `2..=20` after the step. A value loaded from a hand-edited TOML is therefore
  repaired by the first nudge of its own field — or of either member of the
  `warn`/`crit` pair — not by nudging an unrelated field
  ([`src/tui/app.rs`](repo://src/tui/app.rs#L217-L244)).

## Guarded states

Reset and quit are two-press actions because both can discard work
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L159-L243)). `r` arms reset, then
confirms with `r` (reset), `s` (cancel the reset and save), or `q`/`Esc` (cancel
the reset and continue into the normal quit path, which may itself ask again
for a dirty config). Both prompts treat the same set as navigation and leave
the prompt armed: `j`/`k`, `h`/`l` (with `←`/`→`), `H`/`L`, `↑`/`↓`, `1`–`4`,
`Tab` and `Shift-Tab`. Any key not handled above (for example `g`/`G`, other
digits, or a letter) cancels the prompt silently. `q` or `Esc` on a dirty config asks for `s` (save, then quit
**only if the save succeeded**) or `q`/`Esc` (quit and discard).

The help overlay is keyboard-modal: it swallows every key except `?`, `q` and
`Esc` ([`src/tui/mod.rs`](repo://src/tui/mod.rs#L122-L166)). It is not
mouse-modal, as noted above. Reset and save remain fully available behind the
guards — the guards decide *when* a mutation may happen, not *whether*.

## Saving

`s` writes pretty TOML through `Config::save`
([`src/tui/app.rs`](repo://src/tui/app.rs#L163-L188)): the target is followed
through up to 40 symlinks and published atomically, and a successful save
resets the dirty snapshot and reports `saved to <path>`. A file created by the
save gets mode `0o600` (subject to the process umask); an **existing** file
keeps its permissions, because the atomic writer reuses the destination's mode
([`src/model/config.rs`](repo://src/model/config.rs#L204-L239),
[`src/render/float.rs`](repo://src/render/float.rs#L160-L196)).

A failed save keeps the edited state in memory and shows `save failed: …` in
the status line. Only when no path can be resolved at all does the status read
`no save path (set $HOME or --config)`
([`src/tui/app.rs`](repo://src/tui/app.rs#L163-L185)).

## Preview pipeline

The preview shares the rendering code but not the live environment. It calls
[`render_with`](repo://src/render/mod.rs#L68-L89) with the edited config, a
fixture sample, the fixed timestamp `FIXED_NOW`, the fixed home prefix
`PREVIEW_HOME` and a timezone offset of `0` (UTC), then converts the ANSI
string into ratatui `Text` via `ansi_to_tui::IntoText`
([`src/tui/preview.rs`](repo://src/tui/preview.rs#L19-L38)). The call runs in
non-live mode, so the preview writes no float readout, burn sample or
rate-limit state and starts no update check. Because the environment differs —
fixtures instead of live input, a frozen clock, UTC, `/home/me` — a clock or
path-dependent line can legitimately look different from the hook's output;
the shared part is the rendering logic itself — segment set, theme/style
resolution and composition — not the environment-dependent details.

The six samples are parsed once from committed fixtures — `typical`,
`over-limit 5h`, `no git`, `no effort`, `dev context`, `weekly window`
([`src/tui/sample.rs`](repo://src/tui/sample.rs#L9-L57)). The `UpdateNotice`
badge is fed from the cached release check (`render::cached_update`), so the
preview can show the same upgrade hint the live status line would.

## Failure surface at a glance

| Condition | Behaviour |
| --- | --- |
| Built without `tui` | `config` prints the feature message and exits `1` |
| Config file missing | Starts from `Config::default()` |
| Config file malformed | `ConfigError::Parse` before the terminal is entered; file untouched |
| No path resolvable at all | Save reports `no save path (set $HOME or --config)` |
| Path present but write fails | `save failed: …`; the edit buffer is kept |
| Terminal cannot enter raw mode / alternate screen | `TuiError::Terminal`; already-entered terminal state is restored on a best-effort basis (cleanup errors are ignored) |

## Verification and tests

The key dispatcher is tested as the real dispatch rather than through
rendering: `tests` in `src/tui/mod.rs` drive `handle_key` and assert on
`focused_panel`, `menu_cursor` and `detail_cursor`, covering panel switching,
digit section jumps, `j`/`k` movement, the key steps and the two-press guards
([`src/tui/mod.rs`](repo://src/tui/mod.rs#L499-L962)). Threshold clamping has
its own tests in `src/tui/app.rs`, including the mutual
`warn`/`crit` repair ([`src/tui/app.rs`](repo://src/tui/app.rs#L467-L480)).

## Related pages

- [CLI command surface](../operations/cli-and-config.md) — the `config` subcommand
  in the full command list and the override flags it shares with `render`.
- [Themes and styles](../concepts/themes-and-styles.md) — the palettes and
  styles the two selection sections offer.
- [Segment catalog and per-segment contracts](segments.md)
  — what each toggleable segment renders.
- [Render pipeline (hot path)](../architecture/render-pipeline.md) — the code
  the preview calls.
- [Model, config, and input parsing](../architecture/input-parsing.md) —
  `Config` fields, defaults and load/save semantics.
