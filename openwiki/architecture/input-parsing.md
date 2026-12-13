---
type: concept
title: "Input parsing: forgiving Claude Code session JSON"
description: "How claudebar's stdin session JSON is parsed into InputData via a forgiving Coerce deserializer so any malformed field degrades to None rather than aborting the render."
tags: [input-parsing, deserialization, stdin, coerce, fixture]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-13T18:19:34.701Z
sources:
  - id: openwiki-source-0f9fd3628999e2c247e13c10
    resource: repo://fixtures/bad_types.json
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-5d4fb36fe9d34b6bc366e220
    resource: repo://src/model/input.rs
  - id: openwiki-source-017711f48cc9b66315d5ce67
    resource: repo://src/model/mod.rs
  - id: openwiki-source-1d33473d874a4090bb6026e0
    resource: repo://src/render/mod.rs
  - id: openwiki-source-d977bd28254dbfcf5d7fe3bb
    resource: repo://src/render/writer.rs
  - id: openwiki-source-3a6ff89030cacfe8ee730edf
    resource: repo://src/sanitize.rs
  - id: openwiki-source-5e9d0d3a793adb710baab135
    resource: repo://src/segment/context.rs
  - id: openwiki-source-caed7c213e3bf4afc1854652
    resource: repo://src/segment/dev_context.rs
  - id: openwiki-source-4f00275a3586819a520cbe3d
    resource: repo://src/segment/duration.rs
  - id: openwiki-source-fce92f63c4ad0d6ac9786bac
    resource: repo://src/segment/model.rs
  - id: openwiki-source-d4594996ae77710bcd28b71f
    resource: repo://src/segment/rate_limits.rs
  - id: openwiki-source-f1010f412e64365e722e378c
    resource: repo://src/tui/preview.rs
  - id: openwiki-source-2cbce1a3d1f3f268d3a01667
    resource: repo://src/tui/sample.rs
  - id: openwiki-source-d6e43e19ed4d1ddc97fba7dc
    resource: repo://tests/render_golden.rs
generated: { by: "opencode", at: "2026-12-13T18:19:34.701Z" }
---

# Input parsing: forgiving Claude Code session JSON

`claudebar` is a hook that renders a status line from the JSON object Claude
Code writes to the hook's stdin. Because that payload is written by an external
process and can vary in shape, the parser is deliberately forgiving: it never
aborts a render because one field is missing, wrong-typed, or unparseable. A
malformed field degrades to `None` for *that field only*, and a line is always
produced.

## Responsibilities and entrypoint

