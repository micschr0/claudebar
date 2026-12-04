# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow CalVer (`YYYY.M.PATCH`) with optional `-beta.N` pre-release suffixes;
see `RELEASING.md` for the release ritual.

<!-- next-release -->

## [2026.12.4](https://github.com/micschr0/claudebar/compare/2026.8.27...2026.12.4)

### Added
- Dots bar style + update-notice segment (#119)

### Fixed
- Align stable update checks with installer (#193)
- Authenticate github api call in verify-install (#118)
- Complete stable changelog rollup, dedup guard, install block (#144)
- Correct pinned action version comments (#196)
- Create private TOML config files (#200)
- Create private settings files (#201)
- Detect fonts in nested directories (#206)
- Finish audit follow-ups (#182)
- Handle quoted paths and editor arguments safely (#171)
- Harden input and preserve terminal context (#175)
- Hide Homebrew rustup in installer tests (#218)
- Keep previews read-only and preserve hook data (#227)
- Pass beta channel to installer shell (#165)
- Prepare package channels for stable release (#234)
- Preserve context token counts (#225)
- Preserve newer betas and verify exact releases (#173)
- Preserve stable cache on endpoint failure (#202)
- Prevent configuration data loss (#170)
- Propagate binary installation failures (#172)
- Protect settings and show exhausted weekly limits (#191)
- Protect settings during updates (#228)
- Publish npm betas under beta dist-tag (#166)
- Resume interrupted package releases (#226)
- Stabilize estimates and isolate reset windows (#174)
- Trust generated Homebrew formula before validation (#184)
- Update OpenWiki action pin (#192)
- Update ansi-to-tui to v9 (#216)
- Use supported macOS ARM runner (#208)

### Changed
- Coerce numbers via serde_json::Value
- Generate theme and style registries from one list
- Measure width with unicode-width
- Remove dead flat-list model, test key dispatch
- Share duration, path and ansi-strip helpers
- Store the mark in one file

### Documentation
- Add code wiki (#117)
- Link openwiki from readme footer (#138)
- Link openwiki from readme footer (#146)
- Update OpenWiki (#122)
- Warn about status line replacement (#198)

### Testing
- Byte-exact render matrix regression net
- Reject panics and isolate update failures (#176)
- Tui full-frame goldens, cli setup/edit coverage (#145)

### CI
- Drop unused coverage HTML, add job timeouts (#143)
- Lint scripts with ruff (#124)
- Own the Install section of the release body (#151)
- Run Rust checks on every pull request (#217)
- Skip Rust jobs for documentation-only PRs (#219)

## [2026.12.1-beta.1](https://github.com/micschr0/claudebar/compare/2026.11.29-beta.1...2026.12.1-beta.1)

### Fixed
- Keep previews read-only and preserve hook data (#227)
- Protect settings during updates (#228)
- Resume interrupted package releases (#226)

## [2026.11.29-beta.1](https://github.com/micschr0/claudebar/compare/2026.11.22-beta.2...2026.11.29-beta.1)

### Fixed
- Hide Homebrew rustup in installer tests (#218)
- Preserve context token counts (#225)
- Update ansi-to-tui to v9 (#216)

## [2026.11.22-beta.2](https://github.com/micschr0/claudebar/compare/2026.10.29-beta.2...2026.11.22-beta.2)

### Fixed
- Use supported macOS ARM runner (#208)
- Align stable update checks with installer (#193)
- Correct pinned action version comments (#196)
- Create private TOML config files (#200)
- Create private settings files (#201)
- Detect fonts in nested directories (#206)
- Preserve stable cache on endpoint failure (#202)
- Protect settings and show exhausted weekly limits (#191)
- Update OpenWiki action pin (#192)

### Documentation
- Warn about status line replacement (#198)

## [2026.11.22-beta.1](https://github.com/micschr0/claudebar/compare/2026.10.29-beta.2...2026.11.22-beta.1)

### Fixed
- Align stable update checks with installer (#193)
- Correct pinned action version comments (#196)
- Create private TOML config files (#200)
- Create private settings files (#201)
- Detect fonts in nested directories (#206)
- Preserve stable cache on endpoint failure (#202)
- Protect settings and show exhausted weekly limits (#191)
- Update OpenWiki action pin (#192)

### Documentation
- Warn about status line replacement (#198)

## [2026.10.29-beta.2](https://github.com/micschr0/claudebar/compare/2026.10.29-beta.1...2026.10.29-beta.2)

### Fixed
- Trust generated Homebrew formula before validation (#184)

## [2026.10.29-beta.1](https://github.com/micschr0/claudebar/compare/2026.10.25-beta.1...2026.10.29-beta.1)

### Fixed
- Finish audit follow-ups (#182)

## [2026.10.25-beta.1](https://github.com/micschr0/claudebar/compare/2026.10.24-beta.1...2026.10.25-beta.1)

### Fixed
- Handle quoted paths and editor arguments safely (#171)
- Harden input and preserve terminal context (#175)
- Preserve newer betas and verify exact releases (#173)
- Prevent configuration data loss (#170)
- Propagate binary installation failures (#172)
- Stabilize estimates and isolate reset windows (#174)

### Testing
- Reject panics and isolate update failures (#176)

## Unreleased

### Changed
- Show update notices automatically at the end of the statusline; legacy `update-notice` entries remain readable and are removed when saving in the configurator
- Pass update state explicitly to `render_with`, keeping render and TUI snapshots independent of the local update cache

### Fixed
- Saturate token totals, remove host control characters, detect terminal width correctly, and keep float clocks in local time.
- Preserve burn-estimate precision and ignore samples from previous reset windows.
- Preserve newer prereleases during cleanup and verify the exact requested release without silently building another version; report pinned-install failures without promising a source fallback.
- Propagate installer file-operation failures instead of reporting successful installation.
- Quote custom status-line paths, support editor arguments, and keep malformed `setup --print` read-only.
- Isolate setup regression tests from user configuration and render side effects.
- Save config atomically, preserve permissions and symlinks, and retain unsaved TUI changes after errors or resets.
- Keep TUI reorder targets and cursor positions correct when loading legacy `update-notice` entries
- Keep `setup --print` write-free for malformed and already-configured settings
- Use exclusive atomic staging files and preserve config permissions under a stricter umask.

### Testing
- Reject CLI panics and isolate update checks from the network and real user configuration.

## [2026.10.24-beta.1](https://github.com/micschr0/claudebar/compare/2026.9.9-beta.1...2026.10.24-beta.1)

### Fixed
- Pass `CLAUDEBAR_CHANNEL=beta` to the installer shell, not `curl`, so beta installs no longer silently fall back to stable (#165)
- Publish npm beta releases under the `beta` distribution tag, keeping the stable `latest` channel unchanged (#166)

### Changed
- Update `serde_json` to 1.0.154, `toml` to 1.1.8, and refresh the dependency lockfile (#156, #163, #164)

### CI
- Own the Install section of the release body (#151)
- Update workflow dependencies and move release, install verification, and npm jobs to Ubuntu 26.04 (#159, #161)

## [2026.9.9-beta.1](https://github.com/micschr0/claudebar/compare/2026.8.27...2026.9.9-beta.1)

### Added
- Dots bar style + update-notice segment (#119)

### Fixed
- Authenticate github api call in verify-install (#118)
- Complete stable changelog rollup, dedup guard, install block (#144)

### Changed
- Coerce numbers via serde_json::Value
- Generate theme and style registries from one list
- Measure width with unicode-width
- Remove dead flat-list model, test key dispatch
- Share duration, path and ansi-strip helpers
- Store the mark in one file

### Documentation
- Add code wiki (#117)
- Link openwiki from readme footer (#138)
- Link openwiki from readme footer (#146)
- Update OpenWiki (#122)

### Testing
- Byte-exact render matrix regression net
- Tui full-frame goldens, cli setup/edit coverage (#145)

### CI
- Drop unused coverage HTML, add job timeouts (#143)
- Lint scripts with ruff (#124)

## [2026.8.27](https://github.com/micschr0/claudebar/compare/2026.7.21...2026.8.27)

### Added
- Add manual release check command (#96)
- Publish claudebar via npm platform packages (#97)

### Fixed
- Changelog since last stable tag (#113)
- Correct permission input name (#65)
- Grant statuses permission (#77)
- Grant workflows permission, fix dead lockfile schedule (#76)
- Hide style-list glyphs for styles with icons off (#109)
- Move CLAUDEBAR_CHANNEL to bash side of pipe (#111)
- Strip cargo-dist target prefix on extract (#105)
- Strip cargo-dist target prefix when extracting release assets (#100)

### Documentation
- Add mise install method and per-method verification info (#63)
- Dedup beta block, unchain setup, copyedit (#108)
- Release 2026.7.21 in changelog (#58)

### CI
- Automate CalVer release prep (#84)
- Drop GIT_AUTHOR/COMMITTER overrides so app identity is … (#68)
- Drop renovate gitAuthor override so auto-rebase works (#61)
- Drop top-level schedule (#67)
- Enable GHA automerge, drop stale gitAuthor/configMigration (#62)
- Repin Swatinem/rust-cache to v2.9.2 to fix zizmor (#74)

## [2026.8.26-beta.1](https://github.com/micschr0/claudebar/compare/2026.8.24-beta.1...2026.8.26-beta.1)

### Fixed
- Hide style-list glyphs for styles with icons off (#109)
- Strip cargo-dist target prefix on extract (#105)
- Strip cargo-dist target prefix when extracting release assets (#100)

### Documentation
- Dedup beta block, unchain setup, copyedit (#108)

## [2026.8.24-beta.1](https://github.com/micschr0/claudebar/compare/2026.8.15-beta.1...2026.8.24-beta.1)

### Added
- Add manual release check command (#96)
- Publish claudebar via npm platform packages (#97)

## [2026.8.15-beta.1](https://github.com/micschr0/claudebar/compare/2026.7.21...2026.8.15-beta.1)

### Fixed
- Correct permission input name (#65)
- Grant statuses permission (#77)
- Grant workflows permission, fix dead lockfile schedule (#76)

### Documentation
- Add mise install method and per-method verification info (#63)
- Release 2026.7.21 in changelog (#58)

### CI
- Automate CalVer release prep (#84)
- Drop GIT_AUTHOR/COMMITTER overrides so app identity is … (#68)
- Drop renovate gitAuthor override so auto-rebase works (#61)
- Drop top-level schedule (#67)
- Enable GHA automerge, drop stale gitAuthor/configMigration (#62)
- Repin Swatinem/rust-cache to v2.9.2 to fix zizmor (#74)

## [2026.7.21]

### Added
- Ship Homebrew prereleases to a versioned `@beta` formula: `brew install micschr0/tap/claudebar@beta` for beta users; the plain `claudebar` formula keeps tracking the latest stable, so `brew upgrade` cannot silently bump stable users onto a prerelease
- Document the `claudebar@beta` install path and the `brew uninstall && brew install` switch-back command in the README

### Changed
- Harden the custom Homebrew publish job in `release.yml`: `set -euo pipefail`, input-assertion of the dist artifact, a verified `class Claudebar` → `class ClaudebarATBeta` rename via `re.subn` substitution counting, and an informational `brew audit --new` step for formula-class / filename drift visibility
- Enable `mold` linker for x86_64-unknown-linux-musl release builds to cut link time

### CI
- Centralize zizmor suppressions in `zizmor.yml`; inline ignores for known false positives in the homebrew app-token workflow
- SHA-pin the docs deploy `actions/*` suite (`configure-pages`, `upload-pages-artifact`, `deploy-pages`, `settings`)
- Inline the homebrew tap publish into `release.yml` as a dedicated job (drops `homebrew-app-token.yml`) and auto-prune older prereleases after each publish via `gh release delete --cleanup-tag`
- Add `cargo-llvm-cov` + `scttnlsn/covrs` PR coverage reporting on `ubuntu-latest`

## [2026.7.7]

### Added
- `claudebar setup` prints a restart reminder after wiring up `settings.json`, matching the installer
- `install.sh` supports a beta channel (`CLAUDEBAR_CHANNEL=beta`) that installs the latest prerelease for testing before a stable release

### Fixed
- `install.sh`: add `--force` to `setup` call so an existing `statusLine` in `settings.json` doesn't abort the install script before `link_onto_path` and the success message
- `install.sh`: resolve cargo-dist archive nesting so the inner-directory layout extracts correctly
- `install.sh`: guard `main()` against unbound `BASH_SOURCE` when piped through `curl | bash`
- `verify-install.yml`: exercise piped-stdin execution alongside sourced execution to catch regressions
- Add a GitHub App token to `release.yml` so the release publish cascades to the Homebrew workflow
- Replace the Renovate PAT with a short-lived GitHub App token; scope its permissions and add `persist-credentials: false` to checkout steps
- `zizmor`: add artipacked ignore for the auto-generated `release.yml`

### Changed
- Update `time` to 0.3.53 and `clap_complete` to 4.6.7

### Docs
- Move the release-verification guide out of the README into `SECURITY.md`; note that Homebrew installs are not covered by attestation verification
- Streamline the README install section; add provenance and downloads badges

### Security
- Replaced long-lived Renovate PAT with a 1-hour GitHub App installation token
- Added `persist-credentials: false` to all `actions/checkout` steps

## [2026.7.5]

### Fixed
- Swap duration glyph to stopwatch in the powerline style
- Remove duplicate Nerd Font tip in `install.sh`
- Join the rate-limits segment's 5h and weekly windows with a dim-colored gap glyph; consolidate the bar-to-percent gap into `SegmentWriter::bar_pct()`

### Tests
- Add bats test suite for `statusline-command.sh` and `install.sh`; replace the smoke job in CI
- Exercise the weekly-window gap glyph in the golden-snapshot suite and live TUI preview by crossing the `weekly_show_at` threshold

### Security
- Attest release artifacts with GitHub build provenance (`actions/attest-build-provenance`); `install.sh` verifies it non-fatally via `gh attestation verify` after the SHA256 gate (#27, closes #19)
- Add `SECURITY.md` (supported versions, private vulnerability reporting) and document `gh attestation verify` in the README

### CI
- Switch GitHub Pages from workflow-based to branch-based deployment (main + /docs)
- Harden all workflows: pin every action to a commit SHA, pass zizmor, and scope job permissions
- Install `cargo-dist` as a prebuilt binary and unify all `checkout` actions to v7 (#28, closes #26)

## [2026.7.3]

### Added
- Add `claudebar setup` to wire `statusLine` into `settings.json` with a `--binary-path` override
- Add `claudebar doctor` to check `statusLine` wiring and cross-reference `setup`
- Print a live preview after `setup` succeeds

### Fixed
- Share Nerd Font bootstrap logic between `init` and `edit`

## [2026.7.2]

### Added
- Expand to 14 segments, TUI overhaul, promo assets, README rewrite (#18)
- Add Homebrew tap installer via `cargo-dist`
- Build dist binaries with `cargo-auditable`
- Fall back to the unicode style in `init` when no Nerd Font is available
- Serve the promo page via GitHub Pages from `docs/`
- Add `dist generate --check` guard to the release workflow

### Changed
- Replace `release.yml` with a `cargo-dist`-generated workflow
- Apply Strunk's *Elements of Style* to all prose
- Reword the features heading to "Your session, in one line."

### Fixed
- Move Homebrew publish to a custom dist job
- Use a GitHub App token for the homebrew-tap push
- Drop the deprecated `x86_64-apple-darwin` macOS-13 pin
- Define `[profile.dist]` for `cargo-dist`
- Point `install.sh` at the correct dist artifact names
- Drop duplicate hero heading; link the promo site from the README

### Docs
- Add a Homebrew cask hint for the Nerd Font on macOS
- Add `RELEASING.md` — inverted version model and smoke-tag ritual
- Re-render the demo video and sync it to GitHub Pages

## [2026.6.24] / [v0.2.0]

### Added
- Public-ready claudebar: TUI, installer, docs, demos, and branding (initial public release)
- Promo video via the hve-spielberg pipeline
- Product social preview card (logo wordmark + live statusline)

### Changed
- Trim README — drop What-you-see, key bindings, and theme/style lists (moved to the promo page)
- Upgrade to Rust edition 2024
- Buffer-writing render path — allocation-free bar, path, and count parsing for lower per-render overhead

### Fixed
- Guard `make_bar` against `u32` underflow when width is 0
- Strict 2^64 / 2^63 bounds in numeric coercion
- Lift low-contrast theme color slots; refresh README hero and screenshots
- Bump `crossterm` to 0.29, `toml` to 1.0/0.9, `thiserror` to v2, `ratatui`/`ansi-to-tui` to 0.30/v8

### CI
- Add a self-hosted Renovate workflow for dependency updates
- Run shellcheck directly, drop the abandoned ludeeus action

## [2026.6.20]

Initial development history: dev-context segment, `migrate` subcommand, 10 additional themes, CI badge, `--no-default-features` CI coverage, and the three-tier `install.sh` fallback rewrite.
