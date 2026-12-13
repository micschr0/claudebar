---
type: reference-guide
title: CLI command surface
description: The full clap command surface of the claudebar binary — render (default), config, init, list, sync, smoke, doctor, edit, update, completions, setup — how override flags resolve at the top level vs per subcommand, and the exit-code contract of every command.
tags: [cli, clap, commands, dispatch, exit-codes, overrides, claudebar]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:19:34.701Z
sources:
  - id: openwiki-source-c38906bbfa9e9c69417b11b5
    resource: repo://src/cli.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-344d0ae26e653accaaef1142
    resource: repo://src/tui/mod.rs
  - id: openwiki-source-0ecba5538b5fd9860f10332f
    resource: repo://src/update.rs
generated: { by: "opencode", at: "2026-12-13T18:19:34.701Z" }
---

# CLI command surface

The `claudebar` binary is a single clap-derive parser in `src/cli.rs` dispatched
from `main()` in `src/main.rs`. Every subcommand is a plain function that prints
to stdout/stderr and returns an `ExitCode`; there is no fancy plumbing between
parsing and execution. This page is the reference for what each command does,
how the shared render overrides resolve, and what exit codes scripts can rely
on.

## Command tree

```mermaid
flowchart TD
    Root["claudebar (clap Parser)"]
    Root --> Ov["flattened Overrides --config/--theme/--style/--segments"]
    Root --> Render["render (default when no subcommand)"]
    Root --> ConfigC["config (TUI)"]
    Root --> Init["init"]
    Root --> List["list"]
    Root --> Sync["sync"]
    Root --> Smoke["smoke"]
    Root --> DoctorC["doctor"]
    Root --> EditC["edit"]
    Root --> UpdateC["update"]
    Root --> Completions["completions"]
    Root --> SetupC["setup"]
    Render --> RV["Overrides flattened"]
    ConfigC --> CV["Overrides flattened"]
    Init --> IV["Overrides flattened + --force/--print"]
    List --> LV["--list-segments"]
    Sync --> SV["Overrides flattened"]
    DoctorC --> DV["Overrides flattened"]
    EditC --> EV["Overrides flattened"]
    SetupC --> SetupV["--settings-path/--print/--yes/--force/--binary-path + Overrides flattened"]
    UpdateC --> UV["--check/--channel — deliberately no render overrides"]
    Completions --> CompV["shell (clap_complete::Shell)"]
```

Caption: The full clap command tree — the `Overrides` struct is flattened into
the top level, `render`/`config`/`init`/`sync`/`doctor`/`edit`/`setup`, and
deliberately *not* into `update`, `list`, `smoke`, or `completions`.

