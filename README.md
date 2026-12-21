<div align="center">

<img src="assets/logo.svg" width="240" alt="claudebar">

**A powerline statusline for Claude Code: segments, themes, and a live TUI configurator in a single native binary.**

[![CI](https://img.shields.io/github/actions/workflow/status/micschr0/claudebar/rust.yml?style=flat-square&label=CI)](https://github.com/micschr0/claudebar/actions/workflows/rust.yml) [![Release](https://img.shields.io/github/v/release/micschr0/claudebar?style=flat-square&label=release)](https://github.com/micschr0/claudebar/releases/latest) [![Downloads](https://img.shields.io/github/downloads/micschr0/claudebar/total?style=flat-square&label=downloads)](https://github.com/micschr0/claudebar/releases) [![Security](https://img.shields.io/github/actions/workflow/status/micschr0/claudebar/security.yml?style=flat-square&label=Security)](https://github.com/micschr0/claudebar/actions/workflows/security.yml) [![Provenance: attested](https://img.shields.io/badge/provenance-attested-2ea44f?style=flat-square)](SECURITY.md#verifying-a-release) [![Platform](https://img.shields.io/badge/platform-linux%20%7C%20macos-lightgrey?style=flat-square)](#install) [![Rust 2024](https://img.shields.io/badge/rust-2024-%23CE422B?style=flat-square)](Cargo.toml) [![License: MIT](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

**[Documentation & live demo](https://micschr0.github.io/claudebar/)**

</div>

<img src="screenshots/normal.png" alt="claudebar statusline pinned at the bottom of a Claude Code session">

## Install

> [!NOTE]
> Powerline glyphs need a [Nerd Font](https://www.nerdfonts.com/), or switch to the `ascii` style.
> On macOS: `brew install --cask font-hack-nerd-font` (the font used in the screenshots).

> [!WARNING]
> The install script automatically runs setup without asking and replaces a different
> `statusLine` in Claude Code's settings. It backs up an existing settings file before
> changing it. To skip setup, use `CLAUDEBAR_SKIP_SETUP=1 bash` on the right side of
> the pipe; you can then preview a manual setup with `claudebar setup --print`.

```bash
# verifies SHA256, plus build provenance when gh is available
curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | bash
```

**Homebrew**
```bash
# verifies SHA256
brew install micschr0/tap/claudebar
```

**mise**
```bash
# verifies SHA256 and build provenance automatically
mise use -g github:micschr0/claudebar
```

**pnpm**
```bash
# same per-platform package, installable with any npm-registry package manager
pnpm add -g @micschr0/claudebar
```

For package-manager installs, wire it into Claude Code separately. When a change
can be applied, setup shows a diff and asks for confirmation. It backs up an
existing settings file before writing; a different `statusLine` requires `--force`:

```bash
claudebar setup
```

<details><summary>What each install method verifies</summary>

Native-archive methods check the SHA256 of the downloaded archive; npm/pnpm rely
on npm registry integrity for their published package tarballs. Only some
methods also verify
[build provenance](https://docs.github.com/en/actions/security-guides/using-artifact-attestations-to-establish-provenance-for-builds),
which proves that this repo's `release.yml` built the binary. A matching hash on
its own does not.

| Method | Archive SHA256 | Build provenance |
|---|---|---|
| `install.sh` | ✓ fatal on mismatch | ~ needs `gh`, authenticated (best effort) |
| Homebrew | ✓ | ✗ |
| `mise` | ✓ | ✓ automatic |
| npm / pnpm | — (npm registry integrity) | ✗ |

<sub>✓ verified, ~ conditional, ✗ not checked</sub>

> [!NOTE]
> `release.yml` requests artifact attestations for the release archives, but
> attestation generation is non-fatal: a release can exist without one. The
> npm/pnpm packages are assembled by `npm-release.yml` from those GitHub Release
> archives and repackaged unchanged; that workflow downloads them over HTTPS but
> does not re-verify their `sha256.sum` or attestations. npm registry integrity
> covers the published package tarballs instead, and the package carries no
> [npm registry provenance](https://docs.npmjs.com/generating-provenance-statements/)
> (which would attest the repackaging workflow rather than the build).

`install.sh` treats a checksum mismatch as fatal; a provenance check only warns
when `gh` is unavailable or verification fails. It scopes trust to `release.yml`
via `gh attestation verify --signer-workflow`. To verify a download by hand:

```bash
gh attestation verify claudebar-x86_64-unknown-linux-musl.tar.gz \
  --repo micschr0/claudebar \
  --signer-workflow micschr0/claudebar/.github/workflows/release.yml
```
</details>

<details><summary>Review the script first</summary>

```bash
curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh -o install.sh
claude -p "Audit this script for anything unsafe, then summarize what it does" < install.sh
bash install.sh
```
</details>

<details><summary>Beta channel</summary>

Prereleases (tagged e.g. `2026.7.6-beta.1`) ship to a separate Homebrew formula, so `brew upgrade` keeps stable users on stable:

```bash
brew install micschr0/tap/claudebar-beta
```

Or via the script:

```bash
curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | CLAUDEBAR_CHANNEL=beta bash
```

To install a specific release, set `CLAUDEBAR_VERSION` on the bash side of the pipe (without the leading `v`):

```bash
curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | CLAUDEBAR_VERSION=2026.7.6-beta.1 bash
```

`micschr0/tap/claudebar` always tracks stable; `claudebar-beta` follows the latest prerelease. Back to stable:

```bash
brew uninstall micschr0/tap/claudebar-beta && brew install micschr0/tap/claudebar
```

For npm/pnpm, install `@micschr0/claudebar@beta` for prereleases; `@latest` stays on stable releases.
</details>

## What it looks like

Colors shift as usage crosses **50%** and **80%**:

<img src="screenshots/strip-normal.png" width="860" alt="Normal: calm baseline">

<img src="screenshots/strip-critical.png" width="860" alt="Critical: a rate limit is approaching">

<img src="screenshots/strip-overlimit.png" width="860" alt="Over limit: past the threshold">

All segments. Three are off by default (dev-context, burn, clock):

<img src="screenshots/segment-pills.png" width="860" alt="Every claudebar segment: directory, git, model, context, dev-context, rate limits, lines, cost, burn, duration, clock, update notice">

The optional `burn` segment projects only the five-hour window from recent usage
samples (`5h ⇢ …`); `5h ✓` means no recent increase was measured. At 100% or
more without a usable projection, it shows red `5h exhausted`, even if the reset
time is missing. An exhausted weekly limit overrides this with a red
`7d exhausted`. Weekly usage and reset countdowns remain in `rate-limits`;
burn does not project a weekly ETA.

## Configure

```bash
claudebar config
```

Full-screen TUI: live preview, theme and style pickers, threshold sliders. `?` for keys, `s` saves, `q` quits.

The configurator refuses malformed or unreadable TOML. Saves replace the config
atomically; a failed save keeps your edits open and displays the error.

<img src="screenshots/config-tui.png" width="860" alt="claudebar TUI configurator with live preview, theme picker, and thresholds">

<img src="screenshots/config-tui-style.png" width="860" alt="claudebar TUI style picker with live preview for each style">

Or edit the TOML at `$XDG_CONFIG_HOME/claudebar/config.toml`, which falls back
to `~/.config/claudebar/config.toml` when `XDG_CONFIG_HOME` is unset
(`claudebar edit`):

```toml
theme = "tokyo-night"
style = "powerline"
segments = ["directory", "git", "model", "context", "lines", "rate-limits", "cost", "duration"]

[thresholds]
warn = 50   # bar turns yellow
crit = 80   # bar turns red
```

`claudebar edit` uses `$EDITOR`, then `$VISUAL`, then `vi`. Editor arguments and
quoting are supported, for example `EDITOR='code --wait' claudebar edit`.

## CLI reference

| Command | Action |
|---|---|
| `claudebar` / `claudebar render` | Read session JSON from stdin, write ANSI statusline to stdout |
| `claudebar config` | Launch the TUI configurator |
| `claudebar setup` | Wire claudebar into Claude Code's `settings.json` |
| `claudebar list` | List built-in themes and styles |
| `claudebar doctor` | Diagnose font, git, config, and PATH issues |
| `claudebar update` | Check for a newer claudebar release (manual; render only reads the cache) |

More commands and flags: `claudebar --help`.

`claudebar setup --print` previews the settings change without writing files.
It can fail if the existing settings are malformed or contain a conflicting
`statusLine`.

If the settings change while setup is waiting for confirmation, rerun setup to
review the new diff. Setup replaces the settings file atomically and refuses
to update a file with hard links to avoid separating existing aliases.
Backups are readable and writable only by their owner.

### Checking for updates

`claudebar update` compares your installed version against the newest GitHub
release in the foreground. Rendering never waits on the network, so the
statusline cannot stall on it; it may only start the detached background check
described below.

It compares against GitHub’s latest **stable** release, matching `install.sh`.
If no stable release can be fetched, the check fails instead of recommending a
prerelease. Pass `--channel beta` to include prereleases.

```bash
claudebar update
# claudebar 2026.8.15 (stable channel)
# Update available: 2026.8.16 (stable)
# Install/update: https://github.com/micschr0/claudebar#install
```

When a newer stable release is available, an "↑ VERSION" notice automatically
appears at the end of the statusline. It disappears when you are up to date;
there is no segment to enable or configure. Existing `update-notice` entries
remain compatible and do not produce duplicate notices. The configurator removes
these obsolete entries when you save.

A detached background process checks at most once every 24 hours and writes a
small cache next to your config file. The statusline only reads that cache and
never waits for the network. Run `claudebar update` to check immediately.
Updates are not installed automatically.

Exit codes: `0` = up to date, `1` = check failed (e.g. no network), `2` = update
available. In `set -e` shells or `&&`-chains, where exit `2` reads as an error,
add `--check`: it still prints the result but exits `0` on success.

## Uninstall

```bash
brew uninstall claudebar
# or: mise unuse -g github:micschr0/claudebar   # mise install
# or: pnpm remove -g @micschr0/claudebar        # npm / pnpm install
```

For a script install, remove the binary, the notices, and only a PATH symlink
that points at the installed binary:

```bash
rm -f ~/.claude/claudebar ~/.claude/claudebar-THIRD_PARTY_NOTICES.txt
for link in /usr/local/bin/claudebar ~/.local/bin/claudebar ~/bin/claudebar; do
  if [ -L "$link" ] && [ "$(readlink "$link")" = "$HOME/.claude/claudebar" ]; then
    rm -f "$link"
  fi
done
```

Then remove the `statusLine` entry from `~/.claude/settings.json`, and the config
directory (`$XDG_CONFIG_HOME/claudebar`, default `~/.config/claudebar`) if you
want the config gone too.

---

**More:** [documentation & live demo](https://micschr0.github.io/claudebar/) · [build from source](CONTRIBUTING.md#development-setup) · [contributing](CONTRIBUTING.md) · [contributing a theme](CONTRIBUTING-themes.md) · [internals wiki](openwiki/index.md) · [changelog](CHANGELOG.md) · [verifying releases](SECURITY.md#verifying-a-release) · [report an issue](https://github.com/micschr0/claudebar/issues)

## License

[MIT](LICENSE) · [Third-party notices](docs/THIRD_PARTY_NOTICES.txt) ·
[Web font licenses](docs/assets/fonts/LICENSE.txt) · [Video font licenses](video/public/fonts/LICENSE.txt)