The parsed shape and parsing entrypoint live in `src/model/input.rs`. The
module-level doc comment defines the core contract: every numeric field is
wrapped in `Coerce`, a forgiving deserializer mirroring jq's
`tonumber? // <default>`; combined with `#[serde(default)]` everywhere and a
top-level `unwrap_or_default()`, the render path always produces a line
([`src/model/input.rs` L1-L16](repo://src/model/input.rs#L1-L16)).

The single parse entrypoint is `InputData::parse(s: &str) -> Self`. It runs
`serde_json::from_str(s).unwrap_or_default()`, so even a fully invalid
JSON document (not just a bad field) returns `InputData::default()` rather than
erroring out of the hook logic ([`src/model/input.rs`
L147-L153](repo://src/model/input.rs#L147-L153)). `main.rs` reads stdin into a
`String` and calls this exactly once before rendering
([`src/main.rs` L94-L107](repo://src/main.rs#L94-L107)).

`InputData` is a flat aggregate of optional subgroups — `cwd`, `context_window`,
`rate_limits`, `model`, `effort`, `pr`, `worktree`, `workspace`, `agent`,
`cost`, and `output_style` — every field `#[serde(default)]` and independently
absent ([`src/model/input.rs` L22-L47](repo://src/model/input.rs#L22-L47)). The
module re-exports `InputData` as the shared crate contract that every segment,
theme, style, and render path is written against, with no I/O or rendering of
its own ([`src/model/mod.rs` L1-L12](repo://src/model/mod.rs#L1-L12)).

### The full parsed-input shape

The complete shape of the session object, from `src/model/input.rs`:

| Subgroup | Fields | Notes |
| --- | --- | --- |
| `cwd` | `Option<String>` | Current working directory; feeds the directory and git segments. |
| `context_window` | `total_input_tokens: Coerce<u64>`, `total_output_tokens: Coerce<u64>`, `used_percentage: Coerce<f64>` | Percentages **can exceed 100** ([`src/model/input.rs` L49-L58](repo://src/model/input.rs#L49-L58)). |
| `rate_limits` | `five_hour: Option<Window>`, `seven_day: Option<Window>` ([`src/model/input.rs` L60-L66](repo://src/model/input.rs#L60-L66)) | Each `Window` holds `used_percentage: Coerce<f64>` (**can exceed 100**, over the limit) and `resets_at: Coerce<i64>` (Unix epoch **seconds**) ([`src/model/input.rs` L68-L76](repo://src/model/input.rs#L68-L76)). |
| `model` | `display_name: Option<String>` | Host-provided string; sanitized at render. |
| `effort` | `level: Option<String>` | `low|medium|high|xhigh|max`; **absent** for models without an effort parameter ([`src/model/input.rs` L84-L89](repo://src/model/input.rs#L84-L89)). |
| `pr` | `number: Coerce<u64>`, `review_state: Option<String>` | `approved | changes_requested | commented | pending` ([`src/model/input.rs` L91-L100](repo://src/model/input.rs#L91-L100)). |
| `worktree` | `name: Option<String>` | Consumed via `worktree_name()` below. |
| `workspace` | `git_worktree: Option<String>` | Fallback when `worktree` is absent. |
| `agent` | `name: Option<String>` | Active sub-agent name. |
| `cost` | `total_cost_usd: Coerce<f64>`, `total_lines_added: Coerce<u64>`, `total_lines_removed: Coerce<u64>`, `total_duration_ms: Coerce<u64>` | Session billing, diff stats, and wall-clock duration ([`src/model/input.rs` L123-L138](repo://src/model/input.rs#L123-L138)). |
| `output_style` | `name: Option<String>` | The active output style name ([`src/model/input.rs` L140-L145](repo://src/model/input.rs#L140-L145)). |

Within `CostInfo`, alongside the USD total and lines-added/removed counters,
sits the session wall-clock duration:

- `CostInfo.total_duration_ms: Coerce<u64>` — the parsed, forgivable session
  wall-clock duration in milliseconds
  ([`src/model/input.rs` L135-L137](repo://src/model/input.rs#L135-L137)).
  Because it is `Coerce<u64>`, a missing or wrong-typed `total_duration_ms`
  degrades to `None` under the identical forgiving contract as every other
  numeric field — it never aborts the parse.

It is consumed by the `Duration` segment in `src/segment/duration.rs`, which
reads `ctx.input.cost.total_duration_ms.0` and returns `false` (emitting
nothing) when the value is absent **or zero**
([`src/segment/duration.rs` L27-L43](repo://src/segment/duration.rs#L27-L43)).
When present, it formats the milliseconds as `⧖ 47m`, `⧖ 1h02m`, or `⧖ 42s`
(and `0s` for sub-second values), using the duration glyph from the active style
([`src/segment/duration.rs` L10-L24](repo://src/segment/duration.rs#L10-L24)).

## The `Coerce<T>` forgiving deserializer

`Coerce<T>` holds an `Option<T>`. Its custom `Deserialize` implementation
accepts a JSON number, a numeric string, or `null`, and turns any *other* type
(bool, array, object, unparseable string) into `None` rather than erroring
([`src/model/input.rs`](repo://src/model/input.rs#L341-L377)). It reads a
`serde_json::Value` and routes numbers and numeric strings through
`FromJsonNumber`. Invalid JSON tokens, such as an out-of-range literal
`1e400`, can still cause the whole payload to fall back to defaults.
Wrong-shaped optional strings and blocks are handled separately so valid
sibling fields survive.

Two accessors expose the value: `or_default()` returns `T::default()` when the
field was absent or coerced, and `get()` returns the raw `Option<T>`
([`src/model/input.rs`](repo://src/model/input.rs#L246-L260)).
The context segment uses `get()` for percentage and both token counts. It
saturating-adds two valid counts, labels a single count `in` or `out`, and
omits the count when both are absent
([`src/segment/context.rs`](repo://src/segment/context.rs#L24-L65)).

### Range-checked numeric conversion

`FromJsonNumber` is implemented only for the types actually parsed (`u64`,
`i64`, `f64`) and does deliberate, range-checked f64→integer conversions
([`src/model/input.rs` L197-L204](repo://src/model/input.rs#L197-L204)). For
`u64` and `i64`, the float path uses strict inequalities against `2^64` and
`2^63` respectively, because `u64::MAX as f64` and `i64::MAX as f64` round up to
exactly those powers of two; a non-strict bound would wrongly admit the whole
rounding gap above the true max. The sign, truncation, and precision Clippy
lints are suppressed module-wide with an explanation of these range guards
([`src/model/input.rs` L206-L259](repo://src/model/input.rs#L206-L259)). `f64`
simply rejects non-finite values ([`src/model/input.rs`
L261-L275](repo://src/model/input.rs#L261-L275)).

These boundaries are exercised by dedicated unit tests: out-of-range strings,
`null`, wrong types, negative `i64`→`u64` conversion, `2^64`/`2^63` rejection,
and the largest f64 below `2^64` still being accepted
([`src/model/input.rs` L341-L477](repo://src/model/input.rs#L341-L477)).

## Control flow

```mermaid
flowchart TD
    A[Claude Code writes JSON to stdin] --> B["main.rs reads stdin to String"]
    B --> C["InputData::parse reads serde_json::from_str"]
    C --> D{"valid JSON?"}
    D -- no --> E["InputData::default"]
    D -- yes --> F["per-field #[serde(default)] + Coerce"]
    F --> G["wrong-typed or unparseable numeric degrades to None"]
    F --> H["well-formed values preserved"]
    E --> I["render_line always emits a line"]
    G --> I
    H --> I
```

The live hook calls `render_line`; samples and the TUI preview use sample
entrypoints that share its composition without writing live render state
([`src/render/mod.rs`](repo://src/render/mod.rs#L18-L105)). Every segment receives the parsed
`InputData` through a `RenderCtx` and decides from `Option`/`Coerce` presence
whether to emit anything ([`src/segment/mod.rs`
L25-L52](repo://src/segment/mod.rs#L25-L52)).

## Rate limits and over-100 percentages are valid

Percentages are *not* clamped to 100 on purpose: a rate-limit window or the
context window can legitimately exceed 100 when you are over the limit. The
`used_percentage` fields on `ContextWindow` and both `Window` types are plain
`Coerce<f64>` with no upper-bound coercion, and the docs flag "can exceed 100"
([`src/model/input.rs` L49-L76](repo://src/model/input.rs#L49-L76)). The render
side rounds the percentage and rejects values outside `0..=999` instead of
capping them at the boundary, and the context segment colors anything
above 100 as critical ([`src/segment/context.rs`
L34-L48](repo://src/segment/context.rs#L34-L48), [`src/segment/rate_limits.rs`
L37-L46](repo://src/segment/rate_limits.rs#L37-L46)). So parsing preserves the
real value; display logic decides how to render it.

The `Window` type also treats `resets_at` as Unix epoch **seconds**, parsed
through `Coerce<i64>`, which the reset-countdown logic consumes against the
injected `now` ([`src/model/input.rs` L68-L76](repo://src/model/input.rs#L69-L77)).
The weekly (7-day) window is only surfaced once its rounded `used_percentage`
reaches the `thresholds.weekly_show_at` show threshold (default 75), colored by
`crit` only when it also crosses the critical threshold
([`src/segment/rate_limits.rs` L62-L93](repo://src/segment/rate_limits.rs#L62-L93)).

## Derived accessor: worktree name

The `worktree_name()` convenience method on `InputData` tries `worktree.name`
first and falls back to `workspace.git_worktree` when the primary worktree
object is absent ([`src/model/input.rs` L155-L166](repo://src/model/input.rs#L155-L166)).
The dev-context segment is the sole consumer, using it to decorate output with
the current worktree/PR context ([`src/segment/dev_context.rs`
L27-L30](repo://src/segment/dev_context.rs#L27-L30)).

## Host-provided strings are sanitized after parsing

Parsing is deliberately permissive about *shape*, but the render path hardens
host-controlled *strings* after parse because they arrive from an external
process. Each segment that consumes a host string — `cwd`, the git branch,
`model.display_name`, `effort.level`, and the dev-context `worktree.name` /
`pr.review_state` / `agent.name` — routes it through
`crate::sanitize::strip_control`, which removes ESC (`\x1b`), BEL (`\x07`), CR
(`\r`), and LF (`\n`) to block ANSI/OSC escape injection
([`src/sanitize.rs` L4-L12](repo://src/sanitize.rs#L4-L12)). Segments never
reach a raw color code into the buffer — `SegmentWriter::colored` emits the text
verbatim and its contract requires callers to pre-sanitize such strings
([`src/render/writer.rs` L43-L50](repo://src/render/writer.rs#L43-L50)). This is
why the forgiving parser and the sanitizer are complementary: `Coerce` decides
*presence*, `strip_control` decides *safety*.

## Representative fixture inputs

`fixtures/*.json` are representative stdin payloads, loaded via
`include_str!` and fed to `InputData::parse` by the golden render tests and the
TUI preview. The golden suite iterates **every** `*.json` fixture under the
default config with a fixed clock and `$HOME`, asserting deterministic
snapshots and proving no raw ESC from host strings leaks through
([`tests/render_golden.rs` L1-L36](repo://tests/render_golden.rs#L1-L36)). The
TUI preview cycles representative samples using the shared compositor with
sample-mode side effects disabled ([`src/tui/sample.rs`](repo://src/tui/sample.rs)).

| Fixture | What it exercises |
| --- | --- |
| `typical.json` | A representative well-formed session: `cwd`, context tokens at 67%, a 5-hour window at 48%, model `Opus 4.8`, effort `high`. Used by `golden_matrix`'s 16-theme × 2-style matrix and the `smoke`/`setup` preview ([`tests/render_golden.rs` L59-L73](repo://tests/render_golden.rs#L59-L73)). |
| `injection.json` | Host-controlled strings (`cwd`, `model.display_name`) carrying ESC/BEL/CR/LF. Proves no raw control byte reaches the output ([`tests/render_golden.rs` L75-L118](repo://tests/render_golden.rs#L75-L118)). |
| `bad_types.json` | Wrong-typed numerics (`"35000"` string that must coerce, `true` that degrades, `"abc"` percentage that degrades) — proves each bad field degrades independently while the rest of the line still renders. |
| `over_100_context.json` | Context `used_percentage` of 142 — validates that over-100 values in the displayable range are kept and colored critical. |
| `over_limit_5h.json` | 5-hour window `used_percentage` of 105 with a future `resets_at` — the over-limit rate-limit display and a TUI sample named "over-limit 5h". |
| `empty.json` | Just `{}` — the fully-empty input that must still produce a (default) line. |
| `dev_context.json` | Adds `worktree.name`, `pr` (number + `approved` review), and `agent.name`, plus a 5-hour window — the dev-context/`worktree_name` sample. |
| `effort_max.json` | `effort.level` of `max` with modest context — the extreme-effort branch. |
| `huge_tokens.json` | Very large token counts (1.3M in / 250k out) at 95% — large-number formatting. |
| `missing_resets.json` | A 5-hour window with `used_percentage` but **no** `resets_at` — the missing-reset branch (countdown absent). |
| `no_effort.json` | No `effort` object at all — models with no effort parameter; a TUI sample. |
| `no_git.json` | A minimal payload (`/tmp` cwd) that produces no git segment; a TUI sample. |
| `weekly_at_50.json` / `weekly_below_50.json` | The 7-day `seven_day` window at 80 percent (above the default `weekly_show_at` of 75, so the weekly window is shown) and at 30 percent (below it, so hidden) — the weekly-window show-threshold boundary; the `weekly_at_50` sample is the TUI "weekly window" sample. |

Beyond the glob sweep, `render_golden.rs` adds two inline golden cases (a
full-pipeline fixture and a maximum-coverage "ultra effort" case that carries
`total_duration_ms: 3600000`, exercising the Duration segment end-to-end) that
do not ship as fixture files ([`tests/render_golden.rs`
L132-L182](repo://tests/render_golden.rs#L132-L182)).

## Invariants and failure semantics

- **A render always produces a line.** Any parse failure — invalid JSON, a
  missing field, or a wrong-typed numeric — resolves to a default or `None`,
  and `render_line` proceeds ([`src/model/input.rs`
  L147-L153](repo://src/model/input.rs#L147-L153)).
- **Field failures are contained.** `Coerce` degrades only the offending
  numeric field; sibling fields survive the parse
  ([`src/model/input.rs` L355-L361](repo://src/model/input.rs#L355-L361)).
- **Percentage over 100 is data, not an error.** The parser preserves it and
  the renderer checks whether it is in range for display.
- **Values outside numeric range are rejected, not wrapped.** The strict
  `2^64`/`2^63` guards prevent silent truncation of out-of-range integers that
  round upward through f64.
- **Host-provided strings are sanitized at render, not at parse.** Control
  bytes in `cwd`, model names, branch names, and worktree names are stripped by
  `sanitize::strip_control` when segments consume them
  ([`src/segment/dev_context.rs` L25-L39](repo://src/segment/dev_context.rs#L25-L39)),
  which the `injection.json` golden test pins end-to-end.
