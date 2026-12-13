---
type: guide
title: "Quickstart: navigating the claudebar wiki"
description: "Entry point for the claudebar wiki — what the single native Rust binary does (session JSON on stdin, a powerline-style status line on stdout, one line by default and wrapped under layout = auto), how to route a task to the right page, and how the evidence links in these pages are meant to be read."
tags: [quickstart, index, routing, statusline, claude-code, evidence]
verified:
  - by: hand-written
    at: 2026-12-13T15:10:00.000Z
sources:
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-c5edfb46b7c4acb766451a37
    resource: repo://src/model/config.rs
generated: { by: "hand-written", at: "2026-12-13T15:10:00.000Z" }
---

# Quickstart: navigating the claudebar wiki

claudebar is one native Rust binary with two faces. Claude Code pipes the
session JSON it already has into `claudebar render` on stdin, and the binary
prints a powerline-style status line on stdout — one line by default, and up to
`max_lines` wrapped lines under `layout = "auto"`
([`src/main.rs`](repo://src/main.rs#L95-L109),
[`src/render/mod.rs`](repo://src/render/mod.rs#L91-L96),
[`src/render/mod.rs`](repo://src/render/mod.rs#L151-L160)). The render path makes
no synchronous network call: it reads the update cache and at most spawns a
detached `claudebar update --check` child when a check is due, and it writes
only optional files (the float readout, burn samples, the opt-in rate-limit sync
store, the update cache)
([`src/render/mod.rs`](repo://src/render/mod.rs#L19-L58),
[`src/update.rs`](repo://src/update.rs#L374-L398)). The same binary also carries
an optional, feature-gated TUI configurator that edits the TOML config and
saves it back ([`Cargo.toml`](repo://Cargo.toml#L18-L22)).

Everything else in this wiki explains one slice of that pipeline. This page
only routes you to the right slice; it deliberately does not repeat the other
pages' content.

## Route a task to a page

| You want to… | Read |
| --- | --- |
| Install the binary (release download, Homebrew, source, `install.sh`) | [Install methods and distribution](operations/install-and-distribution.md) |
| Make Claude Code show the bar (`setup`, `settings.json`, backups) | [Setup — wiring statusLine into Claude Code](workflows/setup-statusline.md) |
| Understand what happens between stdin and stdout | [Render pipeline (hot path)](architecture/render-pipeline.md) |
| Know what a specific segment renders and when it hides | [Segment catalog and per-segment contracts](concepts/segments-catalog.md) |
| Add, reorder or gate a segment in code | [Segment system](architecture/segment-system.md) |
| Change colours or glyphs | [Themes and styles](concepts/themes-and-styles.md) |
| Configure interactively instead of editing TOML | [TUI configurator (feature-gated)](workflows/tui-configurator.md) |
| Look up a flag, subcommand or exit code | [CLI command surface](workflows/cli-command-surface.md) |
| Read the config schema or the stdin JSON model | [Model, config, and input parsing](architecture/model-and-config.md) |
| Find out which files claudebar owns on disk | [XDG paths and on-disk state](architecture/state-and-paths.md) |
| Emit a plain-text line for tmux / a status bar | [Plain-text float readout](integrations/float-readout.md) |
| Check for updates or use the beta channel | [Version check and release channels](workflows/update-and-release-channel.md) |
| Harden or debug the string helpers | [Sanitization and formatting helpers](concepts/sanitization-and-formatting.md) |
| Run the test suite or understand the CI gates | [Test strategy and determinism](testing/test-strategy.md) |
| Change the release pipeline | [CI and release pipeline](operations/ci-and-release.md) |

The hook contract itself — what Claude Code sends, why the parse is
infallible, and how the status line is composed — is covered by
[Claude Code hook integration](integrations/claude-code-hook.md) and the
render pipeline page; start there for anything that affects what the user sees
in a session.

## Two-minute orientation

```bash
echo '{}' | claudebar render      # default Render: prints the status line
claudebar list                    # built-in themes and styles
claudebar list --list-segments    # segment names, labels and default status
claudebar config                  # TUI configurator (needs the `tui` feature)
claudebar init --print            # the default config as TOML, without writing
```

`render` is also the default subcommand, so a bare `claudebar` with piped
stdin behaves the same. All render-path commands share the `--config`,
`--theme`, `--style` and `--segments` overrides; the exact precedence is on
[CLI command surface](workflows/cli-command-surface.md).

## How to read these pages

- Every article carries a `sources` list in its front matter; the `index.md`
  files are generated listings, not articles. `repo://`
  links in the prose point at the exact file and line range a statement comes
  from (`repo://src/main.rs#L95-L109`), so a claim can be checked against the
  code without searching for it.
- The code, not the prose, is authoritative. If a page and the source
  disagree, the source wins and the page needs an update.
- Generated pages are refreshed by OpenWiki; this page and the configurator
  page were written by hand when a generation run ran out of model credit, so
  their evidence links were verified against the same tree but not produced by
  the generator. `openwiki/.last-update.json` records the state of the last
  run.
