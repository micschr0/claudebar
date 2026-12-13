---
type: architecture-doc
title: XDG paths and on-disk state
description: Where and how claudebar persists files — config.toml, the burn TSV cache, the rate-limit sync store, the float readout, and Claude Code's settings.json — plus the XDG resolution rules, atomic-write pattern, plausibility guards, and best-effort failure semantics.
tags: [persistence, xdg-paths, atomic-write, cache, state, config]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-451074c03cdeb781fd3dbe8e
    resource: repo://src/segment/burn.rs
  - id: openwiki-source-5bbd145b1c6fe30cc93223a1
    resource: repo://src/segment/limit_sync.rs
  - id: openwiki-source-551bfbd71774ea4fd0b8f063
    resource: repo://src/setup.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# XDG paths and on-disk state

claudebar keeps its persistent state in a small number of plain files spread
across the XDG config directory and the XDG cache directory. Path resolution is
centralised in `src/paths.rs` so that the config file, the burn-rate samples,
and the rate-limit sync store cannot drift apart. All writes use an
atomic-write helper (temp file + rename) so concurrent readers never observe a
torn line, and all cache I/O errors are swallowed: state persistence is
best-effort and must never break rendering.

## Path resolution

Both the config and cache directories follow the XDG base-directory spec:

- **Config:** `$XDG_CONFIG_HOME/claudebar`, else `$HOME/.config/claudebar`.
- **Cache:** `$XDG_CACHE_HOME/claudebar`, else `$HOME/.cache/claudebar`.

Resolution rules, all handled by the pure `resolve` function:

- An explicit, non-empty `$XDG_*_HOME` wins over the `$HOME` fallback.
- An **empty** `$XDG_*_HOME` counts as unset (a shell that exports
  `XDG_CACHE_HOME=` actually produces an empty value; honouring it literally
  would scatter state into `./claudebar`).
- Returns `None` when neither the override nor `$HOME` is set — callers then
  no-op rather than guess a location.
- Only the XDG override is emptiness-checked; an empty-but-set `$HOME` still
  yields a path (preserving pre-existing caller behaviour).

The environment read is split from the path arithmetic so the logic is
unit-testable without a process-wide `set_var` that would race other tests in
the binary.

```mermaid
flowchart TD
    cfg_res["paths::resolve(XDG_CONFIG_HOME / HOME)"]
    cache_res["paths::resolve(XDG_CACHE_HOME / HOME)"]
    cfg_dir["$XDG_CONFIG_HOME/claudebar  |  ~/.config/claudebar"]
    cache_dir["$XDG_CACHE_HOME/claudebar  |  ~/.cache/claudebar"]

    cfg_dir --> config_toml["config.toml"]
    cfg_dir --> fh_file["~/.claude/claudebar-float.txt<br/>(float readout)"]

    cache_dir --> burn_tsv["burn-5h.tsv  <br/>(~1500 rows)"]
    cache_dir --> limit_5h["limit-5h"]
    cache_dir --> limit_7d["limit-7d"]

    config_toml --> load_cfg["Config::load / save"]
    fh_file --> float["render/float::emit_float"]
    burn_tsv --> burn["segment/burn"]
    limit_5h --> sync["segment/limit_sync"]
    limit_7d --> sync
```

## Owned files

| File | Directory | Writer | Purpose |
|------|-----------|--------|---------|
| `config.toml` | config dir | `model/config` | User config: segments, theme, style, thresholds. |
| `burn-5h.tsv` | cache dir | `segment/burn` | Timestamped burn-rate samples, trimmed to ~1500 rows. |
| `limit-5h`, `limit-7d` | cache dir | `segment/limit_sync` | Cross-session high-water marks, one line each. |
| float readout | `~/.claude/claudebar-float.txt` by default | `render/float` | ANSI-free plain-text status line for piping to tmux/status bars. |

`~/.claude/settings.json` is **foreign** — it is Claude Code's own file, not
claudebar's, and is written only by the `setup` command (which wires the
`statusLine` key and backs up the file before change; `settings.json.bak-{now}`).

### config.toml

`Config::default_path()` joins `config_dir()` with `config.toml`. `Config::load`
treats a **missing** file as `Config::default()` (config-less operation is a
first-class state), but a present-yet-malformed file is a real error the caller
surfaces (`ConfigError::Parse` / `ConfigError::Io`). `save` follows up to 40
symlink hops on the final component and writes atomically, using mode `0600`
when it creates the file (subject to the umask) and preserving an existing
file's permissions.

### burn-5h.tsv

