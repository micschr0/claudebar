---
type: testing-guide
title: Test strategy and determinism
description: The layered claudebar test suite — unit tests, golden snapshots, the 544-row byte-exact render matrix, CLI process tests, and bats scripts — plus the determinism preconditions every byte-exact test pins, and how to regenerate goldens to prove a refactor is behavior-preserving.
tags: [testing, determinism, golden-snapshots, render-matrix, bats, claudebar]
verified:
  - by: openwiki/0.10.1
    at: 2026-12-21T20:39:36.919Z
sources:
  - id: openwiki-source-b7aa8518c713a86013b034d8
    resource: repo://.github/workflows/docs-links.yml
  - id: openwiki-source-886fbb2336c3635ef8adb3c3
    resource: repo://.github/workflows/rust.yml
  - id: openwiki-source-f511aae758ec5d25a9f8719a
    resource: repo://.github/workflows/security.yml
  - id: openwiki-source-3d0eac6530e4fcc66810652b
    resource: repo://.github/workflows/verify-install.yml
  - id: openwiki-source-727b56653fd0103b1858eee2
    resource: repo://.gitleaks.toml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-5c39d26440648d6fcf80937e
    resource: repo://fixtures/injection.json
  - id: openwiki-source-03ffc32a0ca502ab67c54b25
    resource: repo://install.sh
  - id: openwiki-source-72b5d686f860ea86c8592080
    resource: repo://mise.toml
  - id: openwiki-source-b7793decf9d7c9ba48e57e0f
    resource: repo://rust-toolchain.toml
  - id: openwiki-source-c38906bbfa9e9c69417b11b5
    resource: repo://src/cli.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-5e9d0d3a793adb710baab135
    resource: repo://src/segment/context.rs
  - id: openwiki-source-f4acb0adeb73aa0d54303a27
    resource: repo://src/segment/mod.rs
  - id: openwiki-source-d498d54938db40c967e5c84b
    resource: repo://src/tui/app.rs
  - id: openwiki-source-344d0ae26e653accaaef1142
    resource: repo://src/tui/mod.rs
  - id: openwiki-source-f3a5c40c6a613457e2524efb
    resource: repo://src/tui/snapshots/claudebar__tui__ui__tests__default.snap
  - id: openwiki-source-a6fdc4ded58d02706bae607e
    resource: repo://src/tui/ui.rs
  - id: openwiki-source-e6078ff042c5d55219bff634
    resource: repo://tests/cli_config_commands.rs
  - id: openwiki-source-794a8a61d981f5bedfb57b2d
    resource: repo://tests/cli_main_dispatch.rs
  - id: openwiki-source-16bfd49122b054de282b374c
    resource: repo://tests/cli_smoke.rs
  - id: openwiki-source-4f1069950e66d3fd4e8e67bd
    resource: repo://tests/demo_repos.bats
  - id: openwiki-source-2db1d88e7e18cc513f3fac5d
    resource: repo://tests/golden/render_matrix.txt
  - id: openwiki-source-cd66c9379c5d094a08541b0b
    resource: repo://tests/install.bats
  - id: openwiki-source-d6e43e19ed4d1ddc97fba7dc
    resource: repo://tests/render_golden.rs
  - id: openwiki-source-7c05385f1ffc32769ac0699c
    resource: repo://tests/render_matrix.rs
  - id: openwiki-source-6985a4c2991fb9e4f8cae70a
    resource: repo://tests/scripts.bats
  - id: openwiki-source-df8b50c1eec1716fb6947370
    resource: repo://tests/snapshots/render_golden__golden_dots_style.snap
  - id: openwiki-source-848e3d8a136631fb74fb1983
    resource: repo://tests/STABLE-RELEASE-EVIDENCE.md
  - id: openwiki-source-85075f394bbb0adb7aeaa677
    resource: repo://tests/STABLE-RELEASE-TESTPLAN.md
generated: { by: "opencode", at: "2026-12-21T20:39:36.919Z" }
---

# Test strategy and determinism

claudebar's test suite is built around one idea: **a refactor that claims to be
behavior-preserving proves it byte-for-byte against committed goldens**. Because
the output is a single ANSI status line whose width, glyphs, colors, and live
side effects all interact, most tests are not "does it contain the right
string" assertions but exact comparisons of rendered bytes against recorded
snapshots. Every ambient input the renderer reads — clock, home directory,
timezone, locale, terminal width, burn history, update cache — is either pinned
inside the test or explicitly asserted, so the goldens do not drift across
machines or runs.

