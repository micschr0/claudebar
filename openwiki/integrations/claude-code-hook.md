---
type: integration-guide
title: Claude Code hook integration (statusLine)
description: How claudebar plugs into Claude Code as a statusLine hook — the settings.json wiring produced by setup, the stdin session-JSON contract with its forgiving Coerce parse, and the runtime constraints of the per-turn render hot path.
tags: [integration, claude-code, statusline, hook, stdin-json, hot-path]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-f2f421f1f8e75ffcc5953da6
    resource: repo://src/segment/clock.rs
  - id: openwiki-source-5bbd145b1c6fe30cc93223a1
    resource: repo://src/segment/limit_sync.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-551bfbd71774ea4fd0b8f063
    resource: repo://src/setup.rs
  - id: openwiki-source-0ecba5538b5fd9860f10332f
    resource: repo://src/update.rs
  - id: openwiki-source-794a8a61d981f5bedfb57b2d
    resource: repo://tests/cli_main_dispatch.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Claude Code hook integration (statusLine)

claudebar integrates with Claude Code as a **status line hook**: Claude Code
invokes the command stored in its settings' `statusLine` key once per turn
(and on session events), pipes a JSON description of the session to that
command's stdin, and displays the command's stdout as the status line. claudebar
is that command. The whole integration has two halves:

- **Wiring** (`claudebar setup`) — patch `~/.claude/settings.json` so the
  `statusLine` key points at `claudebar render`.
- **The hook hot path** (`claudebar render`) — read the session JSON from
  stdin, parse it forgivingly, and write one ANSI status line to stdout.

Because Claude Code fires the hook for every turn, the render path is a hot
path with hard constraints: it must never block on the network, must render a
line even for malformed input, and all of its side effects are best-effort and
must never break rendering. See
[render pipeline](../architecture/render-pipeline.md) for the composition
internals and [setup statusline](../workflows/setup-statusline.md) for the
operator-focused workflow.

## What Claude Code does

Claude Code's `settings.json` accepts a `statusLine` key. claudebar uses the
**command form**:

```json
{
  "statusLine": {
    "type": "command",
    "command": "claudebar render"
  }
}
```

