# Contributing to claudebar

Thanks for contributing. This file documents what we expect from a PR and the
local discipline we run before reviewers get involved.

## Development setup

- [Install mise](https://mise.jdx.dev/installing-mise.html) 2026.11.14 or newer
  and make sure it is on your `PATH`. From the repository root, review
  `mise.toml`, then run:

  ```bash
  mise tasks ls
  mise run build
  mise run test
  ```

- `mise run` does not automatically install tools before starting tasks. The
  repository pins Rust 1.100.1 with `rustfmt`, `clippy`, and the
  `x86_64-unknown-linux-musl` target in `rust-toolchain.toml` (the notices
  check needs that standard library). Use that toolchain; Linux x86_64 GNU
  builds also use the `mold` linker configured in `.cargo/config.toml`.
- Snapshots live in `tests/snapshots/`. Use `cargo insta review` to accept
  intentional changes or `mise run test-update` to regenerate snapshots.
- Pre-PR gate (must pass locally before opening a PR):

  ```bash
  cargo fmt --all --check
  cargo clippy --locked --all-targets --all-features -- -D warnings
  cargo clippy --locked --no-default-features -- -D warnings
  mise run test
  mise run lint
  mise run check-scripts
  mise run check-docs
  ```

`mise run lint` requires ShellCheck, Ruff, actionlint, zizmor, and
Gitleaks and applies the same ShellCheck severity and actionlint config as CI.
`mise run check-scripts` requires Bats; `mise run check-docs` requires Lychee
0.24.2. `mise run` does not install tools automatically.

For an optimized build, run `cargo build --release`; for a render-only build,
run `cargo build --release --no-default-features`. To install claudebar into
`~/.claude`, run `bash install.sh`.

Use `mise run render` for the `typical` fixture, `mise run render -- over_limit_5h`
for an explicit fixture, and `mise run render-all` for every fixture. `render-all`
stops if a fixture cannot be read or rendering fails.

To regenerate the README screenshots, build the release binary first, then
install `playwright-core` into `PW_MODULES` (default `/tmp/pw/node_modules`,
for example with host `npm install --prefix /tmp/pw playwright`). PNG
rendering also needs the Hack Nerd Font TTF in `NF_FONT_DIR` (default
`/tmp/fonts`) and either a host Chrome/Chromium (`CLAUDEBAR_CHROME`), which
runs host Node.js against `PW_MODULES/playwright-core`, or Docker with the
Playwright image (`DOCKER_HOST` defaults to `unix:///var/run/docker.sock`); the
image runs Node.js and Chromium but still bind-mounts `PW_MODULES` at
`/node_modules`, so `playwright-core` must be installed there too. See
[`scripts/gen_screenshots.py`](scripts/gen_screenshots.py) for the setup
commands and defaults, then run:

```bash
cargo build --release && mise run demo-repos
CLAUDEBAR_CHROME=/path/to/chrome mise run screenshots
```

Without `CLAUDEBAR_CHROME`, rendering goes through the Playwright Docker image.
`mise run screenshots-svg` regenerates only the animated SVG and needs no
browser. The TUI screenshot generator (`scripts/gen_tui_screenshot.py`) also
requires `tmux` and a host Chrome.

The tasks run in order and stop on the first failure. A second task name without
a separator is passed as an argument; `:::` can run the tasks in parallel.

`mise run release` starts the release-prep workflow with today's CalVer as its
default. Pass an explicit version with `mise run release -- 2026.8.20`.
For a prerelease, pass one version ending in `-beta.<digits>`, for example
`mise run release-beta -- 2026.8.20-beta.1`. The workflow validates the full CalVer.
A release is complete only after `mise run release-verify -- <version>` exits 0.

## Coverage discipline

The Rust verification job runs `cargo llvm-cov` on Ubuntu with all features
and generates `lcov.info`. [`scttnlsn/covrs`](https://github.com/scttnlsn/covrs)
uses it for coverage summaries and line annotations on same-repository PRs.
Generate the HTML report locally with `mise run coverage-html`.

With `cargo-llvm-cov` on your `PATH`, run the matching coverage tasks locally
before pushing:

```bash
mise run coverage         # summary line
mise run coverage-html    # browseable HTML at target/llvm-cov/html/index.html
mise run coverage-lcov    # lcov.info at repo root
```

### What the bot tells you

`covrs` annotates **new lines you add** with a check (not a block). It's
soft feedback — PRs that intentionally leave a branch untested can still be
merged; just call it out in the PR description. There is no project-wide
`--fail-under-lines` threshold.

### Fork PR caveat

PRs opened from forks do **not** get the bot comment. GitHub's `${{ github.token }}`
is read-only on fork PRs by design. As an external contributor, run
`mise run coverage` locally and check the results before pushing.

### Discipline

Do **not** regress the project total by more than 1 percentage point without a
note in the PR description. Coverage is a leading indicator, not the goal — a
small deliberate drop is fine when the alternative is an un-testable design.

## Testing patterns

- TUI code is covered by `TestBackend` frame snapshots (`draw_snapshots` in
  `src/tui/ui.rs`), key-dispatch tests (`src/tui/mod.rs`), and state tests
  (`src/tui/app.rs`). Add new cases in the matching `#[cfg(test)]` block and
  review intentional snapshot changes with `cargo insta review`.
- If your PR touches one of the segments in `src/segment/`, the render layer in
  `src/render/`, or anything in `src/model/`, expect a reviewer to ask whether
  new branches gained tests. The harness for each is in the matching
  `#[cfg(test)] mod tests` block — match the existing patterns there.

## Conventions

- **Strict TDD**: write a failing test before the implementation change.
  Coverage expansion is mechanical when every new branch gets a test first.
- **No new runtime dependencies** without a discussion in the PR — the binary
  stays lean. Tests may add dev-dependencies freely.
- **Feature gating**: anything TUI-only stays behind `#[cfg(feature = "tui")]`
  so a `--no-default-features` build is render-only.
- **Module docs** (`//!`) on every module; `///` on every `pub` item; non-obvious
  guards get a `//` comment explaining why.

## Reporting issues

Use the GitHub issue tracker for bug reports and feature requests. For security
reports, follow `SECURITY.md` — do not file a public issue.

## Commit hygiene

- One logical change per commit. Squash locally before pushing if your branch
  accumulated exploratory commits.
- Conventional Commits subject line (`feat:`, `fix:`, `chore:`, `docs:` …).
- No `Co-Authored-By:` trailer.
