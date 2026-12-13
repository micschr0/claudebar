---
type: workflow-doc
title: Version check and release channels
description: How claudebar checks for and offers updates — the manual, offline-friendly `update` command that never runs on the render hot path, the channel-aware CalVer comparison behind the stable/beta split, and how the cached update badge feeds rendering.
tags: [update, release-channel, calver, version-comparison, caching, update-notice, install]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T13:14:26.108Z
sources:
  - id: openwiki-source-03ffc32a0ca502ab67c54b25
    resource: repo://install.sh
  - id: openwiki-source-c38906bbfa9e9c69417b11b5
    resource: repo://src/cli.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-763738302a84ffdcefbc9913
    resource: repo://src/render/float.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-5d948000f74b098b1187bdc9
    resource: repo://src/segment/update_notice.rs
  - id: openwiki-source-0ecba5538b5fd9860f10332f
    resource: repo://src/update.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-13T13:14:26.108Z" }
---

# Version check and release channels

claudebar's update story is built around one invariant: **the render hot path
never touches the network.** Checking for a newer release is an explicit,
manual `claudebar update` command with documented exit codes; a separate,
rate-limited background check keeps a small cache so the status line can draw a
badge without ever doing I/O on the hot path itself. Release *channels* are
mapped onto the same version-comparison machinery: prereleases (CalVer
`...-beta.N`) ship on a separate beta channel, so stable installs never drift
onto a prerelease by accident.

## Design contract: updates are off the hot path

The pipeline is `src/update.rs` (fetch/compare/cache), the `UpdateNotice`
segment (`src/segment/update_notice.rs`) that draws the badge, and the
`update` subcommand wired up in `src/main.rs` / `src/cli.rs`. The render path
consults the cache and, at most, spawns a detached background refresh — it never
performs a synchronous network call.

```mermaid
flowchart LR
    subgraph manual["User/script"]
        U["claudebar update [--check] [--channel beta]"]
    end
    subgraph hot["Render hot path (render_line)"]
        RC["read_cache (one file read)"]
        BGD["refresh_in_background (spawns detached child when due)"]
        BADGE["UpdateNotice segment — pure formatter over ctx.update"]
    end
    subgraph network["Network (never on hot path)"]
        GHA["curl → GitHub releases API"]
    end
    subgraph cache["update-check.json (beside config)"]
        C["checked_at + latest"]
    end

    U -->|fetch_latest_with_stable_status| GHA
    GHA -->|write_cache| C
    hot --> RC
    RC --> BGD
    BGD -->|"claudebar update --check (detached)"| U
    C --> RC
    BADGE -.->|"shows nothing when ctx.update is None"| hot

    style network fill:#fdd,stroke:#b00
    style hot fill:#dfd,stroke:#070
```

`render_line` is the only entrypoint that feeds the badge on a live render
(`render_sample`, used for previews, deliberately skips both the cache read and
any refresh). In `src/render/mod.rs`, `render_configured` reads the cache once
when `live` is true, calls `refresh_in_background`, and computes a "newer than
installed" value that becomes `RenderCtx.update`. The `UpdateNotice` segment is
a pure formatter over `ctx.update`: it emits `↑ <version>` when a strictly
newer release is cached and **shows nothing when `ctx.update` is `None`**.

## The `update` command and exit codes

`claudebar update` (`src/main.rs::run_update`) parses the installed version
from `env!("CARGO_PKG_VERSION")`, fetches the latest release for the requested
channel, updates the cache, and reports the outcome. Exit codes are a documented
convention useful in scripts:

- `0` — up to date (or, with `--check`, the check succeeded)
- `1` — could not check (network / parse error)
- `2` — an update is available (only without `--check`)

`--check` removes only the "update available" signal from the exit status: it
never exits `2` and returns `0` on success, while still printing the result to
stdout. It does **not** mask a failed check — a network or parse error still
exits `1`, so an unguarded `--check` call in a `set -e` script or an `&&` chain
still aborts there. When the fetch fails, `run_update` stamps a failed attempt
(with the previously known version preserved so the badge doesn't blank on
offline machines) and prints usage docs pointing at the "checking for updates"
section of the README.

## Release channels

`install.sh` and the Homebrew tap publish to two channels:

- **stable** — the default install path; the latest *stable* GitHub release.
- **beta** — prereleases (`...-beta.N`), opted into via `CLAUDEBAR_CHANNEL=beta`
  or `--channel beta`.

