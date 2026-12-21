# Stable release evidence

Historical verification records for past release candidates. These are dated
snapshots, not current blockers or instructions; use
[the stable release test catalog](STABLE-RELEASE-TESTPLAN.md) for the active
checklist.

## Evidence from 2026-12-03

- Candidate: `2026.12.1-beta.1`, commit
  `9edd768337c2ad5606e750947c46aea17547c46c`.
- Linux x86_64 musl archive SHA256:
  `2ab442073cd65b202775479e7e1b644c46edd00ac25ce11babc6cfee29ff6533`.
  The GitHub release digest matched and the archive's provenance verified
  against `micschr0/claudebar/.github/workflows/release.yml`.
- **18 binary smoke checks passed on Linux x86_64:** version, help, built-in
  smoke fixture, segment list, explicit/default render, malformed input, unknown
  segment warning, read-only init preview, private config creation, overwrite
  protection, conflicting setup preview and write, forced setup with exact
  backup and preserved fields, generated hook execution, malformed settings,
  malformed TOML on sync, and Bash completions.
- Candidate release builds succeeded for all four targets. Its Rust CI run
  contained a cancelled Apple Silicon job. The later `main` commit
  `2f565b2a700d381eb4767b395831e9e413552c05`, which changes `Cargo.lock`,
  passed Rust and security CI; it is not the binary tested above.
- The candidate's npm publication initially failed because a published package
  was not yet visible; a later manually dispatched workflow succeeded.
- All four archives matched their GitHub release SHA256 and verified against
  the release workflow's provenance.
- **TUI passed on Linux x86_64 in a pseudoterminal:** changed a style, observed
  preview output, saved and reopened it, discarded an unsaved change, exited a
  30x8 terminal, and rejected malformed TOML without rewriting it. Visual font
  quality was not assessed.
- **Upgrade passed on Linux x86_64:** verified the `2026.8.27` stable binary's
  checksum and provenance, created a configuration and hook, replaced the binary
  with the beta, and confirmed the existing hook still renders model and context.
  `sync` added segments while preserving the checked theme, style, thresholds
  and existing segments. This used synthetic settings, not a user's real data.
- **Install paths on Linux x86_64:** the script installed the pinned beta and
  then resolved the beta channel, verifying checksum and provenance. npm
  installed the exact beta, both npm registry signatures verified, and its
  wrapper rendered a fixture. mise installed and executed the beta with GitHub
  attestation verification. Both package-manager binaries matched the verified
  GitHub binary byte-for-byte. The first script attempt failed because the
  isolated `PATH` omitted the required `jq`; it passed once `jq` was present.
- **Blocker — pnpm 12.25.1 on Linux/glibc:** two clean installs of the beta
  reported success but omitted `@micschr0/claudebar-linux-x64-musl`. Running
  the installed wrapper failed with `platform binary missing`. pnpm's debug log
  reports inferred `libc: musl` from the optional package name, even though its
  published manifest has no `libc` field. npm on the same host works. The ARM
  package has the analogous name, but ARM/glibc execution was not tested.
- Update checks from stable reported stable `2026.8.27` as current and found
  `2026.12.1-beta.1` on the beta channel. The Homebrew stable and beta formulas
  point to their respective releases; Homebrew installation was not run locally.
- Existing release CI installed, executed `--version`, and rendered with the
  beta on Intel and Apple Silicon macOS. Its Linux ARM job verified download and
  extraction only, not binary execution. These are previous CI runs, not new
  native tests from this session.
- Still unverified: Linux ARM execution, visual Nerd Font rendering, a full
  native-platform test matrix, Homebrew installation, and stable publication.

## Local `2026.12.4` staging evidence from 2026-12-04

- Source base: `2f565b2a700d381eb4767b395831e9e413552c05`, with the local
  packaging fix and an isolated version bump. This is not a published release
  commit or a GitHub-attested artifact.
- The previous `libc`-array fix failed with pnpm 12.25.1 when the mock registry
  omitted `libc` as the public registry does in its abbreviated packuments.
  The fix uses `@micschr0/claudebar-linux-x64` and
  `@micschr0/claudebar-linux-arm64`: pnpm has no libc suffix to infer, while
  the binaries and their Rust targets are unchanged. The published
  `2026.12.1-beta.1` package is still affected. The corrected metadata and
  publishing suite passed all 12 tests.
- `cargo build --locked --profile dist --target x86_64-unknown-linux-musl`
  produced a static executable with SHA256
  `10b129f512ec72a3abe3c134ba0334faeb74c8e4950bf796a9d3a6a56c3bf4de`.
  With the real x64 binary packaged, pnpm 12.25.1 and npm 11.21.3 on glibc
  2.43 installed the exact `2026.12.4` version from a loopback registry serving
  abbreviated metadata. Both launchers passed `--version`, `smoke`, fixture
  rendering and the installed binary SHA256 check. A separate global pnpm
  install with an isolated `PNPM_HOME` also passed version and smoke checks.
  Other platforms in the staged package set were fixtures and did not execute.
- An isolated setup smoke check rejected replacement without `--force`, then
  confirmed an exact backup, preserved unrelated settings, and executed the
  generated hook. The workflow's package assembly and wrapper smoke also ran
  locally with both historic and corrected package names.
- Public candidate gate: confirm the npm token can publish the two new scoped
  package names, verify GitHub release provenance and the exact installation
  from the public npm registry. The normal stable merge publishes automatically.