This page is the reference for that contract. It documents each layer, the
fixture set, the determinism pins, the regeneration commands, and the manual
gate before release.

## The test layers

The suite is deliberately layered so that each level catches a different class
of regression, and so that a change can be localized to the narrowest layer
that can prove it.

```mermaid
flowchart TD
    unit["Unit tests in src<br/>(registry invariants, segment contracts,<br/>paths, sanitize, clock)"]
    golden["render_golden.rs<br/>(full-line snapshots, ESC as \\e)"]
    matrix["render_matrix.rs<br/>(byte-exact theme × style × layout matrix,<br/>544 rows vs tests/golden/render_matrix.txt)"]
    cli["cli_main_dispatch.rs + cli_smoke.rs<br/>(spawn the binary, assert exit codes / stderr)"]
    cfg["cli_config_commands.rs<br/>(setup/edit shell handling,<br/>file-size limits, permissions, ACLs)"]
    bats["bats scripts<br/>(install.sh, demo repos, scripts/ tooling)"]

    unit --> golden --> matrix
    matrix --> cli
    cli --> cfg
    cli --> bats
```

### Unit tests inside `src`

The renderer's invariants that do not need a full pipeline are tested at the
module level. The most structural is the `registry!` macro in
[`src/lib.rs`](../../src/lib.rs#L40-L78), which declares a name → value
registry from one list and generates a `NAMES` slice plus a `get()` with a
fallback. Each generated `registry_tests` module asserts two contracts:

- **`every_name_resolves_to_a_distinct_value`** — every name must resolve to
  its own value. A missing match arm falls through to the default and collides
  with it, which is exactly how the `rounded` style silently resolved to
  Powerline for its entire life while the tests of the day could not see it
  ([`src/lib.rs`](../../src/lib.rs#L61-L75)).
- **`an_unknown_name_falls_back`** — unknown names resolve to the configured
  fallback.

This macro backs both [`themes::NAMES`](../../src/themes/mod.rs#L422-L437)
(16 themes) and [`styles::NAMES`](../../src/styles/mod.rs#L173-L181) (8
styles). A theme-only test adds `bar_thresholds_distinct`, asserting the three
bar-threshold colors differ in every theme
([`src/themes/mod.rs`](../../src/themes/mod.rs#L440-L453)).

Other focused unit suites cover pure functions that feed the pipeline:
`paths::tests` pins the XDG-or-HOME resolution rules — an exported-but-empty
`XDG_CACHE_HOME=` counts as unset rather than resolving to `./claudebar`, and
an empty `$HOME` is *not* emptiness-checked
([`src/paths.rs`](../../src/paths.rs#L52-L105)). `sanitize::tests` pins
`strip_control` (strips ESC/BEL/CR/LF, keeps Unicode, leaves the `[` after an
ESC) and `abbreviate_path`'s `~` shortening
([`src/sanitize.rs`](../../src/sanitize.rs#L171-L195)). These module tests are
the bottom of the ladder: fast, hermetic, and the first to fail when a
leaf-level helper drifts.

### `render_golden.rs` — full-line snapshots

The middle layer is [`tests/render_golden.rs`](../../tests/render_golden.rs#L1-L247),
which renders every fixture under the default config (Tokyo Night + Powerline)
with a fixed clock and a fixed `$HOME`, and byte-compares the full line against
committed `insta` snapshots. ESC bytes are replaced with the literal `\e`
before snapshotting — that both makes diffs readable and proves no raw ESC from
host strings leaks through the output (every ESC in the output is one the
renderer emitted as a color code). Its main tests:

- **`golden_lines`** — one snapshot per `fixtures/*.json` glob, 14 fixtures.
- **`golden_matrix`** (CR-12) — every theme × `{ascii, powerline}` against
  `typical.json`, 16 × 2 = 32 snapshots under a distinct `{name}__{style}`
  suffix so none collide with the `golden_lines` glob outputs.
- **`golden_dots_style`** — the `dots` style is covered by neither of the
  above, so it gets one explicit snapshot.
- **`injection_no_control_byte_leak`** (CR-15) — renders `injection.json`,
  strips only the renderer's own SGR runs (`\x1b[…m`) by hand, and asserts the
  residue contains no ESC/BEL/CR/LF. This is the explicit version of the
  `render_fixture` comment, anchoring the `sanitize::strip_control` contract
  end-to-end.
- **`render_fixed_emits_full_pipeline`** and **`golden_ultra_effort`** — inline
  JSON exercising all eight default segments and a maximum-coverage fixture
  (max effort, approved PR, sub-agent, worktree, both rate-limit windows).

These snapshots use `insta`, so they regenerate with
`cargo insta review` or `INSTA_UPDATE=always`.

### `render_matrix.rs` — the byte-exact regression net

The strongest layer is [`tests/render_matrix.rs`](../../tests/render_matrix.rs#L1-L372),
a single test (`render_matrix_is_byte_identical`) that renders every fixture
under every theme × style × layout variant with all twelve segments enabled and
byte-compares the whole table against a committed golden
([`tests/golden/render_matrix.txt`](../../tests/golden/render_matrix.txt)).
The header documents why it is deliberately broader than `render_golden.rs`,
which covers only the eight default segments under one style pair — the gaps
`burn`, `clock`, `dev-context`, `update-notice`, the `auto` wrap path, and five
of the eight styles are exactly where a silent regression could hide.

Rather than the naive full cross product (14 fixtures × 16 themes × 8 styles ×
4 variants = 7168 rows, ~3 MB, unreviewable), `build_matrix` splits the axes
into two sweeps, dropping the row count 14× to 544 while keeping defect
detection:

- **Structure sweep** — every fixture × style × `VARIANTS` on one theme
  (`tokyo-night`). Catches anything that changes layout, glyphs, segment order,
  or wrapping. `VARIANTS` is `(layout, COLUMNS, clock_mode)`:
  `("fixed","0","24h")`, `("fixed","0","12h")`, `("auto","60","24h")`,
  `("auto","100","24h")`. Both `auto` widths are below the 128-column widest
  line on purpose — that forces the wrap path to actually run.
- **Palette sweep** — every theme on the segment-richest fixtures
  (`typical`, `dev_context`, `over_limit_5h`), in an icon-ful and an icon-less
  style (`powerline`, `ascii`). Catches a swapped or drifted color slot, since
  a theme contributes only color slots, never structure.

Each row is written as `layout/columns/clock_mode|fixture|theme|style|…line…`,
with ESC → `\e` and the wrap newline → `\n` so every combination stays exactly
one line in the golden — a raw newline would silently split a row and misalign
every diff. Column order is fixed, so a diff points straight at the combination
that changed. On mismatch, `describe_diff` reports the first differing row and
the total count rather than dumping thousands of lines.

`load_fixtures` asserts `PALETTE_FIXTURES` names all exist, so a typo cannot
silently skip the palette sweep and still produce a green, smaller golden.

### `cli_main_dispatch.rs` and `cli_smoke.rs` — the binary as a black box

The next layer spawns the actual binary via
`env!("CARGO_BIN_EXE_claudebar")` and asserts real process behavior — exit
codes and expected stdout/stderr — rather than calling library functions
([`tests/cli_main_dispatch.rs`](../../tests/cli_main_dispatch.rs#L1-L26)). It
covers the full command surface: `render` exit-0 with and without stdin,
`init --print`/`--force`, `list` themes and `list --list-segments`, `sync`
round-trip (including that it does *not* add an automatic update-notice
segment, and that a write failure preserves the original config), `doctor`,
`completions bash`, `--help`/`--version`, `edit` editor dispatch, `setup`
non-interactive flows, and `update --check` including the offline-failure cache
behavior and the many-betas/missing-stable channel handling. Unknown theme,
style, and segment names produce a `claudebar: warning:` on stderr and fall
back rather than erroring ([`src/main.rs`](../../src/main.rs#L66-L95)).

The missing-Git test renders the same temporary repository twice. It checks
that the branch appears with Git available and that the command still exits
successfully with no Git segment when Git is unavailable. Only the second
child's `PATH` changes, so parallel tests can still run Git
([`tests/cli_main_dispatch.rs`](../../tests/cli_main_dispatch.rs#L106-L147)).

[`tests/cli_smoke.rs`](../../tests/cli_smoke.rs#L1-L62) is the smallest slice:
spawn the binary with a known fixture on stdin and assert exit-0 plus non-empty
stdout, plus the `smoke` subcommand.

### `cli_config_commands.rs` — setup/edit shell handling and file safety

[`tests/cli_config_commands.rs`](../../tests/cli_config_commands.rs#L1-L651)
is a deep regression suite for `setup` and `edit` — the two commands that
spawn a shell and write a user's settings. Its themes are safety and
preservation:

- **File-size limits** — `setup_short_write_preserves_settings_and_backup`
  runs the binary under `ulimit -f 1` (and points the child's LLVM profile at
  `/dev/null`) and asserts a truncated write leaves the original settings
  byte-identical, with exactly one `0o600` `.bak-*` backup.
- **Permissions and umask** — `setup_creates_settings_with_private_mode_respecting_umask`
  asserts private `0o600`/`0o400` modes under `umask 000`/`200`; `init_creates_private_config_with_permissive_umask`
  covers config creation.
- **ACL behavior** — a Linux `acl_tests` module and a macOS
  `backup_suppresses_macos_acl_inheritance` test pin that the backup never
  grants a target's or inherited ACL to the backup copy, and that forced setup
  preserves an existing ACL on the target while restricting inherited ACLs.
  These skip cleanly on filesystems without ACL support. The macOS test is
  run explicitly on an APFS runner in CI.
- **Shell metacharacter safety** — `setup_quoted_binary_path_executes_with_spaces_apostrophe_and_metacharacters`
  and `edit_editor_flags_and_config_path_are_safe_data` prove a binary path or
  config path containing spaces, apostrophes, `$`, `;`, and `--flag` is passed
  literally and executed correctly, with no injection into the generated hook
  or editor invocation. `edit_propagates_editor_failure` and
  `edit_rejects_malformed_editor_command` pin editor failure and parse-error
  propagation.
- **No side effects on samples** — `setup_and_smoke_samples_do_not_write_render_state`
  proves `smoke` and `setup` never write config/cache/burn/limit state, and
  `live_render_records_burn_and_both_rate_limit_windows` proves a real `render`
  does record burn samples and syncs both rate-limit windows.
- **Malformed input** — `setup_print_malformed_json_does_not_write_and_normal_setup_still_backs_up`
  and the `main_setup_malformed_json_is_surfaced_and_backed_up` tests ensure
  malformed settings are never rewritten.

### bats scripts

Shell-level behavior is covered by bats suites, run in CI as
`bats tests/*.bats`:

- **`install.bats`** ([`tests/install.bats`](../../tests/install.bats#L1-L562))
  sources `install.sh` directly (the script guards its entry point so sourcing
  does not run the installer) and exercises `detect_target` (CLAUDEBAR_TARGET
  override, uname → musl/apple triples, unsupported-arch silence), release JSON
  parsing (`release_tag`, `find_asset_url`, pinned-version metadata),
  `configure_release` validation (malformed `CLAUDEBAR_VERSION`, unknown
  `CLAUDEBAR_CHANNEL`, pinned beta metadata), host trust
  (`require_github_host` rejects non-GitHub, plain-http, and lookalike domains),
  and `verify_checksum`. A pinned install that cannot find its exact checkout
  version fails rather than silently building a different version. It also
  covers the transactional third-party notices handling: `install_binary` keeps
  archive notices, clears stale notices for legacy archives, refuses a
  non-regular destination, and restores previous notices when notices or binary
  replacement fails; `install_from_source` installs `docs/THIRD_PARTY_NOTICES.txt`
  and leaves the existing binary untouched on a notices failure.
  For uninstall provenance it verifies that `record_installed_link` stores
  absolute paths once, `link_onto_path` records the created link and uninstall
  removes it with the state file, `uninstall_claudebar` removes the binary,
  notices, and only installer-recorded symlinks while preserving and reporting a
  manual symlink with the same target, and a real `bash install.sh --uninstall`
  ignores invalid release env variables; `main --uninstall` skips dependency
  checks and installation. The networked happy path is covered separately by
  `.github/workflows/verify-install.yml`.
- **`demo_repos.bats`** ([`tests/demo_repos.bats`](../../tests/demo_repos.bats#L1-L71))
  runs `scripts/make_demo_repos.sh` once and asserts the deterministic git-state
  contract the README screenshots depend on: per-repo branch name, ahead/behind
  counts, and modified/untracked tallies (e.g. `demo-busy` is
  `feature/render-cache ↑3 ↓1 M4 ?2`), plus that re-running is idempotent.
- **`scripts.bats`** ([`tests/scripts.bats`](../../tests/scripts.bats#L1-L188))
  syntax-checks the `scripts/` tooling, pins the fail-fast guards of
  `gen-gallery.sh` (refuses a missing binary, fails when no themes parse), and
  tests `splice_changelog.py`: inserting a release after Unreleased while
  removing released bullets and empty subsections, falling back to the
  next-release marker when Unreleased is absent, dropping a duplicate version
  heading together with its body, and failing clearly on a missing marker or a
  malformed section. Runtime behavior of `gen_terminal_gifs.sh` (needs
  asciinema/agg/tmux/Nerd Fonts) is intentionally not exercised.

## CI gates

- **`rust.yml`** pins Rust 1.100.1 to match `rust-toolchain.toml` and runs
  `cargo fmt --all --check`, `cargo clippy --locked --all-targets --all-features`
  and `--no-default-features`, docs, and `cargo test --locked` for both feature
  configurations with `INSTA_UPDATE=no`, then an auditable release build,
  all-feature LCOV coverage with a `covrs` PR comment, and `dist generate --check`.
  Its four-target release-profile build matrix still starts on docs-only pull
  requests but skips its steps so the required build contexts report success.
- **`security.yml`** runs shellcheck, ruff, actionlint (1.7.12 container),
  bats, Semgrep (trailofbits config), `cargo audit` with the pinned-toolchain
  third-party notices and font-license checks, gitleaks (configuration supplied
  via `GITLEAKS_CONFIG`), and zizmor.
- **`docs-links.yml`** installs checksum-verified lychee 0.24.2 and runs an
  offline Markdown link check with anchor-only fragment checks over tracked
  Markdown (excluding `openwiki/` and `video/archive/`) on pushes and pull
  requests to `main`.

## The fixtures

`fixtures/*.json` are the canonical inputs shared by every layer. They are the
same files the TUI uses for its built-in samples. The preview shares the
compositor, with its own clock and no live state writes
([`src/tui/sample.rs`](../../src/tui/sample.rs#L1-L57)). Each is a realistic
Claude Code hook JSON document:

- `typical.json` — cwd + context + rate-limits + model + effort; the baseline
  used by `smoke`, the setup preview, and the golden matrix's structure theme.
- `dev_context.json` — adds worktree, PR (approved), and agent (sub-agent);
  the segment-richest fixture used in the palette sweep.
- `over_limit_5h.json` — five-hour rate-limit at 105%, driving the crit colors.
- `no_git.json` — `cwd` is `/tmp`, so the git command really shells out and
  (on a non-repo machine) the git segment stays empty; used to keep golden
  snapshots independent of the checkout's own git state.
- `no_effort.json`, `effort_max.json` — effort-absent and effort-max bounds.
- `weekly_at_50.json`, `weekly_below_50.json` — seven-day rate-limit windows on
  either side of the default 75% display threshold.
- `over_100_context.json` — context at 142% (over budget).
- `huge_tokens.json` — token counts in the millions.
- `bad_types.json` — string tokens, boolean output, non-numeric percentages,
  to prove type-coercion robustness.
- `missing_resets.json` — a rate limit with no `resets_at`.
- `injection.json` — `cwd` and `model.display_name` carry ESC/BEL/CR/LF, for
  the control-byte-leak tests.
- `empty.json` — `{}`.

`tests/golden/render_matrix.txt` is the single committed golden for the matrix;
`tests/snapshots/` holds the `insta` snapshots.

## Determinism preconditions

The byte-exact tests pass `now`, `home`, and timezone directly into
`render_with` rather than reading them, so those three are pinned by
construction. The remaining ambient inputs are pinned per-test or per-variant,
because each silently varies per machine or per run otherwise
([`tests/render_matrix.rs`](../../tests/render_matrix.rs#L18-L39)):

- **`FIXED_NOW`** = `1_899_990_000`, "just before the fixtures' far-future
  `resets_at` epochs", so every countdown is positive and stable. `FIXED_HOME` =
  `/home/me`. **`FIXED_TZ`** = `3600` (UTC+1) — non-zero on purpose, so a bug
  that drops the offset shows up.
- **`clock_mode`** — pinned per matrix variant. Left on `"auto"` it reads
  `LC_TIME`/`LC_ALL`/`LANG` and picks 12h or 24h from the *machine's locale*.
  `LC_ALL=C` is also set for belt-and-braces.
- **`COLUMNS`** — pinned per variant. Unset, `render_auto` shells out to
  `stty` and the wrap point depends on the terminal running the test; worse,
  the widest line is 128 columns, so a generous width would silently never
  execute the wrap path.
- **`CLAUDEBAR_BURN_FILE`** — seeded via `seed_burn_file` with five samples
  100s apart rising 10%→50%, using the fixtures' five-hour reset so the segment
  is in its active state with a known ETA. A post-render read asserts the
  sample renders did not append to the writable burn history.
- **`update`** — passed explicitly as a `Version::parse("2999.1.1")` so the
  badge ignores the machine's update cache.
- **`CLAUDEBAR_LIMIT_SYNC_DIR`** — redirected to a temp dir; the store is off
  by default but a stray real one must not leak in.

Two preconditions cannot be pinned from inside the test, only **asserted** by
`check_preconditions` ([`tests/render_matrix.rs`](../../tests/render_matrix.rs#L300-L335)):

1. **`/tmp` is not inside a git repository.** `no_git.json` points `cwd` at
   `/tmp`, which exists, so the git segment really shells out there; the golden
   was recorded on a machine where `/tmp` is not a repo and the segment stays
   empty. The assertion runs `git -C /tmp rev-parse --is-inside-work-tree` and
   fails the test on a repo machine — otherwise the matrix would still pass,
   just against different content than it was recorded with.
2. **The seeded update version is still newer than the running binary.** The
   badge only shows a release newer than the running binary; if claudebar ever
   ships a version above `2999.1.1`, the badge vanishes and every row changes
   for a reason unrelated to rendering. The assertion compares the seed against
   `env!("CARGO_PKG_VERSION")`.

Both are silent-wrong-answer failures otherwise: the matrix would still be
green, but against different content than it was recorded with.

## Regeneration commands

Goldens are regenerated deliberately, because regenerating is how an intended
change is reviewed:

- **`render_golden.rs`** snapshots: `cargo insta review`, or
  `INSTA_UPDATE=always cargo test --test render_golden`.
- **`render_matrix.rs`** golden:
  `UPDATE_MATRIX=1 cargo test --test render_matrix`. On a mismatch the test
  prints the first differing row, the total changed count, and this exact
  command, plus the advice to review it row by row before regenerating.

In CI the suites run with `INSTA_UPDATE: no`, so an un-regenerated snapshot
fails the build rather than silently updating.

## The stability release gate

The manual gate before any release is
[`tests/STABLE-RELEASE-TESTPLAN.md`](../../tests/STABLE-RELEASE-TESTPLAN.md) —
an active release test catalog, to be run against the exact release candidate
(not an older build), recording version, commit, artifact digest, platform,
date, and result for each run. A failed required check blocks release until it
is fixed or its risk is explicitly accepted, and setup tests must never run
against a real user's settings.

Its before-release checklist spans the artifact identity and embedded
dependency audit (`rust-audit-info` on all four candidate archives), the CLI and
render smoke checks on each native platform, configuration and setup safety
(read-only previews, conflict rejection, byte-identical backups), interactive
TUI use on a real terminal, upgrade from the previous stable, channel behavior,
every install path, and the pnpm Linux/glibc packaging regression. Dated
verification runs from past candidates, including the `2026.12.1-beta.1`
candidate and the staged `2026.12.4` build with the pnpm libc-inference
blocker, are preserved separately in
[`tests/STABLE-RELEASE-EVIDENCE.md`](../../tests/STABLE-RELEASE-EVIDENCE.md) as
historical snapshots rather than current blockers. Release CI details are in
[CI and release pipeline](../operations/releasing.md).

## Related pages

- [Render pipeline (hot path)](../architecture/render-pipeline.md) — what the byte-exact tests actually render and where live side effects happen.
- [Segment system](../concepts/segments.md) — the `Segment` trait and `SegmentKind` registry the fixtures feed.
- [Segments catalog](../concepts/segments.md) — the twelve segments the matrix enables.
- [Themes and styles](../concepts/themes-and-styles.md) — the 16-theme × 8-style space the matrix sweeps.
- [CI and release pipeline](../operations/releasing.md) — how `cargo test`, bats, and the release gate run in CI.
