//! Composition: turn (input × config) into one ANSI status line.
//!
//! The hook and sample renders share the same segment composition.

pub mod bar;
pub mod float;
pub mod width;
pub mod writer;

pub use float::strip_ansi;
pub use writer::SegmentWriter;

use crate::model::{Config, InputData, RESET, SegmentKind, Style, Theme};
use crate::segment::RenderCtx;
use crate::segment::clock;
use crate::{styles, themes};

/// Render the full status line for `input` under `cfg`, with `now` (epoch
/// seconds) injected for deterministic reset countdowns.
#[must_use]
pub fn render_line(input: &InputData, cfg: &Config, now: i64) -> String {
    render_configured(input, cfg, now, true)
}

/// Render sample input using the configured theme and style, without writing
/// render state or launching an update check.
#[must_use]
pub fn render_sample(input: &InputData, cfg: &Config, now: i64) -> String {
    render_configured(input, cfg, now, false)
}

fn render_configured(input: &InputData, cfg: &Config, now: i64, live: bool) -> String {
    let theme = themes::get(&cfg.theme);
    let style = styles::get(&cfg.style);
    let home = std::env::var("HOME").ok();
    let tz_offset = clock::detect_tz_offset();
    let newer = if live {
        // One cache read decides whether an update check is due and feeds the badge.
        let cached = crate::update::read_cache();
        crate::update::refresh_in_background(now, cached.as_ref());
        newer_than(cached.and_then(|c| c.latest), env!("CARGO_PKG_VERSION"))
    } else {
        None
    };
    let ctx = RenderCtx {
        update: newer.as_ref(),
        input,
        theme: &theme,
        style: &style,
        th: &cfg.thresholds,
        now,
        home: home.as_deref(),
        tz_offset_seconds: tz_offset,
    };
    let line = render_resolved(&ctx, cfg, live);
    if live && cfg.thresholds.float {
        float::emit_float(input, cfg, now, home.as_deref(), tz_offset);
    }
    line
}

/// Render a sample with resolved theme, style, home, timezone, and update state.
/// Does not record burn samples, sync rate limits, emit a float, or check for updates.
/// `update` must already be newer than this binary; `None` suppresses the notice
/// without reading the update cache.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn render_with(
    input: &InputData,
    cfg: &Config,
    theme: &Theme,
    style: &Style,
    now: i64,
    home: Option<&str>,
    tz_offset_seconds: i32,
    update: Option<&crate::update::Version>,
) -> String {
    let ctx = RenderCtx {
        update,
        input,
        theme,
        style,
        th: &cfg.thresholds,
        now,
        home,
        tz_offset_seconds,
    };
    render_resolved(&ctx, cfg, false)
}

fn render_resolved(ctx: &RenderCtx, cfg: &Config, live: bool) -> String {
    if cfg.thresholds.layout == "auto" {
        render_auto(ctx, cfg, live)
    } else {
        render_fixed(ctx, cfg, live)
    }
}

fn render_segment(kind: SegmentKind, ctx: &RenderCtx, out: &mut SegmentWriter, live: bool) -> bool {
    match (kind, live) {
        (SegmentKind::Burn, false) => crate::segment::burn::Burn::render_mode(ctx, out, false),
        (SegmentKind::RateLimits, false) => {
            crate::segment::rate_limits::RateLimits::render_mode(ctx, out, false)
        }
        _ => kind.as_segment().render(ctx, out),
    }
}

/// The cached release newer than this binary, if any.
#[cfg(feature = "tui")]
pub(crate) fn cached_update() -> Option<crate::update::Version> {
    newer_than(
        crate::update::read_cache()?.latest,
        env!("CARGO_PKG_VERSION"),
    )
}

/// The cached release, kept only when it is strictly newer than `installed`.
fn newer_than(
    latest: Option<crate::update::Version>,
    installed: &str,
) -> Option<crate::update::Version> {
    let installed = crate::update::Version::parse(installed)?;
    latest.filter(|latest| *latest > installed)
}

/// Fixed layout: a single line, segments joined by separators. The original
/// behavior — used whenever `layout` is not `"auto"`.
fn render_fixed(ctx: &RenderCtx, cfg: &Config, live: bool) -> String {
    let (theme, style) = (ctx.theme, ctx.style);
    let mut line = String::with_capacity(256);
    let mut first = true;
    for kind in cfg
        .segments
        .iter()
        .filter(|&&kind| kind != SegmentKind::UpdateNotice)
        .chain(std::iter::once(&SegmentKind::UpdateNotice))
    {
        let mut w = SegmentWriter::new(theme, style);
        let emitted = render_segment(*kind, ctx, &mut w, live);
        if emitted && !w.is_empty() {
            if !first {
                separator(&mut line, theme, style);
            }
            line.push_str(w.as_str());
            first = false;
        }
    }
    line
}