The channel drives both which releases are *offered* and which `Version` is
compared against the installed binary:

- `Channel::Stable` compares against the newest **stable** release (a prerelease
  that happens to be newest is never offered; if no stable release can be
  determined, the recommendation is `Unavailable`).
- `Channel::Beta` compares against `Latest.overall`, the newest release among
  the recent releases and the latest stable.

The Homebrew split mirrors this: `ci-and-release` publishes beta tags to a
separate `claudebar-beta` formula so `brew upgrade` on the stable formula never
pulls a prerelease. The split is fail-open in CI.

## Version ordering

`update::Version` parses CalVer tags `YYYY.M.D` with an optional `-prerelease`
suffix, e.g. `2026.8.15` or `2026.8.15-beta.1`. Ordering is semver-style:

- `major.minor.patch` compared numerically;
- within the same `major.minor.patch`, a **release beats any prerelease**;
- prereleases compare field-by-field (`cmp_prerelease` handles the single
  `-beta.<u32>` shape, so `beta.2` > `beta.1`; a missing suffix always sorts
  higher).

`Version::parse` returns `None` for anything that isn't `N.N.N` with an optional
prerelease suffix — three numeric components, no more. `is_prerelease` derives
from the `-...` suffix.

## Fetching: curl, no HTTP dependency

`fetch_latest_with_stable_status` shells out to `curl` (the same tool
`install.sh` relies on) rather than pulling in an HTTP crate. `fetch_url` runs
`curl --fail --silent --show-error --location --max-time 15 <url>` and enforces
a 1 MiB body cap (`MAX_BODY_BYTES`): an oversized body is killed and rejected as
a `Network` error. The stable channel queries `/releases/latest`; the beta
channel queries `/releases?per_page=30` and, in parallel with the stable fetch,
selects the newest release. Errors are `UpdateError::Network` (curl unavailable,
non-zero exit, unreachable registry, oversized body) or `UpdateError::Parse`
(malformed JSON, or no usable release for the channel). The stable endpoint is
authoritative only when it succeeds; when it fails, the beta path falls back to
the newest non-prerelease among the recent releases.

## Caching and the background refresh

The cache is `update-check.json` beside the config file (resolved via
`Config::default_path`, keeping XDG resolution in one place), with `checked_at`
(epoch seconds) and `latest` (an optional stable `Version`). Writes are
best-effort via the float readout's atomic writer — a torn read reads as "no
cache", which simply spawns a redundant check later. Missing, unreadable, or
malformed cache degrades to `None`, the same silently-degrade contract as
`InputData::parse`.

`refresh_in_background` decides whether a check is due: no cache at all, or one
older than `REFRESH_INTERVAL` (86 400 s = one day). When due, it:

1. resolves the current executable,
2. claims the slot by re-stamping `checked_at` (preserving the known `latest`) so
   concurrent renders don't each spawn a check — an unwritable cache path means
   nothing is spawned at all, since there'd be no way to rate-limit,
3. spawns a detached `claudebar update --check` with stdin/stdout/stderr
   redirected to null.

The caller never waits on the child and never sees its output — the render
returns immediately, and the cache is updated whenever the child finishes. A
failed check still stamps the attempt so an offline machine retries daily rather
than on every render.

## The UpdateNotice segment

`UpdateNotice` renders `↑ <version>` in the theme's "ahead" color. It always
uses `ctx.style.glyphs.ahead` as the marker even in icon-less styles (plain,
ascii, minimal), so the badge never becomes a naked version number with nothing
marking it as an update. It is composed last in the fixed layout (and filtered to
the end in `render_fixed`), so it appears at the trailing edge of the line. The
float readout omits the update badge entirely.

## Invariants and failure semantics

- The render hot path performs **no network I/O**; at most it spawns a detached
  child and reads a small cache file.
- Version fetch/compare/cache and the badge formatter are cleanly separated; the
  segment is a pure function of `ctx.update`.
- All cache I/O is best-effort and never breaks the render; failures either
  degrade to `None` or are silently swallowed.
- A stable-channel user is never told to install a prerelease; beta is strictly
  opt-in.
- The beta comparison falls back gracefully when the stable endpoint is down,
  and a failed daily check preserves the last known version so the badge survives
  an offline refresh.
