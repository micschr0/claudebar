---
type: workflow-guide
title: Setup — wiring statusLine into Claude Code
description: How claudebar setup patches the statusLine key of Claude Code's user-owned settings.json — SettingsSnapshot read/parse, the three-way classify, the typed SetupError stance, atomic save with symlink/hard-link guards, owner-only backups with ACL stripping, and the confirmation/preview flow in main.rs.
tags: [setup, claude-code, settings.json, statusline, atomic-write, backup, permissions, errors]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-551bfbd71774ea4fd0b8f063
    resource: repo://src/setup.rs
  - id: openwiki-source-d94723171b99b230e8690c7c
    resource: repo://src/setup/permissions.rs
  - id: openwiki-source-e6078ff042c5d55219bff634
    resource: repo://tests/cli_config_commands.rs
  - id: openwiki-source-794a8a61d981f5bedfb57b2d
    resource: repo://tests/cli_main_dispatch.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Setup: wiring statusLine into Claude Code

`claudebar setup` makes Claude Code display the bar: it patches the
`statusLine` key of Claude Code's `settings.json` so the hook command is
`claudebar render`. That file is **foreign and user-owned** — not claudebar's
own TOML — which drives every design decision in this workflow. Anything that
touches the file must be conservative: refuse to guess, refuse to clobber,
back up before writing, and preserve everything except the one key being
changed.

This page is the operator- and maintainer-facing flow. The hook contract
itself (what Claude Code sends on stdin, what `render` must do with it) lives
on [Claude Code hook integration](../integrations/claude-code-hook.md); the
CLI flags and exit codes are summarized on
[CLI command surface](./cli-command-surface.md).

## The design stance: surface, never degrade

