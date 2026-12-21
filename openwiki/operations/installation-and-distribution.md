---
type: operations-doc
title: Install methods and distribution
description: Every way claudebar gets onto a machine — install.sh (curl | bash), Homebrew tap, mise, and the npm/pnpm wrapper plus per-platform packages — and what SHA256 + build-provenance verification each performs, plus the cargo-dist assets they all consume.
tags: [install, distribution, install.sh, homebrew, mise, npm, cargo-dist, sha256, provenance]
verified:
  - by: openwiki/0.10.1
    at: 2026-12-21T12:33:41.919Z
sources:
  - id: openwiki-source-3b8ad14d6e1db1f7ce90ccce
    resource: repo://.github/workflows/npm-release.yml
  - id: openwiki-source-4d1d392666be6dfdd7a91a2e
    resource: repo://.github/workflows/release.yml
  - id: openwiki-source-3d0eac6530e4fcc66810652b
    resource: repo://.github/workflows/verify-install.yml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-03ffc32a0ca502ab67c54b25
    resource: repo://install.sh
  - id: openwiki-source-437cf594f44034a9ca053910
    resource: repo://npm/main/bin/claudebar.js
  - id: openwiki-source-d824c9b668236c5e321e7874
    resource: repo://npm/main/package.json
  - id: openwiki-source-d28aefbbd08a8ede60d70c07
    resource: repo://npm/platform.test.js
  - id: openwiki-source-b815b014a255b6a6de90a37e
    resource: repo://npm/platforms/linux-x64-musl/package.json
  - id: openwiki-source-83da5ba698fd7d45b1b03670
    resource: repo://npm/publish.js
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-3a44815832a872f4778f822b
    resource: repo://SECURITY.md
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-cd66c9379c5d094a08541b0b
    resource: repo://tests/install.bats
generated: { by: "opencode", at: "2026-12-21T12:33:41.919Z" }
---

# Install methods and distribution

