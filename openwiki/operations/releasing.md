---
type: operations-doc
title: CI and release pipeline
description: How claudebar gets from a merged PR to a published release — the Cargo.toml-as-source-of-truth CalVer ritual, the GitHub Actions that build, gate, tag, build-with-cargo-dist, repackage to npm, and verify installs, and the deny-by-default security posture behind tags, releases, and tokens.
tags: [ci, release, cargo-dist, github-actions, calver, install, security]
verified:
  - by: openwiki/0.10.1
    at: 2026-12-21T12:33:41.919Z
sources:
  - id: openwiki-source-0b963cd19683902146103d64
    resource: repo://.github/workflows/commits.yml
  - id: openwiki-source-b7aa8518c713a86013b034d8
    resource: repo://.github/workflows/docs-links.yml
  - id: openwiki-source-3b8ad14d6e1db1f7ce90ccce
    resource: repo://.github/workflows/npm-release.yml
  - id: openwiki-source-38ae47e015bb73f99e03fba8
    resource: repo://.github/workflows/npm-test.yml
  - id: openwiki-source-42d78c0f5afec5496a3e5586
    resource: repo://.github/workflows/release-prep.yml
  - id: openwiki-source-4d1d392666be6dfdd7a91a2e
    resource: repo://.github/workflows/release.yml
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
  - id: openwiki-source-407c9a6e527149f6896feb52
    resource: repo://cliff.toml
  - id: openwiki-source-03ffc32a0ca502ab67c54b25
    resource: repo://install.sh
  - id: openwiki-source-83da5ba698fd7d45b1b03670
    resource: repo://npm/publish.js
  - id: openwiki-source-a040dd20ede532da30b5abc0
    resource: repo://RELEASING.md
  - id: openwiki-source-b7793decf9d7c9ba48e57e0f
    resource: repo://rust-toolchain.toml
  - id: openwiki-source-cd66c9379c5d094a08541b0b
    resource: repo://tests/install.bats
generated: { by: "opencode", at: "2026-12-21T12:33:41.919Z" }
---

# CI and release pipeline

