# Stable release test catalog

Use this catalog for the exact release candidate, not an older local build.
Record the version, commit, artifact digest, platform, date, and result for
each run. A failed required check blocks release until it is fixed or its risk
is explicitly accepted. Never run setup tests against a real user's settings.

## Before release

- [ ] **Candidate and CI:** The release commit is identified; Rust tests with
  and without TUI, formatting, Clippy, release builds, and security checks
  pass for that commit. Investigate cancelled jobs rather than treating them as
  passes. Review changes since the previous stable release.
- [ ] **Artifact identity:** Download the candidate for each supported target:
  Linux x86_64/ARM64 and macOS Intel/Apple Silicon. For the dry run, check the
  Actions artifact digest and archive SHA256. After publication, also verify
  the archive's provenance against this repository's `release.yml` before
  executing it.
- [ ] **Embedded dependencies:** Run `rust-audit-info` on the executable in
  each of the four candidate archives. Require decodable JSON with the
  candidate's `claudebar` root version and its dependencies. Check the CI
  artifacts before merging and the published archives after release.
- [ ] **CLI and render:** On each available native platform, check `--version`,
  `--help`, `list --list-segments`, and `smoke`. Render a known JSON fixture and
  check the expected model and context values, including the default command
  without `render`. Empty or malformed input must not panic. Unknown segments
  should produce a warning.
- [ ] **Configuration:** In a temporary `HOME` and `XDG_CONFIG_HOME`, confirm
  `init --print` writes nothing, `init` creates a private config, and a second
  `init` does not overwrite it. Invalid TOML must not be rewritten by `sync` or
  the configurator. Exercise themes, ASCII and Powerline styles, and segment
  selection.
- [ ] **Setup safety:** Use an explicit temporary `--settings-path`. Check
  `setup --print` has no side effects; a conflicting `statusLine` is rejected
  without `--force`; forced setup preserves unrelated fields and writes a
  byte-identical backup. Malformed JSON must fail without modifying the
  original. Execute the generated hook with fixture JSON and verify output.
- [ ] **Interactive use:** On a real terminal, open the configurator, change a
  setting, save and reopen it; verify the live preview, quit without saving,
  and check Unicode and narrow-terminal rendering. Test both a Nerd Font and
  ASCII fallback where available.
- [ ] **Upgrade:** In an isolated copy of settings and configuration from the
  previous stable version, upgrade to the candidate. Verify existing settings,
  the status line, and configured segments remain usable. Check `sync` adds
  expected new segments without discarding custom settings.
- [ ] **Channels:** Confirm stable update checks ignore newer beta releases and
  beta checks see them. Verify rendering never waits on the network: a missing or
  stale cache may start a detached `update --check`, while a fresh cache
  suppresses another spawn.
- [ ] **Install paths:** Exercise clean installation and upgrade through the
  supported script, Homebrew, npm/pnpm and mise paths on applicable platforms.
  Until a stable release exists, test the candidate's available beta paths and
  explicitly leave stable-channel publication checks pending.
- [ ] **pnpm Linux/glibc regression:** In a clean Linux/glibc environment,
  install the exact candidate with pnpm 12, run `claudebar --version`, `smoke`
  and render a known fixture. Confirm the selected native package is installed,
  even when the registry's abbreviated metadata omits `libc`. Run
  `node --test npm/platform.test.js npm/publish.test.js` for the template and
  local registry regression. Repeat with npm and, when available, on musl and
  ARM64. Verify the installed executable matches the candidate artifact.
- [ ] **Release notes:** The stable notes include user-visible changes since the
  previous stable, compatibility implications, and working install commands.

## After publication

- [ ] GitHub marks the intended stable version as latest, all four binaries and
  checksums are present, provenance verifies, and the published `--version`
  matches the tag.
- [ ] Homebrew stable, npm `latest`, mise and the default install script resolve
  to the new stable. Their beta channels remain separate. Install or upgrade
  and render a fixture through the published paths. Repeat a fresh global pnpm
  12 install on Linux/glibc from the public registry and compare the installed
  binary to the checksum- and provenance-verified release archive.
- [ ] The existing beta tag and archives remain available, and every platform
  in the Homebrew beta formula still refers to an available archive.
- [ ] Inspect all release jobs, especially npm publishing. If a package is not
  immediately visible, check for a partial publication and use the documented
  recovery workflow; do not assume a successful first publish.

## Historical evidence

Dated verification runs are recorded in
[STABLE-RELEASE-EVIDENCE.md](STABLE-RELEASE-EVIDENCE.md).