claudebar ships as a single native binary produced only by
[cargo-dist](https://opensource.axo.dev/cargo-dist/) (pinned to 0.32.0) in
`release.yml`. Every distribution path — `install.sh`, the Homebrew tap, mise,
and the npm/pnpm packages — ultimately installs one of those same four archive
binaries plus the version's `sha256.sum`. The CI that builds and publishes
these assets is covered in
[CI and release pipeline](releasing.md); this page is about
what a user actually runs and what each path verifies.

## What gets distributed

`[workspace.metadata.dist]` in `Cargo.toml` shapes the artifacts:

- **Four targets** are built and uploaded as `claudebar-<target>.tar.gz`
  (archives are named by target only — the version is **not** in the filename):
  `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`,
  `aarch64-apple-darwin`. The two musl targets are explicitly listed because
  musl is **not** in dist's default suite.
- **`checksum = "sha256"`** produces the unified `sha256.sum` plus per-archive
  `.sha256` files; `unix-archive = ".tar.gz"` keeps the historical release-URL
  contract that `install.sh` relies on (dist's default is `.tar.xz`).
- **`cargo-auditable = true`** embeds dependency metadata in the binaries so
  `cargo audit`'s binary scanning (`rust-audit-info`) can audit them after
  release.
- **`installers = ["homebrew"]`** — dist builds only the Homebrew formula.
  `install.sh` at the repo root is the documented `curl | bash` path and is
  **not** built by dist.
- **`auto-includes = true` plus `include = ["docs/THIRD_PARTY_NOTICES.txt"]`**
  bundles the README, LICENSE, and generated dependency notices into each
  release archive alongside the binary.
- `publish-prereleases = true` lets the same Homebrew job publish beta tags to
  the `-beta` branch; on ARM macOS the build is pinned to `macos-15`.

The release workflow attempts to attach a GitHub artifact attestation to each
`claudebar-*.tar.gz`; generation is best-effort and may be absent if the
attestation service failed. SHA256 checksums remain the mandatory integrity
gate, and provenance can be verified when an attestation is present.

## The install matrix

| Method | Archive SHA256 | Build provenance |
|---|---|---|
| `install.sh` | ✓ fatal on mismatch | ~ needs `gh`, authenticated (best effort) |
| Homebrew (`micschr0/tap`) | ✓ (formula checksum) | ✗ |
| mise (`github:micschr0/claudebar`) | ✓ | ✓ automatic |
| npm / pnpm (`@micschr0/claudebar`) | — (npm registry integrity) | ✗ |

`✓` verified, `~` conditional, `✗` not checked.

Homebrew is limited to the formula's hash check, and npm/pnpm rely on npm
registry integrity for the published tarballs rather than checking the release
archive hash. A matching hash on its own does **not** prove the build's origin.
Only `install.sh` (when `gh` is installed and authenticated, best effort) and
mise verify provenance, i.e. that the binary was built by this repo's
`release.yml` and not just any workflow in the repo.

## install.sh — the documented curl | bash path

`install.sh` is a Bash script ([shellchecked in CI]) runnable as
`curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | bash`.
Its mechanics:

- **Destination:** installs the binary to `BIN_DEST="$HOME/.claude/claudebar"`
  and then links it onto `PATH` — into the first writable dir on `PATH` among
  `/usr/local/bin`, `$HOME/.local/bin`, `$HOME/bin`, else `$HOME/.local/bin`.
  `link_onto_path` skips if `claudebar` already resolves (so it never shadows a
  Homebrew install). Each link it creates is recorded as an absolute path in
  `LINK_STATE="$HOME/.claude/.claudebar-installed-links"` (deduplicated by
  `record_installed_link`) so uninstall can distinguish installer-created links
  from manual ones.
- **Channel/version selection:** `RELEASE_CHANNEL` defaults to `stable`
  (hits `/releases/latest`); `beta` hits the `/releases` list and takes the
  newest object (which includes prereleases). `CLAUDEBAR_VERSION` pins an exact
  tag and must match `^[0-9]{4}\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$` (a CalVer
  match without leading zeros); a pinned install **disables** the source
  fallback. `configure_release` reads and validates these variables, and `main`
  calls it only after handling `--uninstall`, so invalid values cannot block an
  uninstall. The env var must sit on the bash side of the pipe —
  `CLAUDEBAR_CHANNEL=beta curl … | bash` never reaches bash.
- **API rate limiting:** `api_get` sends `Authorization: Bearer $GH_TOKEN` when
  present, because GitHub's 60/hour unauthenticated limit is exhausted by
  shared CI egress and the release lookup would 403. All downloads go through a
  `curl --proto '=https' --tlsv1.2` wrapper so a redirect or MITM cannot
  downgrade the connection.
- **Download path (Tier 1):** resolves asset URLs by **regex against the
  release JSON** (`^claudebar-${target}\.tar\.gz$` and
  `^(SHA256SUMS\.txt|sha256\.sum)$`) rather than hand-building filenames —
  the naming scheme is owned by cargo-dist and has changed before.
  `require_github_host` rejects any URL not on `https://github.com/*`.
- **SHA256 (mandatory):** `verify_checksum` reads the expected hash for the
  archive from `sha256.sum` (accepting both `"hash  name"` and `"hash *name"`
  formats) and aborts fatally on a mismatch. This is the integrity gate.
- **Provenance (informative, may skip):** `verify_attestation` runs only when
  `gh` is installed, supports `gh attestation`, **and** is authenticated; it
  verifies with `--repo micschr0/claudebar --signer-workflow
  micschr0/claudebar/.github/workflows/release.yml`. Scoping to
  `--signer-workflow` (not just `--repo`) proves `release.yml` signed it. A
  failed provenance check only warns — SHA256 remains fatal, so unauthenticated
  `gh` counts as skipped, never failed.
- **Archive hygiene:** `archive_has_unsafe_paths` rejects archives containing
  `..` or absolute paths before extraction; `extract_archive` uses
  `tar --no-same-owner --strip-components=1` (and the plain `tar -tf` probe
  sidesteps a gVisor ENOSYS on `tar -tf` on some runners).
- **Third-party notices:** both install paths stage
  `${BIN_DEST}-THIRD_PARTY_NOTICES.txt` before replacing the binary. The
  installer refuses a destination that is a symlink or non-regular file, moves
  an existing regular notices file aside, restores it if the binary or notices
  step fails, and removes the backup on success. Archives that predate the
  notices file remove any stale notices copy instead of pairing old texts with
  a new binary.
- **Source fallback (Tier 2):** if no prebuilt binary exists for the platform
  (e.g. an unsupported arch) and no pinned `CLAUDEBAR_VERSION` was requested,
  it falls back to `cargo build --locked --release` from a detected local
  checkout and installs the binary plus `docs/THIRD_PARTY_NOTICES.txt`.
- **Post-install setup:** unless `CLAUDEBAR_SKIP_SETUP` is set, it runs
  `$BIN_DEST setup --yes --force --binary-path "$BIN_DEST"` — the script
  **automatically** writes a `statusLine` into Claude Code's settings without
  asking and replaces a different existing `statusLine`
  (backing the settings file up first). Setting `CLAUDEBAR_SKIP_SETUP=1` (as the
  README documents) is the way to defer this. It finishes with a Nerd Font check that only warns (and points to
  the `ascii` style when no font is found).

- **Fallback ordering** (see `main`): prebuilt download for the detected
  target, else source build (only when no version was pinned), else exit 1 with
  help to install Rust / wait for a prebuilt release.

The same script supports `--uninstall`: `main` dispatches it before
`configure_release`, dependency checks, or downloads. `uninstall_claudebar`
removes `$BIN_DEST` and the third-party notices file, removes only symlinks
listed in `LINK_STATE` that still point at `$BIN_DEST`, and deletes the state
file. A standard-path symlink pointing at `$BIN_DEST` that was not recorded
(manual or legacy) is left in place and reported for manual removal.
`tests/install.bats` covers recorded versus manual same-target links, record
deduplication, the link/uninstall roundtrip, and `--uninstall` with invalid
release variables.

`verify-install.yml` (in CI) exercises the real script end-to-end in a clean
`HOME` with `cargo` stripped from `PATH` so a silently broken prebuilt cannot
slip through to the source fallback; the unit-test half lives in
`tests/install.bats`.

## Homebrew

dist generates `Formula/claudebar.rb` (stable) and `Formula/claudebar-beta.rb`
(prerelease), published to the `micschr0/homebrew-tap` by `release.yml`. The
formula carries the artifact's SHA256, so a `brew install`/`brew upgrade`
integrity check is limited to that hash; Homebrew's
`HOMEBREW_VERIFY_ATTESTATIONS` only covers `homebrew/core` bottles, not
third-party taps. The workflow load-tests the generated formula through
`brew info` in a temp tap with `brew trust --formula` so a malformed formula
fails at publish time.

```bash
brew install micschr0/tap/claudebar          # stable
brew install micschr0/tap/claudebar-beta     # prerelease channel
```

`micschr0/tap/claudebar` always tracks stable; `claudebar-beta` follows the
latest prerelease. Stable and beta are published in separate commits so
`brew upgrade` never bounces stable users onto the beta channel. To return to
stable: `brew uninstall micschr0/tap/claudebar-beta && brew install
micschr0/tap/claudebar`.

## mise

```bash
mise use -g github:micschr0/claudebar
```

mise fetches the same release assets and verifies **both** SHA256 and the
GitHub artifact-attestation provenance automatically — it is the only path
(alongside `install.sh` with authenticated `gh`) that checks provenance.

## npm / pnpm

npm publishing repackages the binaries from the already-built GitHub Release
archives, so the npm tarballs ship the same bytes `release.yml` produced. The
npm packaging job downloads those archives over HTTPS but does not re-verify
`sha256.sum` or their attestations; npm registry integrity covers the published
package tarballs instead. The packages carry **no npm registry provenance**
statement: that would attest the repackaging workflow rather than the build.

```bash
pnpm add -g @micschr0/claudebar       # or npm i -g @micschr0/claudebar
```

There are five packages, all versioned to mirror the git tag:

- `@micschr0/claudebar` — the `main` wrapper. Its `bin/claudebar.js` maps
  `process.platform + '-' + process.arch` to the matching platform
  optionalDependency, resolves the platform package via
  `require.resolve(…'/package.json')`, and `spawnSync`s its `claudebar` binary
  with inherited stdio. Unsupported platforms exit with a reinstall hint.
- Four per-platform optionalDependency packages declare `os`/`cpu` so npm
  installs only the matching one: `darwin-x64`, `darwin-arm64`,
  `linux-x64`, `linux-arm64`. Each bundles one native binary and the notices
  file (`files: ["claudebar", "THIRD_PARTY_NOTICES.txt"]`); the main wrapper
  also ships `THIRD_PARTY_NOTICES.txt`. `npm-release.yml` copies `LICENSE` and
  `THIRD_PARTY_NOTICES.txt` from the release archive only when the tagged
  package manifest lists the notices file, keeping retries of older releases
  byte-identical; `npm/platform.test.js` asserts all five packages include it.
  The Linux packages keep **libc out of the package name** — pnpm can infer a libc
  requirement from the name when the registry omits the field, and the static
  musl binaries run on both glibc and musl.

`@latest` stays on stable releases; install `@micschr0/claudebar@beta` for
prereleases. `npm/publish.js` is the publish driver: it packs each tarball,
computes a `sha512` integrity, verifies any already-published tarball by
registry integrity before skipping it (aborting on mismatch), falls back to an
`archive-<version>` dist-tag when re-publishing a non-head version, and uses a
404-tolerant retry because npm can answer 404 for seconds after an accepted
publish. Documentation for resuming an interrupted npm release lives in
[RELEASING.md] and [CI and release pipeline](releasing.md).

## Package-manager installs still need setup

The script install runs `setup --yes --force` automatically. Homebrew / npm /
mise installs give you only the binary — you then wire it into Claude Code
separately with `claudebar setup`. Setup shows a diff of the `statusLine`
change and asks for confirmation, backs up the settings file, refuses to update
a file with hard links, requires `--force` to replace a different
`statusLine`, and writes the settings atomically.

## Updates and uninstall

Updates are **never automatic.** `claudebar update` compares the installed
version against GitHub's latest **stable** release (matching `install.sh`; pass
`--channel beta` for prereleases) and only prints an `↑ VERSION` statusline
notice — the render path never blocks on the network and a detached background
check runs at most once every 24 hours against a local cache. Exit codes: `0`
up to date, `1` check failed, `2` update available.

Uninstall differs by method:

```bash
brew uninstall claudebar                            # Homebrew
mise unuse -g github:micschr0/claudebar             # mise
pnpm remove -g @micschr0/claudebar                  # npm / pnpm
```

For a script install, run `bash install.sh --uninstall` (or pipe the script to
`bash -s -- --uninstall`); it removes the binary, notices, and only the PATH
symlinks recorded as created by the installer. Manual or legacy links are left
in place and reported, even when they target the installed binary.

Then remove the `statusLine` entry from `~/.claude/settings.json`, and the
config directory (`$XDG_CONFIG_HOME/claudebar`, default
`~/.config/claudebar`) if desired.

[shellchecked in CI]: releasing.md
[RELEASING.md]: ../../RELEASING.md