`src/setup.rs` explicitly does **not** follow the render path's *infallible
parse* philosophy: `InputData` and claudebar's own `Config` degrade gracefully
so a turn always renders, but malformed `settings.json` here must surface as a
typed [`SetupError`](repo://src/setup.rs#L87-L102) — `Io`, `Parse`, or
`Changed` — never silently fall back to a default ([`src/setup.rs`](repo://src/setup.rs#L1-L10)).
The render path can afford to be forgiving because it is a display-only best
effort; setup mutates a foreign file and must never write over a user's
settings on a guess. The contrast with `Config`/`InputData` is intentional and
documented on [Model, config, and input parsing](../architecture/model-and-config.md).

## The target: path and desired value

The settings path is resolved by `default_settings_path`: a **non-empty**
`$SETTINGS` environment variable wins, else `$HOME/.claude/settings.json`,
and `None` when neither is resolvable ([`src/setup.rs`](repo://src/setup.rs#L118-L126)).
The CLI lets `--settings-path` override all of that and fails with guidance
when nothing resolves ([`src/main.rs`](repo://src/main.rs#L228-L236)):

```rust
let path = match settings_path.or_else(claudebar::setup::default_settings_path) {
    Some(p) => p,
    None => { eprintln!("claudebar: no settings path found — set $HOME, $SETTINGS, or use --settings-path."); return ExitCode::FAILURE; }
};
```

The value written into the `statusLine` key is built by
`desired_status_line` ([`src/setup.rs`](repo://src/setup.rs#L130-L139)):

```json
{
  "type": "command",
  "command": "claudebar render"
}
```

The default `command` is the fixed constant `STATUSLINE_COMMAND` —
"claudebar render" ([`src/setup.rs`](repo://src/setup.rs#L21)) — never built
by formatting external input into the JSON. A custom `--binary-path` produces
`'<path>' render`: the path is single-quoted for the shell and embedded single
quotes are escaped as `'\''`, so spaces and shell metacharacters in the path
are data, not injection ([`src/setup.rs`](repo://src/setup.rs#L130-L139);
execution of such a path is pinned by integration tests, see below).

## End-to-end flow

```mermaid
flowchart TD
    Start["run_setup in src/main.rs"]
    Resolve["Resolve path: --settings-path, else $SETTINGS, else $HOME/.claude/settings.json"]
    Snap["SettingsSnapshot::read: resolve symlink chain, capture bytes plus file identity"]
    Parse["snapshot.parse: missing file = empty object; invalid JSON or non-object root = Parse error"]
    ParseErr["Back up the malformed file, print not valid JSON, exit 1"]
    Desired["desired_status_line: fixed claudebar render or single-quoted --binary-path"]
    Classify{"classify: compare statusLine to desired"}
    AC["AlreadyConfigured: nothing to do, exit 0"]
    Conflict["Conflict: print diff, point at --force, exit 1"]
    WS["WillSet: print diff"]
    Print{"--print?"}
    PrintExit["exit 0, nothing written"]
    Prompt{"--yes, or a TTY confirms y/N?"}
    Refuse["Refuse: pass --yes, exit 1"]
    Backup["snapshot.backup: owner-only .bak-now"]
    Apply["apply: set the statusLine key only"]
    Save["snapshot.save: revalidate, stage, atomic rename"]
    Preview["Success: print rendered preview plus restart reminder, exit 0"]

    Start --> Resolve --> Snap --> Parse
    Parse -->|Err Parse| ParseErr
    Parse -->|Ok| Desired --> Classify
    Classify -->|equal| AC
    Classify -->|different, no force| Conflict
    Classify -->|absent or force| WS --> Print
    Print -->|yes| PrintExit
    Print -->|no| Prompt
    Prompt -->|no| Refuse
    Prompt -->|yes| Backup --> Apply --> Save --> Preview
```

Caption: `claudebar setup`'s decision flow — every write path goes through
snapshot, backup, and a revalidated atomic save.

`run_setup` in `src/main.rs` orchestrates the whole flow
([`src/main.rs`](repo://src/main.rs#L221-L352)):

1. Resolve the settings path (above).
2. `SettingsSnapshot::read` — capture the destination, the original bytes,
   and the file identity.
3. `snapshot.parse()` — invalid JSON or a non-object root is a **hard** error:
   setup backs the malformed file up (in the non-`--print` case), reports
   "not valid JSON", and exits `1`; the malformed bytes are preserved, never
   overwritten ([`src/main.rs`](repo://src/main.rs#L248-L267)).
4. `desired_status_line(binary_path)` then `classify` against the current
   value.
5. `WillSet` prints the `statusLine:` diff (old line / new line,
   `(none)` if the key was absent — [`src/main.rs`](repo://src/main.rs#L210-L218));
   `--print` returns without touching anything.
6. Confirmation: `--yes` skips the prompt; otherwise a TTY prompts
   `Apply this change? [y/N]`, and a non-interactive session without `--yes`
   refuses ([`src/main.rs`](repo://src/main.rs#L300-L322)).
7. `snapshot.backup(now)` writes a `settings.json.bak-{now}` backup, then
   `apply` and `snapshot.save`.
8. On success: "statusLine configured", a **preview** rendered from a built-in
   fixture through the user's real resolved config, and "Restart Claude Code —
   claudebar appears on the next turn."

The `--print` branch (`setup --print` prints the diff and exits `0` without
writing) is side-effect-free across the whole file set — settings, config,
float file, caches — a property pinned by integration tests
([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L815-L857)).

## Read and parse: `SettingsSnapshot`

`SettingsSnapshot` is the exact read committed to later (`src/setup.rs`). Its
`read` (L240) resolves where the settings *actually* live and captures what
the write will need:

- **Destination resolution** — `settings_destination` canonicalizes through
  existing directories but keeps a missing final target; follows symlink
  chains (up to 40 links) and rejects cycles without replacing any link; a
  destination that is a directory or ends in `/` or `/.` is rejected as
  "not a regular file" ([`src/setup.rs`](repo://src/setup.rs#L388-L421)).
- **Identity capture** — for an existing regular file it opens it and records
  `File`, `Metadata` (device, inode, ctime, nlink), and the raw bytes; a
  missing destination records `None` ([`src/setup.rs`](repo://src/setup.rs#L240-L272)).

`parse` maps those bytes into the working `serde_json::Value`: a missing file
yields an empty JSON object (the only permissive case — there is nothing to
merge into yet), while invalid UTF-8 or JSON, or a root that is not an object,
is `SetupError::Parse` ([`src/setup.rs`](repo://src/setup.rs#L274-L294)). The
module doc's `#[must_use = "parse errors must be surfaced, not silently
discarded"]` makes ignoring the result a compile-time error.

## Classification and apply: exactly one key

`classify(settings, desired, force)` is a pure three-way comparison of the
current `statusLine` value against the desired one
([`src/setup.rs`](repo://src/setup.rs#L104-L116), [`src/setup.rs`](repo://src/setup.rs#L158-L167)):

| Current `statusLine` | `force` | Outcome |
|---|---|---|
| absent | either | `WillSet { previous: None }` |
| equals desired | either | `AlreadyConfigured` |
| differs | `--force` | `WillSet { previous: Some(existing) }` |
| differs | not passed | `Conflict { existing }` |

`AlreadyConfigured` is a no-op exit `0` (and, in non-`--print` runs, still
shows the preview); `Conflict` prints the diff and exits `1` pointing at
`--force`, leaving the file untouched; `WillSet` proceeds as described above
([`src/main.rs`](repo://src/main.rs#L277-L298)).

`apply(settings, desired)` then mutates the parsed object in place, inserting
only the `statusLine` key — every other key passes through unchanged. It
panics if the value is not an object, which callers cannot trigger because the
value always comes from `load_settings`'s object-checked parse
([`src/setup.rs`](repo://src/setup.rs#L178-L184)).
`apply_preserves_unrelated_keys` pins that contract
([`src/setup.rs`](repo://src/setup.rs#L726-L733)).

## Commit: staged write with revalidation

`SettingsSnapshot::save` replaces the destination **atomically** and only
while the confirmed snapshot still matches ([`src/setup.rs`](repo://src/setup.rs#L323-L355)):

1. `check_current()` — re-read the destination and compare device, inode,
   ctime, nlink, and the raw bytes with the snapshot. Any difference (an edit,
   even a formatting-only one; a removal; a symlink retarget) is
   `SetupError::Changed` ([`src/setup.rs`](repo://src/setup.rs#L358-L376)).
2. If the destination exists and has **hard links** (`nlink > 1`), refuse:
   renaming over it would break the aliases ([`src/setup.rs`](repo://src/setup.rs#L333-L338)).
3. For an existing destination, open it write-only first: renaming in a
   writable directory must not bypass the file's own write permissions.
4. Serialize pretty JSON plus a trailing newline, and write to a staged temp
   file (`.<marker>claudebar-setup-<pid>-<seq>.tmp` in the same directory,
   created with `create_new` and mode `0o600`; the marker flips from `-` to
   `_` when the destination's own name starts with `.-`, so a destination can
   never collide with its own staging name, even on case-insensitive
   filesystems — [`src/setup.rs`](repo://src/setup.rs#L432-L462)).
5. Revalidate once more (`check_current` again), then publish: `rename` over
   an existing destination, or — when the file did not exist before —
   `hard_link` the staged file into place (a concurrent creator makes the link
   fail with `AlreadyExists`, reported as `Changed`; plain rename cannot
   compare-and-swap against an uncooperative writer, so the final link is the
   atomic commit). A failed save clears the staged path and a `Drop` impl
   removes any leftover temp file ([`src/setup.rs`](repo://src/setup.rs#L482-L487)).

The staged file is populated in the destination's directory so the rename is
same-filesystem; before writing, `fs::create_dir_all(parent)` ensures the
settings directory exists (e.g. a dangling symlink pointing into a
not-yet-created directory — a case integration-tested with
`setup_creates_missing_symlink_target`).

The write path is exercised under an imposed `ulimit -f 1` file-size limit
(the `setup_short_write_preserves_settings_and_backup` test): a forced
short-write commit must leave the settings content, the owner-only backup, and
the original mode byte-for-byte intact, exiting `1` — failure never corrupts
the destination ([`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L39-L91)).

## Backups and permissions

`backup_path` appends `.bak-{now}` to the settings file name — pure, so it is
unit-testable with a fixed timestamp ([`src/setup.rs`](repo://src/setup.rs#L188-L194)).
`SettingsSnapshot::backup` revalidates the snapshot, then stages the confirmed
bytes and publishes the backup via `hard_link`, so an existing backup file or
symlink at the exact `.bak-{now}` name is **never overwritten** — the suffix
`-1`, `-2`, … is appended until the link succeeds
([`src/setup.rs`](repo://src/setup.rs#L295-L321)). Backing up is also what
happens to a *malformed* file before setup bails, so the user's data is
preserved even in the error path ([`src/main.rs`](repo://src/main.rs#L248-L258)).

Backups are private by construction (`src/setup/permissions.rs`):

- **Linux**: the backup staging file is created with mode `0o600` (POSIX
  applies it as the ACL mask at creation), then `restrict_backup` removes any
  `system.posix_acl_access` extended attribute via `fremovexattr` (ENODATA /
  unsupported are accepted) so directory-default ACLs cannot grant access,
  and verifies the final mode is exactly `0o600`
  ([`src/setup/permissions.rs`](repo://src/setup/permissions.rs#L8-L20)).
- **macOS**: the backup is created with `openx_np` plus a `filesec` that sets
  mode `0o600` and a `no_inherit` ACL atomically at creation — before any
  other process can open the file — and `check_backup_acl` verifies the result
  has no ACL entries ([`src/setup/permissions.rs`](repo://src/setup/permissions.rs#L90-L166)).
- **Other platforms**: creating a private backup is an explicit
  `Unsupported` error rather than a silently world-readable file
  ([`src/setup/permissions.rs`](repo://src/setup/permissions.rs#L210-L216)).

The **settings replacement itself** must preserve what the user's file
already has: the staged file copies the original's uid/gid (via `fchown` when
they differ), its POSIX ACL (Linux `fgetxattr`/`fsetxattr`) or macOS ACL, and
its mode — a failure to reproduce the mode aborts the save, and the final
mode is compared against the original ([`src/setup/permissions.rs`](repo://src/setup/permissions.rs#L22-L31),
[`src/setup.rs`](repo://src/setup.rs#L464-L478)). A *new* settings file is
created with mode `0o600` — a fresh `settings.json` is private from birth, and
the umask is irrelevant because the staging file is created with an explicit
mode ([`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L215-L241)).

The Linux ACL behaviors are pinned by tests that attach a POSIX ACL to the
target plus a default ACL to its directory and assert the backup gets *no*
ACL while the rewritten settings keeps the original one, and the macOS side by
a test that grants `everyone allow read` ACLs and asserts the backup carries
no entries ([`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L294-L356),
[`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L360-L428),
[`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L433-L509)).

## Failure surface at a glance

| Situation | Result | Preserved |
|---|---|---|
| File missing | treated as empty object; write creates it mode `0600` | — |
| Invalid JSON / non-object root | `SetupError::Parse`, exit `1` | malformed bytes backed up first |
| Destination is a directory / `/.` | `SetupError::Io`, exit `1` | destination untouched |
| `statusLine` differs, no `--force` | `Conflict`, exit `1` | file untouched |
| Non-interactive without `--yes` | refusal, exit `1` | file untouched |
| File changed since snapshot (byte or inode level) | `SetupError::Changed` | nothing written; error re-runs setup |
| Destination has hard links | refused | aliases untouched |
| Symlink cycle / too many links | `SetupError::Io` | links untouched |
| Write fails mid-commit (e.g. size limit) | exit `1` | original bytes and backup intact |
| `--print` | diff only, exit `0` | nothing on disk touched, ever |

## Verification and tests

`run_setup` proves the wiring immediately: after a successful write it renders
a **preview** from the checked-in `fixtures/typical.json` via `render_sample`
through `resolve_config(cli)` — the user's real `config.toml` with
`--theme`/`--style`/`--segments` overrides — so the operator sees what Claude
Code will display without restarting it ([`src/main.rs`](repo://src/main.rs#L354-L363)).
The same sample path is used by `smoke`, and both commands are contractually
side-effect-free (they must not create config/cache/burn/limit files), pinned
in [`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L117-L157).

`claudebar doctor` cross-checks the wiring by loading the settings through the
same `setup` functions (`default_settings_path` + `load_settings`) and
reporting OK when the `statusLine` command contains `claudebar`; failing
checks never fail the command — doctor is informational and always exits `0`
([`src/main.rs`](repo://src/main.rs#L524-L538)).

The focused test matrix:

- **Unit tests in `src/setup.rs`** pin `classify`'s four branches
  ([`src/setup.rs`](repo://src/setup.rs#L509-L561)), parse errors for
  malformed JSON and non-object roots
  ([`src/setup.rs`](repo://src/setup.rs#L562-L585)), hard-link refusal with
  backup preservation ([`src/setup.rs`](repo://src/setup.rs#L605-L627)),
  symlink/perm preservation on save
  ([`src/setup.rs`](repo://src/setup.rs#L629-L641)), cycle and directory
  rejection ([`src/setup.rs`](repo://src/setup.rs#L677-L697),
  [`src/setup.rs`](repo://src/setup.rs#L701-L719)), apply leaving unrelated
  keys untouched ([`src/setup.rs`](repo://src/setup.rs#L777-L785)), snapshot
  change detection for edited/removed/recreated files
  ([`src/setup.rs`](repo://src/setup.rs#L827-L848)), and retargeted dangling
  symlinks ([`src/setup.rs`](repo://src/setup.rs#L850-L867)).
- **End-to-end dispatch tests** (`tests/cli_main_dispatch.rs`) assert the
  fresh-write, `--print` no-touch, conflict-refusal, `--force` overwrite,
  non-interactive `--yes` requirement, and malformed-JSON backup-and-bail
  behaviors through the real binary
  ([`tests/cli_main_dispatch.rs`](repo://tests/cli_main_dispatch.rs#L756-L1000)).
- **`tests/cli_config_commands.rs`** adds the size-limit short-write
  preservation, umask-respecting `0600` creation, staging-name collision,
  ACL preservation/restriction on Linux and macOS, quoted `--binary-path`
  execution (spaces, apostrophes, `$;` metacharacters), missing-symlink-target
  creation, and the `--print` read-only guarantee for malformed settings
  ([`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L93-L115),
  [`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L502-L522),
  [`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L524-L556),
  [`tests/cli_config_commands.rs`](repo://tests/cli_config_commands.rs#L633-L651)).

## Related pages

- [Claude Code hook integration](../integrations/claude-code-hook.md) — what the wiring produces and the hot-path contract it feeds.
- [CLI command surface](./cli-command-surface.md) — flags, exit codes, and per-command override reach for `setup`.
- [Model, config, and input parsing](../architecture/model-and-config.md) — the infallible-parse philosophy setup deliberately rejects.
- [XDG paths and on-disk state](../architecture/state-and-paths.md) — claudebar's own file locations vs Claude Code's `settings.json`.