claudebar's CI is a set of GitHub Actions around a single idea: **Cargo.toml
is the single source of truth for the version** and a pushed CalVer tag ships a
release. `release.yml` starts from
[cargo-dist](https://opensource.axo.dev/cargo-dist/) output (pinned to 0.32.0)
and is maintained by hand under `allow-dirty = ["ci"]`; a small set of
hand-maintained workflows wraps it: release prep opens the bump PR, npm-release
repackages the built binaries for npm, verify-install runs `install.sh` against
the live assets, and security/rust/commits gate every PR.

The install paths those releases feed (script, Homebrew, npm, mise) are
documented in [Install and distribution](installation-and-distribution.md)
; this page covers the machine that makes them exist.

## Workflow inventory and triggers

```mermaid
flowchart TD
    subgraph pr["Pull request to main"]
        w_rust["rust.yml<br/>(fmt, clippy, test, docs, llvm-cov, dist config check)"]
        w_commits["commits.yml<br/>(conventional subjects)"]
        w_sec["security.yml<br/>(shellcheck, actionlint, semgrep, cargo audit, notices, zizmor)"]
        w_links["docs-links.yml<br/>(Markdown links and anchors)"]
        w_npmtest["npm-test.yml<br/>(npm/pnpm packaging regressions)"]
    end

    subgraph prep["release-prep.yml (manual dispatch)"]
        bump["prepare job<br/>Cargo.toml + Cargo.lock bump,<br/>git-cliff changelog, PR"]
        tagjob["tag job<br/>push to main touching Cargo.toml"]
    end

    subgraph release["release.yml (tag push)"]
        relplan["plan (dist host)"]
        relbuild["build-local + build-global artifacts"]
        relhost["host — create GitHub Release<br/>with Install section + prerelease prune"]
        relbrew["custom-homebrew-app-token —<br/>publish Formula to homebrew-tap"]
    end

    subgraph downstream["Downstream (release published)"]
        n["npm-release.yml<br/>publish @micschr0/claudebar to npm"]
        v["verify-install.yml<br/>end-to-end install.sh in clean HOME"]
    end

    w_rust --> check2["merge gate"]
    w_commits --> check2
    w_sec --> check2
    w_links --> check2
    w_npmtest --> check2

    check2 -->|"merge"| bump
    bump -->|"chore(release) PR merged"| tagjob
    tagjob -->|"git tag via GitHub App token"| relplan
    relplan --> relbuild --> relhost --> relbrew
    relhost -->|"on: release: published"| n
    relhost --> v

    renovate["renovate.yml<br/>nightly dependency PRs"] -->|"PRs"| pr
```

The wiki is maintained locally and intentionally has no CI workflow.

| Workflow | Files/trigger | What it does |
| --- | --- | --- |
| `rust.yml` | push to `main`, PRs to `main` | CI gate: fmt, clippy (all + no-default-features), docs, tests (all + render-only), `cargo auditable build --release`, llvm-cov with a `covrs` PR comment, plus a four-target release-profile build matrix. Pins Rust 1.100.1 to match `rust-toolchain.toml`; the build matrix still starts on docs-only PRs but skips its steps so required checks report success. Also runs `dist generate --check` for the dist config; `release.yml` is skipped under `allow-dirty = ["ci"]` and reviewed by hand. |
| `commits.yml` | PRs to `main` | Rejects non-conventional commit subjects (`feat/fix/docs/...!?: `). |
| `docs-links.yml` | push/PR to `main` | Installs checksum-verified lychee 0.24.2 and runs an offline Markdown link check with anchor-only fragment checking over tracked `*.md` files (excluding `openwiki/` and `video/archive/`) with read-only contents permission. |
| `security.yml` | push/PR to `main`, dispatch | shellcheck, ruff, actionlint (1.7.12 container, warnings severity), bats, semgrep (trailofbits config), `cargo audit`, pinned-toolchain third-party notices and font-license checks, gitleaks (config via `GITLEAKS_CONFIG`), zizmor (pedantic persona, online audits). |
| `npm-test.yml` | PRs, push touching `npm/**` | Packages the npm templates with a checksum-pinned pnpm 12.26.0 and runs `node --test npm/platform.test.js npm/publish.test.js` on Linux/glibc. |
| `release-prep.yml` | manual dispatch with a version input; push to `main` touching `Cargo.toml` | Two jobs. `prepare` bumps Cargo.toml, syncs Cargo.lock via `cargo metadata`, generates the git-cliff changelog section, splices it after Unreleased with `python3 scripts/splice_changelog.py` (removing released bullets from Unreleased), and opens `chore(release): <version>`. `tag` reads the version from Cargo.toml and pushes the tag via the GitHub App token. |
| `release.yml` | push of a tag matching `**[0-9]+.[0-9]+.[0-9]+*` (no `v` prefix), PRs, dispatch with `dry_run` | cargo-dist: plans, builds four target archives plus `sha256.sum`, hosts the GitHub Release (dry run uploads artifacts only; dispatches use a separate `-dry-run` concurrency group so they cannot cancel a real release) with best-effort attestations and a rewritten Install section, publishes the Homebrew formula, prunes superseded prereleases, announces. |
| `npm-release.yml` | `release: published`, dispatch with a tag input | Repackages the exact binaries from the GitHub Release archives into `@micschr0/claudebar` + four platform optionalDependency packages and publishes to npm under `latest`/`beta`. |
| `verify-install.yml` | `release: published`, dispatch with tag input | End-to-end `install.sh` runs against published assets in a clean HOME with cargo stripped from PATH, on Linux musl x86_64/ARM64 and macOS Intel/ARM. |
| `renovate.yml` | cron `0 3 * * *`, dispatch | Runs Renovate (pin `ghcr.io/renovatebot/renovate:45.4.0`) against `renovate.json` with a GitHub App token. |
| `pages.yml` (misc) | push to `main` touching `docs/**`, dispatch | Deploys the docs site to GitHub Pages (unrelated to CI gating). |

## The CalVer version model

claudebar uses digit-first CalVer `YYYY.M.PATCH` (`2026.12.4`, no `v` prefix)
with optional explicit `-beta.N` suffixes. Three rules make it work:

- **Cargo.toml is the source of truth.** cargo-dist reads the manifest and
  requires the pushed tag to equal it byte-for-byte; a mismatched tag errors
  the release. Bump the manifest **before** tagging.
- **No leading zeros.** `2026.06.25` is invalid semver and breaks both the
  Cargo manifest parse and the dist tag/version match.
- **`-beta.N` is explicit on purpose.** `release.yml`'s prune step deletes
  older beta releases and tags by CalVer ordering, so N cannot be derived from
  the tag list. Check the releases page for the current beta before picking N.

Because any push to `main` that touches Cargo.toml triggers the tag job, **a
bare `git push` of a version bump cuts a release** — deliberate, but it means
the manifest must never be bumped on `main` unless a release is intended.

## The release ritual (release-prep.yml)

1. **Dispatch** `release-prep.yml` — `version` defaults to today's CalVer:
   `gh workflow run release-prep.yml` or `... -f version=2026.8.20-beta.1`.
2. **`prepare`** validates the version against the CalVer regex (rejecting
   leading zeros and existing tags), edits only the first `version = ` line of
   Cargo.toml, syncs Cargo.lock with `cargo metadata --format-version 1`
   (resolving the registry index without compiling), generates the changelog
   section with git-cliff, splices it after Unreleased with
   `scripts/splice_changelog.py`, and opens `chore(release): <version>`
   containing exactly those three files.
3. **Review/merge the PR.** The changelog bullets are commit subjects and can
   be rewritten into prose; `chore` commits (mostly Renovate) are excluded by
   `cliff.toml`.
4. **`tag`** fires on the merge push touching Cargo.toml, reads the version,
   and pushes `refs/tags/<version>` through the GitHub API using a GitHub App
   token. If the tag already exists it is a no-op (that is how a manual
   `git push --tags` and the automation coexist).

### Manual fallback

When the release-prep workflow is unavailable, bump `Cargo.toml`, sync
`Cargo.lock`, and generate the changelog section on a release branch as above,
then splice it with `python3 scripts/splice_changelog.py /tmp/section.md`. Push
the release branch and open/merge a PR into `main` (required checks apply; the
repository only enables squash merges) instead of pushing a release bump
straight to `main`. After the merge, fetch `origin/main`, assert that
`origin/main:Cargo.toml` carries the intended version, and check the remote tag
first because the `tag` job may already have pushed it. Only when it is absent,
create the tag on `origin/main` (`git tag "$version" origin/main` and push the
tag) — never tag a local release-branch commit that may not have landed on the
default branch. A stale local tag makes `git tag` refuse, and a racing manual
tag push is rejected or sees the existing tag; neither moves a published tag.

### git-cliff changelog generation

`cliff.toml` maps conventional commits into Keep-a-Changelog sections with
`<!-- N -->` group prefixes used only for ordering (stripped from output) and
drops `^chore` entirely. Two non-obvious behaviors:

- **Beta:** `git-cliff --unreleased --tag <calver>` — delta since the last tag.
- **Stable after betas:** a patched config narrows `tag_pattern` to stable-only
  tags and runs the range `<last-stable>..`, so commits already shipped in
  intermediate betas land in the stable section. `dist` shows only the
  `## [<version>]` section on the release page; without the rollup, a stable
  release would list just the post-beta delta.
- `scripts/splice_changelog.py SECTION_FILE [CHANGELOG_FILE]` inserts the new
  release section after the `## [Unreleased]` block so Unreleased stays at the
  top below `<!-- next-release -->` (if Unreleased is absent, it inserts
  directly after the marker). It removes bullets from Unreleased that appear in
  the new release section, drops `###` subsections that become empty, and
  removes later duplicate version headings together with their section bodies
  until the next `## ` heading (keeping the first) — duplicate headings would
  otherwise abort dist's changelog parse. Missing markers or a malformed section
  fail clearly.
- `CHANGELOG.md` is auto-detected by dist for the Release body — there is
  deliberately **no** `changelog` key in `[workspace.metadata.dist]`.

## release.yml — the cargo-dist pipeline

The workflow starts from `dist generate` and is maintained by hand (pinned
SHAs, app-token releases); `allow-dirty = ["ci"]` in `Cargo.toml` tells dist to
ignore `.github/workflows/release.yml`. Consequently the `dist generate --check`
step in `rust.yml` does not check or overwrite `release.yml`; manual edits
(marked `⚠️ Reapply after dist generate`) must be reviewed by hand. The pinned
dist version is `cargo-dist-version = "0.32.0"` in
`[workspace.metadata.dist]`.

The dist config in Cargo.toml pins the four targets (Linux and macOS ×
x86_64/aarch64, explicitly including the two musl targets Github's default
does not), `unix-archive = ".tar.gz"` to preserve the install.sh URL contract,
`checksum = "sha256"`, `cargo-auditable = true` (dependency info embedded for
`cargo audit` binary scanning), Homebrew as the only dist-built installer,
`auto-includes = true` plus `include = ["docs/THIRD_PARTY_NOTICES.txt"]` so
release archives bundle the notices, and `publish-prereleases = true` so beta
tags drive the same Homebrew job into the `-beta` branch.

Job flow: `plan` (installs dist 0.32.0 from the installer script, runs
`host --steps=create --tag=<tag>` on push or `plan` on PRs so fork PRs avoid
target-repo secrets, caches the dist binary as an artifact) → `build-local-artifacts`
(matrix of the four targets; checksum-verifying `install-action` install of
`cargo-auditable@0.7.8`) and `build-global-artifacts` (universal installers)
→ `host` (uploads artifacts, generates attestations, creates the GitHub
Release) and `custom-homebrew-app-token` (publishes the formula) → `announce`.

### The GitHub Release body

`host` does not use dist's body verbatim. It splits dist's announcement on its
deterministic headings, drops the Homebrew-only Install section, keeps the
notes and the Download table, and splices in a channel-corrected Install block
(script + Homebrew + mise + npm for stable). For prereleases, the block pins
the script command to the exact release with
`CLAUDEBAR_VERSION=<tag> CLAUDEBAR_CHANNEL=beta` (a placeholder replaced from
the workflow's `RELEASE_TAG` env var after a quoted heredoc), states that
Homebrew's `claudebar-beta` formula tracks the latest beta channel and may not
install that exact release, and notes that mise and npm track latest stable.
The split is fail-open: without the headings the body passes through whole.

### Homebrew formula publishing

The `custom-homebrew-app-token` job pushes `Formula/claudebar.rb` (stable) or
`Formula/claudebar-beta.rb` (prerelease) to `micschr0/homebrew-tap` using a
separate `HOMEBREW_TAP_APP_ID` app token scoped to that repo. For betas it
strips the bottle block and renames the class to `ClaudebarBeta` (a dash
suffix, because `@beta` would not be a legal Ruby constant), asserting the
substitution count so template drift aborts. It then load-tests the formula
through `brew info` in a temporary tap with `brew trust --formula` scoping
trust to the generated formula only — a class/filename mismatch fails at
publish time instead of at user install time. Stable and beta are never
committed in the same commit, so `brew upgrade` cannot bounce stable users
onto the beta channel.

### Third-party notices

`rust-toolchain.toml` pins the release toolchain to 1.100.1. After any
`Cargo.lock` or toolchain change, `RELEASING.md` requires regenerating and
committing the third-party notices and bundled font licenses; the Security
workflow runs both checks and fails CI if they are stale. Release archives and
npm packages ship `THIRD_PARTY_NOTICES.txt`.

### Prerelease pruning

After the Release is created, `scripts/prune-prereleases.sh` is run for beta
releases (tolerating no matches and 404s so it can never block host). It
prunes older beta releases and tags by CalVer ordering, regardless of date;
stable releases preserve beta archives because the Homebrew beta formula still
references them.

## npm release (npm-release.yml)

npm publishing deliberately runs **after** the GitHub Release is published so
it repackages the exact binaries from those archives. It resolves the tag
(validating the CalVer regex — recovery dispatches pass the original tag,
e.g. `-f tag=2026.11.29-beta.1`), downloads `claudebar-*.tar.gz` assets,
checks out only the `npm/` templates at the tag, extracts each tarball's
nested binary into `npm-publish/<platform>/claudebar`, and copies `LICENSE` and
`THIRD_PARTY_NOTICES.txt` from the archive when the tagged package manifest
lists the notices file (so retries of older releases stay byte-identical). It
then runs `node npm/publish.js` against the real registry. `publish.js`:

- publishes the four platform packages (`@micschr0/claudebar-<os>-<arch>`,
  libc deliberately absent from names — pnpm can infer libc from the name when
  the registry omits it) then the `main` wrapper under `latest`/`beta`;
- verifies previously published tarballs by registry integrity before skipping
  them, so retries of an older release keep their original dependencies, and
  aborts on an integrity mismatch;
- falls back to an `archive-<version>` dist-tag when re-publishing a version
  that is not the channel head, returning an older version without moving the
  channel;
- uses a 404-tolerant `visible()` loop because npm can answer 404 for seconds
  after a publish it accepted.

Before publish it runs a host-platform smoke test mirroring a real install:
the wrapper's `bin/claudebar.js` resolves the platform package's binary via
`require.resolve` and `spawnSync`s it with inherited stdio; `--version` must
print `claudebar <tag>`.

## verify-install.yml — the clean-HOME e2e

Triggered by `release: published`, this workflow runs the real `install.sh`
against the live release assets. Its design catches what unit tests cannot:

- **Clean HOME:** `HOME` is a fresh temp dir, so a pre-existing install cannot
  mask a broken download.
- **cargo stripped from PATH:** `.cargo/bin` (and `/opt/rustup/bin`) is removed
  from PATH and the step asserts `command -v cargo` fails. This forces the
  **Tier 1 prebuilt download path** — without it, a silently broken prebuilt
  download would fall through to the Tier 2 `cargo build` source fallback and
  the e2e would pass anyway.
- **Piped stdin execution** (`cat install.sh | bash`): matches the documented
  `curl | bash` usage and catches `unbound variable` bugs that only surface
  when `BASH_SOURCE` is unset.
- It installs twice (pip+file), verifies `--version` equals the release
  version, and on a matching arch runs `echo '{}' | claudebar render`.
- The matrix covers both Linux musl targets (on GNU runner images; the
  aarch64 job sets `CLAUDEBAR_SKIP_SETUP` and only proves download/verify/
  extract, since the binary cannot execute without emulation) and
  macOS Intel/ARM via `macos-15-intel` / `macos-15`. The unit-test half of
  this contract lives in `tests/install.bats` (sources install.sh and stubs
  `check_dependencies`/`detect_*`/`install_prebuilt`).

The installer itself resolves asset names by regex against the release JSON
rather than hand-building filenames, rejects downloads not hosted on
github.com, verifies the SHA256 entry before extraction (both sum formats),
and treats GitHub artifact-attestation verification (`--signer-workflow`
scoped to release.yml) as non-fatal defense-in-depth: it runs only when `gh`
is installed, supports `gh attestation`, and is authenticated, warns on
failure, and skips otherwise. `verify-install.yml` therefore asserts
installation and rendering success, not provenance; direct provenance
verification is described in `SECURITY.md`. A pinned `CLAUDEBAR_VERSION`
disables the source fallback — a pinned install must not silently build a
different checkout's version.

## Security posture

The workflows follow deny-by-default permissions: top-level `permissions: {}`
with per-job grants, every action pinned to a commit SHA with a `# vX.Y.Z`
comment, `step-security/harden-runner` egress auditing on the app-token
workflows, and zizmor (pedantic persona with online audits, config in
zizmor.yml) on push/PR. Notable specifics:

- **GitHub App tokens, never GITHUB_TOKEN, for side effects that must trigger
  events.** A tag created with GITHUB_TOKEN does not trigger other workflows
  (GitHub loop prevention), so release-prep's `tag` job and release.yml's
  Release creation use `actions/create-github-app-token` with the
  `RENOVATE_APP_ID` app (contents/pull-request write). Without this, no tag →
  no `release.yml`, and a GITHUB_TOKEN release would never fire
  verify-install.yml's `release: published`. The Homebrew publish uses a
  second app (`HOMEBREW_TAP_APP_ID`) scoped to the tap repo.
- **zizmor suppressions live in zizmor.yml, not inline.** release.yml's
  `template-injection` (matrix-driven `run:` lines owned by dist),
  `unpinned-images`, and `artipacked` are documented as unfixable without
  upstream dist changes; `use-trusted-publishing` for npm is accepted
  deliberately (platform packages do not use OIDC trusted publishing).
- **Renovate does not push GitHub Actions bumps automatically.** The
  `github-actions` group requires a 3-day minimum release age and manual
  merge — workflow files get secret access on CI run. Cargo updates
  automerge only for non-major versions of already-present, post-1.0
  dependencies, and `pin` updates are disabled (Cargo.lock is the
  reproducibility mechanism).
- **cargo audit runs on the dependency tree; `cargo auditable` embeds
  dependency info in release binaries** so `rust-audit-info` can audit them
  post-release (part of the pre-release checklist in
  `tests/STABLE-RELEASE-TESTPLAN.md`). The same job installs the pinned Rust
  toolchain and verifies the generated third-party notices and font licenses.
- **gitleaks never receives the config through a `with:` input**: the workflow
  passes `GITLEAKS_CONFIG: .gitleaks.toml` in the step environment, while
  `.gitleaks.toml` extends the default ruleset.

## Failure semantics worth knowing

- **Tag mismatch** (tag ≠ Cargo.toml version) fails the release at plan time —
  RELEASING.md calls out that the version model inverted and a mismatched tag
  errors.
- **release-prep is concurrency-safe:** `cancel-in-progress: false` on a
  per-ref group, and the tag job is idempotent.
- **Recovery is tag-based:** rerunning a failed npm publish must dispatch
  `npm-release.yml` from a ref containing the fix with the failed release's
  tag — rerunning the old Actions run uses its original revision and misses
  the fix.
- **Prerelease publishes may skip harmlessly:** `announce` and Homebrew
  jobs use `always()`-guarded `if:` conditions so a skipped prerelease branch
  or transient brew tap flake cannot block the rest of the pipeline; the
  provenance attestation step is `continue-on-error` by design.
- **Dry-run release validation replaces throwaway tags:** dispatch
  `release.yml` with `dry_run=true` from the release branch or candidate ref
  (a non-version-shaped ref uses `Cargo.toml`'s version as the tag); dispatches
  use a separate concurrency group (`release-<ref>-dry-run`) so they cannot
  cancel a running real release. Inspect the four archives, checksums, and
  version, then verify published artifacts with `verify-install.yml`. Never push
  a throwaway CalVer tag, because any tag can publish public Homebrew/npm
  channels that deleting it cannot roll back. Local pre-flight uses `dist plan`
  and `dist generate --check`.