`main()` defaults an absent subcommand to `Command::Render(Overrides::default())`
and dispatches each variant to a `run_*` function; every handler returns
`ExitCode::SUCCESS` (`0`) or `ExitCode::FAILURE` (`1`), and only `update`
ever returns `2` ([`src/main.rs`](repo://src/main.rs#L13-L48)).

## The `Overrides` struct and how it resolves

`Overrides` carries four render-path flags: `--config FILE`, `--theme NAME`,
`--style NAME`, and `--segments a,b,c` (comma-delimited kebab-case names)
([`src/cli.rs`](repo://src/cli.rs#L9-L33)). It is `#[command(flatten)]`ed into
the top-level `Cli` **and** into the render-capable subcommands, so
`claudebar --theme X` and `claudebar render --theme X` both work — but it is
deliberately not attached to `update`, which has no render overrides
([`src/cli.rs`](repo://src/cli.rs#L5-L7), [`src/cli.rs`](repo://src/cli.rs#L36-L47)).

`Cli::effective_overrides()` computes the winner from a top-level base and the
subcommand's flattened copy, **field by field**: the subcommand's value wins
only when it is `Some`. So `claudebar init --config FILE` wins over
`claudebar --config OTHER init`, but `claudebar --theme X init` (no subcommand
`--theme`) keeps the top-level theme. `list`, `smoke`, `completions`, and
`update` carry no overrides and leave the top-level value untouched
([`src/cli.rs`](repo://src/cli.rs#L49-L73)).

`resolve_config(cli)` consumes `effective_overrides()`: it picks the explicit
`--config` path or `Config::default_path()`, loads the TOML (or defaults), and
— the resolution all render-capable commands share — applies `--theme` /
`--style` / `--segments` on top. Unknown theme names fall back to
`tokyo-night`, unknown styles to `powerline`, and unknown segments are dropped;
each mismatch warns on stderr but never fails the run. A config file that
exists but cannot be parsed warns and falls back to defaults
([`src/main.rs`](repo://src/main.rs#L50-L92)). Full render-path detail lives on
the [render pipeline](../architecture/render-pipeline.md) page.

## TOML configuration

The default path is `$XDG_CONFIG_HOME/claudebar/config.toml` or
`$HOME/.config/claudebar/config.toml`. A missing file uses defaults. Top-level
keys are `theme` (`"tokyo-night"`), `style` (`"powerline"`), `segments` (ordered
kebab-case names) and `thresholds`. The default segments are `directory`,
`git`, `model`, `context`, `lines`, `rate-limits`, `cost`, and `duration`.
`update-notice` is automatic; old TOML entries are accepted for compatibility.

| Threshold key | Default | Meaning |
|---|---|---|
| `warn` / `crit` | `50` / `80` | Progress color thresholds |
| `weekly_show_at` | `75` | Minimum weekly percentage shown |
| `bar_width` | `6` | Progress bar width in cells |
| `cost_decimals` | `2` | USD decimal places, capped at four |
| `clock_mode` | `"auto"` | Auto, `12h`, `24h` or `off` |
| `burn_lookback` | `600` | 5-hour burn lookback in seconds |
| `float` | `false` | Emit a live plain-text readout |
| `float_segments` | `"model context cost"` | Space-separated float segments |
| `float_sep` | `"  ·  "` | Float segment separator |
| `float_file` | `"~/.claude/claudebar-float.txt"` | Float destination |
| `layout` | `"fixed"` | One line; `auto` enables wrapping |
| `max_lines` / `wrap_margin` | `3` / `4` | Auto-layout line count and right margin |
| `limit_sync` | `false` | Share live rate-limit snapshots |

Unknown keys, including the retired `name_max` and `model_show_effort`, are
ignored. A malformed file warns and falls back on the live render path;
`config` and `sync` report read errors, and `doctor` reports diagnostics.
`Config::save` stages pretty TOML and replaces the destination atomically,
following configuration symlinks and preserving the existing mode. New config
files default to private permissions. See [`src/model/config.rs`](repo://src/model/config.rs).

## Subcommand reference

### `render` (default) — read stdin, print one line

Reads all of stdin, parses it as session JSON with the **infallible**
`InputData::parse` (any failure yields `InputData::default()`, so a render
still happens), resolves config with overrides, computes `now`, and prints
`render_line(...)` to stdout. It exits `0` on empty or garbage input and writes
nothing to stderr on a clean pipe; a TTY stdin gets a benign "pipe session JSON
or press Ctrl+D" hint ([`src/main.rs`](repo://src/main.rs#L95-L110)).
Rendering with bad input always succeeds — this is the command Claude Code's
`statusLine` hook invokes.

### `config` — the TUI configurator

Launches the interactive ratatui TUI, which shares the exact segment
composition as the render path so the live preview cannot diverge from the
hook. Requires the `tui` cargo feature (on by default): without it, the command
prints `built without the `tui` feature — configurator unavailable.` and exits
`1`, pointing users at `init --print` instead
([`src/main.rs`](repo://src/main.rs#L111-L134)). It refuses malformed or
unreadable TOML and saves atomically.

### `init` — write or print the default config

Builds a default `Config`, **falling back to the `unicode` style when no Nerd
Font is detected** (shared with `edit` via `default_config_with_font_check`),
then either prints pretty TOML (`--print`, exit `0`) or writes the file. In
write mode an existing file is a failure unless `--force` is passed; a missing
`$HOME`/`--config` path is a failure. A no-Nerd-Font detection additionally
prints an install hint on success ([`src/main.rs`](repo://src/main.rs#L136-L205)).

Exit contract: `0` on success (print or write), `1` when the file already
exists without `--force`, when no path can be resolved, or on any
serialization/write error.

### `list` — built-in themes, styles, or segments

Without flags prints `Themes:` then `Styles:`, each name on a line, from
`themes::NAMES` / `styles::NAMES`. With `--list-segments` prints each
`SegmentKind` in canonical `ALL` order as kebab-case plus its human label,
marking the eight that are in the default layout with `[default]`. Always exits
`0` and produces no stderr ([`src/main.rs`](repo://src/main.rs#L365-L388)).

The flag is spelled `--list-segments` — not `--segments` — because clap's
debug assertions rejected two `--segments` long flags (the override one and the
old list one); that rename is documented in the dispatch test header
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L1-L14)).

### `sync` — add new segments to an existing config

Loads the config at the resolved path, finds every `SegmentKind::ALL` member
**absent** from the user's current `segments` list, and inserts each at its
canonical position relative to already-present neighbors, then saves. Runs on
the *configurable* segment list only — the automatic update notice is not a
configurable segment and is never added. A missing file or a missing path
resolution exits `1` with guidance to run `init`; a config that is already
complete prints "no segments added" and exits `0`
([`src/main.rs`](repo://src/main.rs#L390-L472)). Write failures preserve the
original file (atomic save) and exit `1`
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L300-L338)).

### `smoke` — render the built-in fixture

Renders `fixtures/typical.json` through `Config::default()` with the exact
sample render path — **no** burn recording, rate-limit sync, update check, or
float write — prints the line plus a pointer to `doctor`, and exits `0`
([`src/main.rs`](repo://src/main.rs#L474-L479)). Because it uses
`render_sample`, its output is contractually side-effect-free
([`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L117-L157)).

### `doctor` — environment diagnostics

Prints five `✓`/`✗` checks — binary in `PATH`, Nerd Font installed, `git` on
`PATH`, `config.toml` parses (using the effective `--config` override), and
`statusLine` configured in Claude Code's settings (true when the `statusLine`
`command` string contains `claudebar`) — then a pointer to `smoke`. It
**always exits `0`**: it is informational, a failing check is not a command
failure ([`src/main.rs`](repo://src/main.rs#L488-L543)).

### `edit` — open the config in `$EDITOR`

Resolves the config path (initializing a default config first if the file is
missing, with the same Nerd-Font fallback and hint as `init`). The editor is
`$EDITOR`, then `$VISUAL`, then `vi`. The editor string is executed through
`sh -c` with the config path passed as a **positional argument, not shell
text** — flags and quotes in `$EDITOR` work (`EDITOR='code --wait'`), while
shell metacharacters in the filename cannot inject commands. Exit `0` when the
editor exits successfully, `1` on a non-zero editor exit, a launch failure, or
a missing path ([`src/main.rs`](repo://src/main.rs#L547-L603)); the shell
safety and exit propagation are pinned by tests
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L458-L554)).

### `update` — manual release check

A manual, offline-friendly version check against the GitHub releases API via
`curl`; the render hot path never touches the network (a detached background
process runs `update --check` at most once a day). Compares the installed
`CARGO_PKG_VERSION` against the newest release on the requested channel —
`stable` (default) or `beta` (`--channel beta`, opt-in prereleases). The cache
always records the newest *stable* version regardless of channel, and a failed
check stamps `checked_at` with no `latest` so an offline machine backs off for
a day instead of retrying every render ([`src/main.rs`](repo://src/main.rs#L615-L695)).

**Exit contract (documented in the module doc and post-verified):**
`0` up to date (or, with `--check`, the check succeeded), `1` the check failed
(e.g. no `curl`, offline, unparseable response, no stable release on the
stable channel), `2` an update is available — *unless* `--check` is passed,
which still prints the result but exits `0` so `set -e` shells and `&&`-chains
do not treat "update available" as an error ([`src/update.rs`](repo://src/update.rs#L1-L28),
[`src/main.rs`](repo://src/main.rs#L615-L626)). Beta-channel cache fallback
semantics are pinned by tests
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L626-L777)).

### `completions` — generate shell completions

Takes one `clap_complete::Shell` value (`bash`, `zsh`, `fish`, …), rebuilds
the clap command, and writes the completion script to stdout. Always exits
`0`, no stderr ([`src/main.rs`](repo://src/main.rs#L481-L486)). The bash output
starts with `_claudebar()` and is asserted byte-for-byte at the line level by
the dispatch tests ([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L370-L396)).

### `setup` — wire `statusLine` into Claude Code's settings.json

Patches the **foreign, user-owned** `settings.json` (default
`$SETTINGS`, else `~/.claude/settings.json`) so its `statusLine` runs
`claudebar render` — the fixed `STATUSLINE_COMMAND` constant, or a
single-quoted custom `--binary-path` (embedded single quotes escaped)
([`src/setup.rs`](repo://src/setup.rs#L118-L140)). Has its own flags —
`--settings-path`, `--print`, `--yes`/`-y`, `--force`, `--binary-path` — plus
the flattened render `Overrides` used only for the success preview.

Behavior is a three-outcome `classify` against the desired value: already
configured → nothing to do, exit `0`; a *different* existing value without
`--force` → `Conflict`, prints a `statusLine:` diff, exits `1`, leaves the file
untouched; absent or `--force`ed → `WillSet`, prints the diff, then either
`--print` (exit `0`, writes nothing), a confirmed `[y/N]` prompt on a TTY, or a
refusal in a non-interactive session without `--yes` (exit `1`)
([`src/setup.rs`](repo://src/setup.rs#L158-L172),
[`src/main.rs`](repo://src/main.rs#L221-L352)). Before any write it backs the
existing settings up to a `settings.json.bak-<now>` file readable/writable only
by the owner, and `apply` touches only the `statusLine` key. Malformed JSON is
a hard `SetupError::Parse` (surfaced, not degraded) and is backed up before
bailing; the snapshot must still match at commit time or setup refuses
(`SetupError::Changed`), guarding against concurrent edits. On a successful
write it prints a rendered preview and "Restart Claude Code — claudebar appears
on the next turn." See
[the setup/statusLine workflow](../integrations/claude-code-hook.md) for the full flow.

`setup --print` must be side-effect-free for the whole file set (settings,
config, float, caches) — pinned by tests
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L815-L857)).

## Exit codes at a glance

| Code | Meaning |
|---|---|
| `0` | Success for every command — including an up-to-date `update`, `update --check` on success, informational `doctor`/`list`/`smoke`/`completions`, and `setup --print` |
| `1` | Command failure: existing config without `--force` (`init`), editor failure (`edit`), missing path, parse/save errors, `setup` conflict or unconfirmed change, failed `update` check |
| `2` | `update` only — an update is available and `--check` was not passed |

## Override reach by command

| Command | `--config` | `--theme` | `--style` | `--segments` | Notes |
|---|---|---|---|---|---|
| top level / `render` | ✓ | ✓ | ✓ | ✓ | consumed via `effective_overrides` |
| `config` | ✓ | ✓ | ✓ | ✓ | only `--config` is used by the TUI |
| `init` | ✓ | ✓ | ✓ | ✓ | only `--config` affects the target path |
| `sync` | ✓ | ✓ | ✓ | ✓ | only `--config` is used |
| `doctor` | ✓ | ✓ | ✓ | ✓ | only `--config` affects the parse check |
| `edit` | ✓ | ✓ | ✓ | ✓ | only `--config` is used |
| `setup` | ✓ | ✓ | ✓ | ✓ | overrides feed the render preview |
| `update` | ✗ | ✗ | ✗ | ✗ | deliberate — no render overrides |
| `list` / `smoke` / `completions` | ✗ | ✗ | ✗ | ✗ | none carried |

`resolve_config` applies theme/style/segment overrides regardless of which
render-capable command invoked it; the other commands use only the `--config`
field (and `setup` re-renders the resolved config for its preview).