When the hook fires, Claude Code runs `claudebar render` with the session
state as JSON on stdin and captures stdout (with a trailing newline) as the
line to display. Claude Code decides when the hook fires; claudebar makes no
assumption about the frequency beyond the ones baked into its side-effect
rate-limiting (see [the hot-path runtime contract](#hot-path-runtime-contract)).

## Wiring: `claudebar setup`

`claudebar setup` wires the hook into Claude Code's settings file. It resolves
the settings path as `$SETTINGS` (non-empty wins), else
`$HOME/.claude/settings.json`, and fails when neither is resolvable
([`src/setup.rs`](repo://src/setup.rs#L118-L126)). The command value it writes
is a fixed constant, `claudebar render` (`STATUSLINE_COMMAND`), never built by
formatting external input; a custom `--binary-path` produces
`'<path>' render` with the path single-quoted and embedded single quotes
escaped ([`src/setup.rs`](repo://src/setup.rs#L21), [`src/setup.rs`](repo://src/setup.rs#L130-L139)).

The write is guarded by a three-way classification of the current value
([`src/setup.rs`](repo://src/setup.rs#L158-L167)):

- `AlreadyConfigured` — `statusLine` already equals the desired value; no-op.
- `Conflict` — `statusLine` is set to something different and `--force` was
  not given; setup refuses to overwrite and points at `--force`.
- `WillSet` — key absent, or present-but-different with `--force`.

Setup intentionally does **not** follow the render path's infallible-parse
philosophy: `settings.json` is a foreign, user-owned file, so invalid JSON or a
non-object root surfaces as a typed `SetupError` instead of degrading
([`src/setup.rs`](repo://src/setup.rs#L1-L10)). Before writing it captures a
`SettingsSnapshot` — destination path, original bytes, and file identity (dev,
inode, ctime, nlink) — writes a `settings.json.bak-{now}` backup, and refuses
to write when the file changed since the snapshot, has hard links, or cannot
be replaced atomically ([`src/setup.rs`](repo://src/setup.rs#L222-L240),
[`src/setup.rs`](repo://src/setup.rs#L295-L379)). Every other key in the
settings file is left untouched ([`src/setup.rs`](repo://src/setup.rs#L178-L184)).

Before committing, setup prints the `statusLine` diff plus a preview rendered
from a built-in fixture with the user's real config, so wiring can be verified
without restarting Claude Code ([`src/main.rs`](repo://src/main.rs#L354-L364)).
After a successful write it prints `Restart Claude Code — claudebar appears on
the next turn.` — Claude Code reads `statusLine` when a session starts.

`run_setup` runs the whole flow in `src/main.rs`: resolve path, snapshot,
parse, classify, back up, apply, save ([`src/main.rs`](repo://src/main.rs#L221-L352)).
`claudebar doctor` cross-checks the wiring by loading the settings and checking
that the `statusLine` command contains `claudebar`
([`src/main.rs`](repo://src/main.rs#L524-L537)).

## The hook contract: stdin → one line

`claudebar render` (also the default command when no subcommand is given
([`src/main.rs`](repo://src/main.rs#L20))) is the hook executable:

1. Read **all** of stdin into a string (`read_to_string`).
2. `InputData::parse(&buf)` — parse the session JSON.
3. `resolve_config(cli)` — load `config.toml` (or defaults) and apply
   `--theme` / `--style` / `--segments` overrides.
4. Compute `now` from the system clock.
5. `println!("{}", render_line(&input, &cfg, now))`.

A TTY stdin is tolerated (a hint goes to stderr), and the process always exits
`0`; there is no failure mode in which the hook prints nothing
([`src/main.rs`](repo://src/main.rs#L95-L111)).

### The stdin JSON shape

The input models the fields Claude Code's hook JSON provides
([`src/model/input.rs`](repo://src/model/input.rs#L25-L47)). Every field is
optional and independently absent:

| Top-level key | Shape | Purpose |
|---|---|---|
| `cwd` | string | Working directory; gates the git segment and path abbreviation |
| `context_window` | object | `total_input_tokens`, `total_output_tokens` (u64), `used_percentage` (f64, **can exceed 100**) |
| `rate_limits` | object | `five_hour` / `seven_day` windows, each `{ used_percentage, resets_at }` (resets_at is Unix epoch seconds) |
| `model` | object | `display_name` |
| `effort` | object | `level` (`low\|medium\|high\|xhigh\|max`); absent for models without an effort parameter |
| `pr` | object | `number` (u64), `review_state` (`approved\|changes_requested\|commented\|pending`) |
| `worktree` / `workspace` | object | `worktree.name`, with `workspace.git_worktree` as fallback |
| `agent` | object | `name` of the active sub-agent, if any |
| `cost` | object | `total_cost_usd` (f64), `total_lines_added`, `total_lines_removed`, `total_duration_ms` |
| `output_style` | object | `name` |

See `fixtures/typical.json` for the canonical sample
([`fixtures/typical.json`](repo://fixtures/typical.json#L1-L13)).

### Forgiving parse: `Coerce`

The render path is display-only best effort, so parsing is **infallible**:
`InputData::parse` falls back to `InputData::default()` on any failure — even
invalid JSON — so the hook always renders a (possibly empty) line
([`src/model/input.rs`](repo://src/model/input.rs#L215-L219)).

Every numeric field is wrapped in `Coerce<T>`, a forgiving deserializer that
mirrors jq's `tonumber? // <default>`: it accepts a number, a numeric string,
or null, and turns any other shape (bool, array, object, unparseable string)
into `None` for *that one field* while the rest of the object keeps parsing
([`src/model/input.rs`](repo://src/model/input.rs#L237-L245),
[`src/model/input.rs`](repo://src/model/input.rs#L341-L347)). Conversion goes
through `FromJsonNumber` implementations for `u64`, `i64`, and `f64` with
deliberate range checks: an f64 that rounds to exactly `2^64` (or `2^63` for
`i64`) is rejected before the cast, so a huge float can never silently wrap
([`src/model/input.rs`](repo://src/model/input.rs#L270-L339)).

There is one deliberate asymmetry: a malformed *token* (`1e400`, a JSON syntax
error) is still a hard serde error that aborts the whole object parse and falls
back to default input — only well-formed-but-wrong-typed values degrade
per-field ([`src/model/input.rs`](repo://src/model/input.rs#L353-L362)).
Optional strings and blocks use the same philosophy at their own granularity:
`optional_string` accepts only strings, and `optional_block` treats any
non-object as absent ([`src/model/input.rs`](repo://src/model/input.rs#L148-L212)).

The test `malformed_optional_hook_data_does_not_discard_valid_fields` pins the
per-field degradation contract directly against hook-shaped JSON
([`src/model/input.rs`](repo://src/model/input.rs#L384-L414)), and a generated
coercion corpus pins `Coerce`'s behavior at the trust boundary
([`src/model/input.rs`](repo://src/model/input.rs#L544-L610)).

```mermaid
sequenceDiagram
    participant CC as Claude Code (statusLine hook)
    participant Bin as claudebar render (main.rs)
    participant Parse as InputData::parse
    participant Cfg as resolve_config
    participant Line as render_line
    participant Seg as segments
    participant Side as side effects

    CC->>Bin: session JSON on stdin, per turn
    Bin->>Parse: InputData::parse(buf) — infallible, Coerce per field
    Bin->>Cfg: resolve_config(cli) — config.toml or defaults
    Bin->>Line: render_line(input, cfg, now)
    Line->>Side: read update cache, refresh_in_background (detached)
    Line->>Seg: RenderCtx → SegmentWriter, one segment at a time
    Seg-->>Line: ANSI status line
    Line->>Side: emit_float (best-effort) when thresholds.float
    Line-->>Bin: line
    Bin-->>CC: println! => one line + newline on stdout
```

## The float readout seam

Besides stdout, a live render may write an **ANSI-free, icon-free plain-text
status line** to a file — the seam for piping the status into tmux, a
terminal status bar, or a menu-bar app. When `thresholds.float` is enabled,
`emit_float` renders the segments named in `float_segments` with the ASCII
style, strips ANSI color, joins them with `float_sep`, and atomically replaces
the float file ([`src/render/float.rs`](repo://src/render/float.rs#L31-L47)).
The default path is `~/.claude/claudebar-float.txt` (leading `~` expands via
`$HOME`; an unresolvable `~` skips the write)
([`src/model/config.rs`](repo://src/model/config.rs#L138),
[`src/render/float.rs`](repo://src/render/float.rs#L129-L142)). It reuses the
exact same `Segment` implementations as the colored path — no second code path
— and is best-effort: any I/O error is silently swallowed
([`src/render/float.rs`](repo://src/render/float.rs#L1-L18)). See
[float readout](float-readout.md) for the full contract.

## Hot-path runtime contract

Claude Code invokes the hook every turn, so the render path obeys hard
constraints:

- **No network on the hook path.** The render hot path never touches the
  network. Update checking is an explicit, separate `claudebar update`
  command; on live renders the update machinery only reads the local cache and
  may spawn a **detached** background `claudebar update --check` (once per 24 h
  when one is due), which the hook never waits on and whose output it never
  sees ([`src/update.rs`](repo://src/update.rs#L1-L8),
  [`src/render/mod.rs`](repo://src/render/mod.rs#L32-L47),
  [`src/update.rs`](repo://src/update.rs#L374-L404)). The badge shown by the
  `update-notice` segment comes solely from that cache
  ([`src/update.rs`](repo://src/update.rs#L331-L346)).
- **Deterministic via injection.** `now` (epoch seconds), `$HOME`, and the
  local timezone offset are computed once in `render_configured` and injected
  through `RenderCtx`; segments never read the ambient clock or environment.
  Timezone detection is cached per process, and segments only use the injected
  values ([`src/segment/mod.rs`](repo://src/segment/mod.rs#L20-L47),
  [`src/segment/clock.rs`](repo://src/segment/clock.rs#L99-L110)). This keeps a
  live render and the TUI preview byte-identical on the same input.
- **Side effects are best-effort and must never break rendering.** Every
  live-only side effect — burn sampling, cross-session rate-limit sync, the
  float write, the update-cache read/refresh — swallows its own failures:
  - Burn sampling appends `(now, pct, resets_at)` to the TSV cache only on a
    live render and only for plausible resets; all I/O errors are dropped
    ([`src/segment/burn.rs`](repo://src/segment/burn.rs#L48-L70),
    [`src/segment/burn.rs`](repo://src/segment/burn.rs#L312-L341)).
  - Rate-limit sync records this session's snapshots and prefers the shared
    cross-session high-water mark, but only when `limit_sync` is enabled and
    only on live renders; reads and writes reject implausibly-far-future
    resets and swallow filesystem errors — a render that cannot write simply
    does not contribute to the store
    ([`src/segment/rate_limits.rs`](repo://src/segment/rate_limits.rs#L107-L156),
    [`src/segment/limit_sync.rs`](repo://src/segment/limit_sync.rs#L119-L134),
    [`src/segment/limit_sync.rs`](repo://src/segment/limit_sync.rs#L1-L24)).
  - The float write is a silent no-op on any failure ([`src/render/float.rs`](repo://src/render/float.rs#L41-L47)).
- **Rendering always succeeds.** Infallible input parsing plus best-effort side
  effects mean `render` exits `0` with a line even for garbage or empty stdin —
  pinned by the CLI-contract tests
  ([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L48-L100))
  and by the empty-input segment sweep in
  [`src/segment/mod.rs`](repo://src/segment/mod.rs#L75-L103).

## Invariants worth preserving

- `STATUSLINE_COMMAND` is a fixed constant; the `statusLine` command field is
  never derived from user config text ([`src/setup.rs`](repo://src/setup.rs#L21)).
- Setup writes atomically, backs up first, refuses to break hard links, and
  revalidates the file before commit ([`src/setup.rs`](repo://src/setup.rs#L295-L379)).
- `InputData` stays all-optional: absent or wrong-typed hook fields degrade
  per-field, and the whole parse can never fail ([`src/model/input.rs`](repo://src/model/input.rs#L215-L219)).
- The float readout reuses the same `Segment` implementations and the same
  atomic writer as every other owned file
  ([`src/render/float.rs`](repo://src/render/float.rs#L146-L200)),
  so a change to a segment's text is reflected everywhere at once.