Each live render appends one sample `(now, pct, resets_at)`, tab-separated, to
the TSV cache and then trims the file to the last ~1500 rows. Reads filter to
the current five-hour window (`reset == resets_at`), ignore samples outside the
lookback, drop non-finite percentages and malformed rows, and exclude samples
from previous windows even when their timestamps fall inside the lookback.
`CLAUDEBAR_BURN_FILE` overrides the path (used for testing).

### limit-5h / limit-7d (rate-limit sync store)

One file per window (`$CLAUDEBAR_LIMIT_SYNC_DIR` override, else cache dir), each
a single line `<reset>\t<pct>`. Recording is read-modify-write and keeps the
higher `(reset, pct)`. Records only after a plausibility check and when the
stored mark does not already cover the snapshot (so idle sessions do not touch
the file every render). A newer reset supersedes a previous window's high-water
mark even when its percentage is lower, so a fresh window is never masked by
the last window's mark. See [segments-catalog](../concepts/segments-catalog.md).

### Float readout

The float readout renders the segments named in `thresholds.float_segments`
with the ASCII style, strips ANSI colour, joins the parts with the configured
separator, expands a leading `~` via `$HOME`, and writes the result atomically.
It is a side effect of the status render; any failure is silently ignored. See
[float-readout](../integrations/float-readout.md).

## Atomic-write pattern

User-facing files are replaced through `render/float::write_atomic` (the float
readout, the config, and Claude Code's `settings.json`):

- Known symlink destinations are **canonicalised** (following `create_new`-safe
  real paths) so a write through a symlink lands on the target, not beside it.
- The parent directory is created.
- A uniquely named temp file (`.{name}.{pid}.{counter}.tmp`) is created
  exclusively with `create_new`; on collision the counter increments, so
  concurrent writers staging in the same directory cannot clobber one another's
  temp files.
- Existing permissions are preserved (or a default mode applied on creation —
  `0666`, or `0600` for config and settings).
- Content is written, `sync_all`ed, and the temp file is **renamed** over the
  destination. A reader therefore sees either the old complete contents or the
  new complete contents — never a torn line.
- On failure the temp file is cleaned up.

## Plausibility guards

Both writes and reads reject implausibly-far-future resets, which represent
corrupt or sentinel snapshots rather than real state:

- **5-hour window:** reset at most **6 hours** ahead of `now` (5h + 1h margin).
- **7-day window:** reset at most **8 days** ahead of `now`.

The burn segment applies a 6-hour guard before sampling a 5-hour snapshot, and
`limit_sync` applies both guards on read and write. A poisoned value therefore
reads as "no mark" and is ignored rather than resurrecting a bogus percentage.
Similarly, the burn ETA engine treats an absurd (e.g. `i64::MIN`) reset as
"already past" — red with a zero ETA — instead of wrapping into a far-future,
safe-looking reset.

## Best-effort failure semantics

Every cache read and write swallows its I/O error:

- A burn sample that cannot be written simply does not contribute.
- A sync-store read that fails returns `None`; a write that fails leaves the
  file as-is.
- A float write failure never breaks the status line.

Only **present-but-malformed** user-facing config/settings files are surfaced as
errors; missing files are defaults. `limit_sync` also guards against a non-finite
or out-of-range `pct` before recording.

## Concurrency invariants

- **Readers never see a torn line** for files published by the atomic writer
  (float readout, config, `settings.json`); the stress test exercises eight
  threads contending for the same temp path and asserts every read lands on a
  complete record. The exception is the burn sample cache (a TSV under the
  cache directory): it is appended and, when it exceeds its row cap, rewritten
  in place, so a concurrent reader can observe it mid-trim.
- The sync store's read-modify-write record has a **benign lost-update race**:
  two sessions writing at the same instant can both read the old mark and let
  the lower write land last. This is accepted and self-correcting — the session
  holding the higher number re-records it on its next render, at most one
  status-line refresh away. The previous directory-based store avoided this via
  `mkdir` atomicity but at the cost of a listing, a lexical-sort encoding, and a
  GC sweep on every read.
- `record` skips writing when the stored mark already covers the snapshot, which
  keeps idle sessions from touching the file every render.

## Configuration and operations

- `$XDG_CONFIG_HOME`, `$XDG_CACHE_HOME` (empty counts as unset), `$HOME`.
- `CLAUDEBAR_BURN_FILE` — override the burn sample path (testing).
- `CLAUDEBAR_LIMIT_SYNC_DIR` — override the sync store directory (testing).
- `SETTINGS` — override `~/.claude/settings.json` for `setup`.
- The float file location is configurable via `thresholds.float_file` (default
  `~/.claude/claudebar-float.txt`); `~` expands to `$HOME`.

See [model-and-config](../architecture/model-and-config.md) for how
`config.toml` drives segment/theme selection and
[setup-statusline](../workflows/setup-statusline.md) for the `setup`/`init`
commands that create these files.