/// Responsive layout: wrap segments across up to `max_lines` lines so each
/// line stays within the terminal width minus `wrap_margin`. Greedy — each
/// line takes as many segments as fit; once `max_lines` is reached remaining
/// segments are packed onto the last line. A width of 0 (unknown terminal)
/// disables wrapping and falls back to a single line.
fn render_auto(ctx: &RenderCtx, cfg: &Config, live: bool) -> String {
    let (theme, style) = (ctx.theme, ctx.style);
    // Collect each rendered segment as its own owned string; segments that
    // emit nothing are dropped so they never cost a line or a separator.
    let segments: Vec<String> = cfg
        .segments
        .iter()
        .filter(|&&kind| kind != SegmentKind::UpdateNotice)
        .chain(std::iter::once(&SegmentKind::UpdateNotice))
        .filter_map(|kind| {
            let mut w = SegmentWriter::new(theme, style);
            let emitted = render_segment(*kind, ctx, &mut w, live);
            (emitted && !w.is_empty()).then(|| w.as_str().to_owned())
        })
        .collect();
    if segments.is_empty() {
        return String::new();
    }

    let term_width = terminal_width().saturating_sub(usize::from(cfg.thresholds.wrap_margin));
    if term_width == 0 {
        // Unknown terminal: no wrapping, behave like the fixed path.
        let mut line = String::with_capacity(256);
        let mut first = true;
        for s in &segments {
            if !first {
                separator(&mut line, theme, style);
            }
            line.push_str(s);
            first = false;
        }
        return line;
    }

    let sep_w = separator_width(style);
    let max_lines = usize::from(cfg.thresholds.max_lines.max(1));

    let mut out = String::with_capacity(256);
    let mut line_w = 0usize;
    let mut line_idx = 1usize;
    let mut first_on_line = true;

    for s in &segments {
        let seg_w = width::visible_width(s);
        // Width this segment adds if it is not the first on the line: its own
        // width plus the separator that precedes it.
        let add = if first_on_line { seg_w } else { seg_w + sep_w };

        let overflows = !first_on_line && line_w + add > term_width;
        if overflows && line_idx < max_lines {
            // Start a new line.
            out.push('\n');
            line_idx += 1;
            line_w = 0;
            first_on_line = true;
        }

        if !first_on_line {
            separator(&mut out, theme, style);
            line_w += sep_w;
        }
        out.push_str(s);
        line_w += seg_w;
        first_on_line = false;
    }
    out
}

/// Terminal column count: `$COLUMNS` first, then `stty size`, else 0 (unknown).
fn terminal_width() -> usize {
    if let Some(n) = std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        return n;
    }
    // `stty size` prints "rows cols"; the second field is the width.
    if let Ok(tty) = std::fs::File::open("/dev/tty")
        && let Ok(out) = std::process::Command::new("stty")
            .arg("size")
            .stdin(std::process::Stdio::from(tty))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .output()
        && let Some(cols) = String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .nth(1)
            .and_then(|f| f.parse::<usize>().ok())
    {
        return cols;
    }
    0
}

/// Visible width of a single separator between adjacent segments on the same
/// line. Mirrors [`separator`]: two spaces plus the glyph (or a single space
/// for the lean style's empty glyph).
fn separator_width(style: &Style) -> usize {
    if style.separator.is_empty() {
        1
    } else {
        2 + width::visible_width(style.separator)
    }
}

/// Append the separator between two adjacent non-empty segments directly into
/// `line`: a space, the style's separator glyph painted in the theme's separator
/// color, then a space.
fn separator(line: &mut String, theme: &Theme, style: &Style) {
    // Lean style uses an empty separator — just a single space, no color codes.
    if style.separator.is_empty() {
        line.push(' ');
        return;
    }
    line.push(' ');
    theme.separator.write_fg(line);
    line.push_str(style.separator);
    line.push_str(RESET);
    line.push(' ');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Config, InputData};
    use crate::{styles, themes};
    use std::sync::Mutex;

    /// Far future epoch so reset countdowns are positive and stable.
    const FIXED_NOW: i64 = 1_899_990_000;

    /// Global lock for env-mock tests. Cargo runs tests in parallel by default,
    /// and `terminal_width()` (and `render_auto` which calls it) reads `$COLUMNS`
    /// from the process environment. This guard ensures only one env-mock test
    /// runs at a time.
    static ENV_MOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_separator_width() {
        // Powerline: non-empty separator ⇒ 2 + glyph visible width.
        let powerline = styles::get("powerline");
        assert_eq!(
            super::separator_width(&powerline),
            3,
            "powerline: 2 + 1 col glyph"
        );

        // Lean: empty separator ⇒ 1 (just the inter-segment space).
        let lean = styles::get("lean");
        assert_eq!(
            super::separator_width(&lean),
            1,
            "lean: empty separator ⇒ 1"
        );

        // Plain: "|" pipe ⇒ 2 + 1.
        let plain = styles::get("plain");
        assert_eq!(super::separator_width(&plain), 3, "plain: pipe | ⇒ 3");
    }

    #[test]
    fn terminal_width() {
        let _guard = ENV_MOCK.lock().unwrap();

        let prev = std::env::var("COLUMNS").ok();
        // SAFETY: single-threaded through ENV_MOCK, no other env reads in flight.
        unsafe { std::env::set_var("COLUMNS", "150") };
        let w = super::terminal_width();
        assert_eq!(w, 150, "COLUMNS=150 should be read by terminal_width()");

        // Restore.
        // SAFETY: ENV_MOCK still held.
        match prev {
            Some(v) => unsafe { std::env::set_var("COLUMNS", v) },
            None => unsafe { std::env::remove_var("COLUMNS") },
        }
    }

    #[test]
    fn render_auto_picks_separator_for_terminal_width() {
        let _guard = ENV_MOCK.lock().unwrap();

        let prev = std::env::var("COLUMNS").ok();
        // SAFETY: single-threaded through ENV_MOCK, no other env reads in flight.
        unsafe { std::env::set_var("COLUMNS", "40") };

        let input = InputData::parse(
            r#"{"cwd":"/home/me/projects/claude-code","model":{"display_name":"claude-opus-4-5"},"cost":{"total_cost_usd":0.50,"total_lines_added":10}}"#,
        );
        let mut cfg = Config::default();
        cfg.thresholds.layout = "auto".into();
        cfg.thresholds.wrap_margin = 0;
        cfg.thresholds.max_lines = 3;
        let theme = themes::get("tokyo-night");
        let style = styles::get("powerline");
        let line = render_with(
            &input,
            &cfg,
            &theme,
            &style,
            FIXED_NOW,
            Some("/home/me"),
            0,
            None,
        );

        assert!(
            line.contains('\n'),
            "auto layout with COLUMNS=40 should produce wrapped output: {line:?}"
        );

        // Restore.
        // SAFETY: ENV_MOCK still held.
        match prev {
            Some(v) => unsafe { std::env::set_var("COLUMNS", v) },
            None => unsafe { std::env::remove_var("COLUMNS") },
        }
    }
    #[test]
    fn newer_than_only_keeps_a_strictly_newer_release() {
        let ver = |s: &str| crate::update::Version::parse(s).unwrap();

        assert_eq!(
            newer_than(Some(ver("2026.8.20")), "2026.7.21"),
            Some(ver("2026.8.20"))
        );
        // Same version, and an older cache, must not badge.
        assert_eq!(newer_than(Some(ver("2026.7.21")), "2026.7.21"), None);
        assert_eq!(newer_than(Some(ver("2026.6.1")), "2026.7.21"), None);
        // A failed check has nothing to compare.
        assert_eq!(newer_than(None, "2026.7.21"), None);
        // An unparseable installed version degrades instead of badging.
        assert_eq!(newer_than(Some(ver("2026.8.20")), "not-a-version"), None);
    }

    #[test]
    fn update_notice_is_automatic_and_legacy_entries_do_not_duplicate_it() {
        let input = InputData::default();
        let theme = themes::get("tokyo-night");
        let style = styles::get("powerline");
        let version = crate::update::Version::parse("2099.1.1").unwrap();
        for layout in ["fixed", "auto"] {
            let mut cfg = Config::default();
            cfg.thresholds.layout = layout.into();
            cfg.segments.clear();
            let render = |cfg: &Config, update| {
                render_with(&input, cfg, &theme, &style, FIXED_NOW, None, 0, update)
            };
            assert_eq!(render(&cfg, None), "");
            let automatic = render(&cfg, Some(&version));
            assert!(automatic.contains("2099.1.1"));
            cfg.segments = vec![SegmentKind::UpdateNotice, SegmentKind::UpdateNotice];
            assert_eq!(render(&cfg, Some(&version)), automatic);
            assert_eq!(render(&cfg, None), "");
        }
    }
}
