//! Burn-rate segment — range-to-empty: projected time until a rate-limit
//! window hits 100% at the recent burn rate.
//! On each live render where `burn` is in the segment list, a sample
//! `(now, pct, resets_at)` is appended to a local TSV cache file.
//! A linear regression over the recent lookback window and current five-hour
//! reset (`thresholds.burn_lookback`, default 600s) yields a slope (pct/sec).
//! The ETA is `(100 - current_pct) / slope` — the projected time until the
//! window hits 100%.
//!
//! Samples from previous five-hour windows are excluded, even when timestamps
//! fall inside the lookback period.
//!
//! States:
//!   - `warming` — no samples yet (fresh install). Shows dim `↗ 5h …`
//!   - `idle`    — slope is zero or negative (stopped burning). Shows dim `↗ 5h ✓`
//!   - `active`  — slope > 0. Shows colored `↗ {label} ⇢ {eta}`:
//!       - red    — ETA < time-until-reset (would run dry before window resets)
//!       - yellow — ETA close to reset (within 20% margin)
//!       - green  — ETA > time-until-reset (window resets with room to spare)
//!
//! Projections describe only the `5h` window. An exhausted weekly limit takes
//! precedence as red `↗ 7d exhausted`. An exhausted 5h limit without a usable
//! slope shows red `↗ 5h exhausted`, including when its reset is missing.
//! Without 5h data, `7d` shows weekly urgency without an ETA.
//! No weekly history is recorded or projected.
//!
//! The cache file lives at `$XDG_CACHE_HOME/claudebar/burn-5h.tsv` (fallback
//! `~/.cache/claudebar/burn-5h.tsv`). It is trimmed to ~1500 rows on write.

#![allow(clippy::cast_precision_loss)]
use crate::model::{Color, Theme};
use crate::render::SegmentWriter;
use crate::segment::{RenderCtx, Segment};
use std::path::PathBuf;

/// Max rows kept in the sample file (old entries pruned on write).
const MAX_ROWS: usize = 1500;

pub struct Burn;

impl Segment for Burn {
    fn render(&self, ctx: &RenderCtx, out: &mut SegmentWriter) -> bool {
        Self::render_mode(ctx, out, true)
    }
}

impl Burn {
    pub(crate) fn render_mode(ctx: &RenderCtx, out: &mut SegmentWriter, live: bool) -> bool {
        // Resolve the 5h window data.
        let fh = ctx.input.rate_limits.five_hour.as_ref();
        let wd = ctx.input.rate_limits.seven_day.as_ref();

        let fh_pct = fh.and_then(|w| w.used_percentage.0);
        let fh_rst = fh.and_then(|w| w.resets_at.0);
        let wd_pct = wd.and_then(|w| w.used_percentage.0);
        let wd_rst = wd.and_then(|w| w.resets_at.0);

        // Need at least one window to show anything.
        if fh_pct.is_none() && wd_pct.is_none() {
            return false;
        }

        // Sample the 5h window (the one we project from).
        if live && let (Some(pct), Some(rst)) = (fh_pct, fh_rst) {
            // Reject implausibly-far-future resets (corrupt/sentinel snapshots).
            let max_future = 6 * 3600; // 5h window resets within ~5h; 6h = +1h margin
            if rst <= ctx.now + max_future {
                sample(ctx.now, pct, rst);
            }
        }

        // Compute projection.
        let lookback = i64::from(ctx.th.burn_lookback);
        let samples = read_samples(ctx.now, lookback, fh_rst);
        let burn = estimate(
            ctx.now,
            &samples,
            fh_pct.map(|pct| (pct, fh_rst)),
            wd_pct.map(|pct| (pct, wd_rst)),
            ctx.theme,
        );

        render_burn(ctx, out, &burn);
        true
    }
}

/// The resolved burn state for rendering.
struct BurnEstimate {
    state: BurnState,
    label: &'static str,
    eta: String,
    color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BurnState {
    Warming,
    Idle,
    Active,
}

/// Compute the burn estimate: slope, ETA, and state.
fn estimate(
    now: i64,
    samples: &[(i64, f64)],
    fh: Option<(f64, Option<i64>)>,
    wd: Option<(f64, Option<i64>)>,
    theme: &Theme,
) -> BurnEstimate {
    // A measured weekly exhaustion overrides any reassuring 5h projection.
    if let Some((pct, _)) = wd
        && pct >= 100.0
    {
        return BurnEstimate {
            state: BurnState::Active,
            label: "7d exhausted",
            eta: String::new(),
            color: theme.burn,
        };
    }

    if let Some((pct, rst)) = fh
        && pct >= 100.0
        && (rst.is_none() || linear_slope(samples) <= 0.0)
    {
        return BurnEstimate {
            state: BurnState::Active,
            label: "5h exhausted",
            eta: String::new(),
            color: theme.burn,
        };
    }

    if let Some((pct, Some(rst))) = fh {
        if samples.is_empty() {
            return BurnEstimate {
                state: BurnState::Warming,
                label: "5h",
                eta: String::new(),
                color: theme.dim,
            };
        }

        let slope = linear_slope(samples);
        if slope <= 0.0 {
            return BurnEstimate {
                state: BurnState::Idle,
                label: "5h",
                eta: String::new(),
                color: theme.dim,
            };
        }

        let remaining_pct = (100.0 - pct).max(0.0);
        let eta_secs = remaining_pct / slope;
        let time_to_reset = rst.saturating_sub(now).max(0) as f64;
        let eta = crate::sanitize::fmt_span(eta_secs.min(time_to_reset) as i64, true);
        let color = urgency_color(eta_secs, time_to_reset, theme);

        return BurnEstimate {
            state: BurnState::Active,
            label: "5h",
            eta,
            color,
        };
    }

    if let Some((pct, rst)) = wd {
        if pct <= 0.0 {
            return BurnEstimate {
                state: BurnState::Warming,
                label: "7d",
                eta: String::new(),
                color: theme.dim,
            };
        }
        let color = urgency_color_stateless(pct, rst, now, theme);
        return BurnEstimate {
            state: BurnState::Active,
            label: "7d",
            eta: String::new(),
            color,
        };
    }

    BurnEstimate {
        state: BurnState::Warming,
        label: "",
        eta: String::new(),
        color: theme.dim,
    }
}

/// Linear regression slope (pct/sec) over samples in the lookback window.
/// Uses centered timestamps so epoch-sized values do not erase small
/// differences in the least-squares denominator.
fn linear_slope(samples: &[(i64, f64)]) -> f64 {
    let n = samples.len() as f64;
    if n < 2.0 {
        return 0.0;
    }
    let origin = samples[0].0;
    let (mut sum_x, mut sum_y, mut sum_xy, mut sum_x2) = (0.0, 0.0, 0.0, 0.0);
    for &(timestamp, pct) in samples {
        let x = (i128::from(timestamp) - i128::from(origin)) as f64;
        sum_x += x;
        sum_y += pct;
        sum_xy += x * pct;
        sum_x2 += x * x;
    }
    let denom = n * sum_x2 - sum_x * sum_x;
    if denom.abs() < 1e-12 {
        return 0.0;
    }
    (n * sum_xy - sum_x * sum_y) / denom
}

/// Color the ETA by urgency: red if you'd empty before reset, yellow if close,
/// green if the window resets with room to spare.
fn urgency_color(eta_secs: f64, time_to_reset: f64, theme: &Theme) -> Color {
    if time_to_reset <= 0.0 {
        return theme.burn; // red — already past reset
    }
    if eta_secs < time_to_reset {
        theme.burn // red — would run dry before reset
    } else if eta_secs < time_to_reset * 1.2 {
        theme.bar_warn // yellow — close call
    } else {
        theme.bar_ok // green — safe
    }
}

fn urgency_color_stateless(pct: f64, resets_at: Option<i64>, now: i64, theme: &Theme) -> Color {
    if pct >= 90.0 {
        return theme.burn; // red
    }
    if let Some(rst) = resets_at
        && rst.saturating_sub(now) < 3600
    {
        return theme.burn; // red — resetting soon
    }
    if pct >= 75.0 {
        theme.bar_warn // yellow
    } else {
        theme.bar_ok // green
    }
}

/// Render the burn estimate into the writer.
fn render_burn(ctx: &RenderCtx, out: &mut SegmentWriter, burn: &BurnEstimate) {
    let glyph = ctx.style.glyphs.burn;
    match burn.state {
        BurnState::Warming => {
            out.colored_with(burn.color, |w| {
                w.icon(glyph);
                if !burn.label.is_empty() {
                    w.raw(burn.label);
                    w.raw(" ");
                }
                w.raw("…");
            });
        }
        BurnState::Idle => {
            out.colored_with(burn.color, |w| {
                w.icon(glyph);
                if !burn.label.is_empty() {
                    w.raw(burn.label);
                    w.raw(" ");
                }
                w.raw("✓");
            });
        }
        BurnState::Active => {
            if burn.eta.is_empty() {
                // Stateless or exhausted: just show the label.
                out.colored_with(burn.color, |w| {
                    w.icon(glyph);
                    w.raw(burn.label);
                });
            } else {
                out.colored_with(burn.color, |w| {
                    w.icon(glyph);
                    w.raw(burn.label);
                    w.raw(" ⇢ ");
                    w.raw(&burn.eta);
                });
            }
        }
    }
}

// ── Sample file I/O ──────────────────────────────────────────────────────────

/// Default cache path: `$XDG_CACHE_HOME/claudebar/burn-5h.tsv` or
/// `~/.cache/claudebar/burn-5h.tsv`.
fn default_path() -> Option<PathBuf> {
    Some(crate::paths::cache_dir()?.join("burn-5h.tsv"))
}

/// Override path via env var `CLAUDEBAR_BURN_FILE` (for testing).
fn burn_file() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CLAUDEBAR_BURN_FILE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    default_path()
}

/// Append a sample `(now, pct, resets_at)` to the TSV cache, trimming old rows.
fn sample(now: i64, pct: f64, resets_at: i64) {
    let Some(path) = burn_file() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let line = format!("{now}\t{pct:.3}\t{resets_at}\n");
    // Append — if the file doesn't exist, create it.
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(line.as_bytes());
    }
    // Trim to MAX_ROWS (read, keep tail, rewrite).
    trim_file(&path);
}

/// Read samples from the current five-hour window within the lookback period.
fn read_samples(now: i64, lookback: i64, resets_at: Option<i64>) -> Vec<(i64, f64)> {
    let Some(resets_at) = resets_at else {
        return Vec::new();
    };
    let Some(path) = burn_file() else {
        return Vec::new();
    };
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_samples(&content, now, lookback, resets_at)
}

fn parse_samples(content: &str, now: i64, lookback: i64, resets_at: i64) -> Vec<(i64, f64)> {
    let cutoff = now.saturating_sub(lookback);
    let mut samples = Vec::with_capacity(MAX_ROWS);
    for line in content.lines() {
        let mut parts = line.split('\t');
        let (Some(t), Some(p), Some(rst), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(t), Ok(p), Ok(rst)) = (t.parse::<i64>(), p.parse::<f64>(), rst.parse::<i64>())
        else {
            continue;
        };
        if t >= cutoff && t <= now && rst == resets_at && p.is_finite() {
            samples.push((t, p));
        }
    }
    samples
}
/// Trim the file to the last MAX_ROWS entries.
fn trim_file(path: &std::path::Path) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = content.lines().collect();
    if lines.len() <= MAX_ROWS {
        return;
    }
    let keep = &lines[lines.len() - MAX_ROWS..];
    let trimmed = keep.join("\n") + "\n";
    let _ = std::fs::write(path, trimmed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::input::InputData;
    use crate::model::{Config, Thresholds};
    use crate::{styles, themes};
    fn test_theme() -> Theme {
        let config = Config::default();
        themes::get(&config.theme)
    }

    #[test]
    fn slope_handles_epoch_timestamps_and_eta() {
        let samples = [(1_800_000_000, 50.0), (1_800_000_004, 54.0)];
        assert!((linear_slope(&samples) - 1.0).abs() < 0.001);
        let theme = test_theme();
        let est = estimate(
            1_800_000_004,
            &samples,
            Some((54.0, Some(1_800_000_100))),
            None,
            &theme,
        );
        assert_eq!(est.eta, "46s");
    }

    #[test]
    fn samples_ignore_other_resets_and_invalid_rows() {
        let current = "96\t40\t200\n98\t42\t200\n100\t44\t200\n";
        let mixed = format!("95\t99\t100\n{current}101\t45\t200\n99\tNaN\t200\n99\t43\n");
        let mixed_samples = parse_samples(&mixed, 100, 10, 200);
        let current_samples = parse_samples(current, 100, 10, 200);
        assert_eq!(mixed_samples, current_samples);
        let theme = test_theme();
        assert_eq!(
            estimate(100, &mixed_samples, Some((44.0, Some(200))), None, &theme).eta,
            "56s"
        );
    }

    #[test]
    fn slope_empty_samples() {
        assert_eq!(linear_slope(&[]), 0.0);
    }

    #[test]
    fn slope_single_sample() {
        assert_eq!(linear_slope(&[(100, 50.0)]), 0.0);
    }

    #[test]
    fn slope_increasing() {
        // 1 pct/sec slope
        let samples = vec![(0, 0.0), (1, 1.0), (2, 2.0)];
        let s = linear_slope(&samples);
        assert!((s - 1.0).abs() < 0.001, "expected 1.0, got {s}");
    }

    #[test]
    fn urgency_red_when_eta_before_reset() {
        // ETA = 100s, reset in 200s → red (would run dry first)
        let theme = test_theme();
        let c = urgency_color(100.0, 200.0, &theme);
        assert_eq!(c, theme.burn);
    }
    #[test]
    fn urgency_green_when_eta_after_reset() {
        // ETA = 300s, reset in 200s → green (resets with room to spare)
        let theme = test_theme();
        let c = urgency_color(300.0, 200.0, &theme);
        assert_eq!(c, theme.bar_ok);
    }
    #[test]
    fn urgency_yellow_when_close() {
        // ETA = 230s, reset in 200s → yellow (within 20% margin: 200*1.2=240)
        let theme = test_theme();
        let c = urgency_color(230.0, 200.0, &theme);
        assert_eq!(c, theme.bar_warn);
    }

    #[test]
    fn absurd_reset_does_not_underflow_eta() {
        // `i64::MIN` from JSON must read as "reset already past" — red with a
        // zero ETA — instead of wrapping into a far-future, safe-looking reset.
        let theme = test_theme();
        let samples = [(0, 50.0), (10, 60.0)];
        let est = estimate(10, &samples, Some((50.0, Some(i64::MIN))), None, &theme);
        assert_eq!(est.color, theme.burn);
        assert_eq!(est.eta, "0s");
    }

    #[test]
    fn absurd_reset_does_not_underflow_stateless_urgency() {
        let theme = test_theme();
        let c = urgency_color_stateless(50.0, Some(i64::MIN), 1_800_000_000, &theme);
        assert_eq!(c, theme.burn);
    }

    #[test]
    fn no_windows_renders_nothing() {
        let input = InputData::default();
        let config = Config::default();
        let theme = themes::get(&config.theme);
        let style = styles::get(&config.style);
        let th = Thresholds::default();
        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now: 0,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };
        let mut w = SegmentWriter::new(&theme, &style);
        assert!(!Burn.render(&ctx, &mut w));
    }
    #[test]
    fn estimate_warming_when_no_samples() {
        let theme = test_theme();
        let est = estimate(0, &[], Some((50.0, Some(10800))), None, &theme);
        assert_eq!(est.state, BurnState::Warming);
        assert_eq!(est.label, "5h");
    }

    #[test]
    fn estimate_idle_when_slope_zero() {
        // Single sample → slope=0 → idle.
        let theme = test_theme();
        let samples = vec![(0, 50.0)];
        let est = estimate(0, &samples, Some((50.0, Some(10800))), None, &theme);
        assert_eq!(est.state, BurnState::Idle);
    }

    #[test]
    fn five_hour_exhaustion_without_usable_history_is_not_idle() {
        let theme = test_theme();
        for samples in [
            &[][..],
            &[(0, 100.0)][..],
            &[(0, 100.0), (10, 100.0)][..],
            &[(0, 101.0), (10, 100.0)][..],
        ] {
            let est = estimate(10, samples, Some((100.0, Some(100))), None, &theme);
            assert_eq!(est.state, BurnState::Active);
            assert_eq!(est.label, "5h exhausted");
            assert_eq!(est.color, theme.burn);
            assert!(est.eta.is_empty());
        }
    }

    #[test]
    fn five_hour_exhaustion_boundary_does_not_change_below_100() {
        let theme = test_theme();
        let below = estimate(10, &[(10, 99.9)], Some((99.9, Some(100))), None, &theme);
        assert_eq!(below.state, BurnState::Idle);
        assert_eq!(below.label, "5h");
        let above = estimate(10, &[(10, 101.0)], Some((101.0, Some(100))), None, &theme);
        assert_eq!(above.label, "5h exhausted");
        assert_eq!(above.color, theme.burn);
    }

    #[test]
    fn five_hour_exhaustion_renders_without_reset() {
        let input: InputData =
            serde_json::from_str(r#"{"rate_limits":{"five_hour":{"used_percentage":100}}}"#)
                .unwrap();
        let config = Config::default();
        let theme = test_theme();
        let style = styles::get(&config.style);
        let th = Thresholds::default();
        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now: 10,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };
        let mut out = SegmentWriter::new(&theme, &style);
        assert!(Burn.render(&ctx, &mut out));
        assert!(out.as_str().contains("5h exhausted"), "{}", out.as_str());
        assert!(!out.as_str().contains('✓'));
    }

    #[test]
    fn weekly_exhaustion_takes_priority_when_five_hour_reset_is_missing() {
        let input: InputData = serde_json::from_str(
            r#"{"rate_limits":{"five_hour":{"used_percentage":100},"seven_day":{"used_percentage":100}}}"#,
        )
        .unwrap();
        let config = Config::default();
        let theme = test_theme();
        let style = styles::get(&config.style);
        let th = Thresholds::default();
        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now: 10,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };
        let mut out = SegmentWriter::new(&theme, &style);
        assert!(Burn.render(&ctx, &mut out));
        assert!(out.as_str().contains("7d exhausted"), "{}", out.as_str());
        assert!(!out.as_str().contains("5h exhausted"));
    }

    #[test]
    fn five_hour_exhaustion_with_increasing_history_keeps_zero_eta() {
        let theme = test_theme();
        let est = estimate(
            10,
            &[(0, 99.0), (10, 100.0)],
            Some((100.0, Some(100))),
            None,
            &theme,
        );
        assert_eq!(est.state, BurnState::Active);
        assert_eq!(est.label, "5h");
        assert_eq!(est.eta, "0s");
        assert_eq!(est.color, theme.burn);
    }

    #[test]
    fn estimate_active_with_slope() {
        // 10 samples, 1 pct/sec: at t=0 pct=50, at t=9 pct=59.
        let theme = test_theme();
        let samples: Vec<(i64, f64)> = (0..10).map(|i| (i, 50.0 + i as f64)).collect();
        let est = estimate(9, &samples, Some((59.0, Some(10800))), None, &theme);
        assert_eq!(est.state, BurnState::Active);
        assert_eq!(est.label, "5h");
        assert!(!est.eta.is_empty(), "expected non-empty ETA: {:?}", est.eta);
    }
    #[test]
    fn estimate_active_red_urgency() {
        // Slope=1 pct/sec, pct=90 → ETA=10s. Reset in 200s → red (run dry first).
        let theme = test_theme();
        let samples = vec![(0, 80.0), (10, 90.0)];
        let est = estimate(10, &samples, Some((90.0, Some(210))), None, &theme);
        assert_eq!(est.state, BurnState::Active);
        assert_eq!(est.color, theme.burn); // red
    }
    #[test]
    fn exhausted_weekly_limit_overrides_all_five_hour_states() {
        let theme = test_theme();
        for samples in [&[][..], &[(0, 10.0)][..], &[(0, 9.0), (10, 10.0)][..]] {
            for reset in [None, Some(600_000)] {
                for pct in [100.0, 105.0] {
                    let est = estimate(
                        10,
                        samples,
                        Some((10.0, Some(100))),
                        Some((pct, reset)),
                        &theme,
                    );
                    assert_eq!(est.state, BurnState::Active);
                    assert_eq!(est.label, "7d exhausted");
                    assert_eq!(est.color, theme.burn);
                    assert!(est.eta.is_empty(), "weekly exhaustion has no projected ETA");
                }
            }
        }
    }

    #[test]
    fn weekly_exhaustion_renders_without_reset_time() {
        let input: InputData =
            serde_json::from_str(r#"{"rate_limits":{"seven_day":{"used_percentage":100}}}"#)
                .unwrap();
        let config = Config::default();
        let theme = test_theme();
        let style = styles::get(&config.style);
        let th = Thresholds::default();
        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now: 10,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };
        let mut out = SegmentWriter::new(&theme, &style);
        assert!(Burn.render(&ctx, &mut out));
        assert!(out.as_str().contains("7d exhausted"));
        assert!(!out.as_str().contains('⇢'));

        // Warming and idle markers must identify which window they describe.
        for samples in [&[][..], &[(0, 10.0)][..]] {
            let est = estimate(10, samples, Some((10.0, Some(100))), None, &theme);
            let mut out = SegmentWriter::new(&theme, &style);
            render_burn(&ctx, &mut out, &est);
            assert!(out.as_str().contains("5h"));
        }
    }

    #[test]
    fn both_windows_exhausted_show_weekly_exhaustion_without_eta() {
        let est = estimate(
            10,
            &[(0, 99.0), (10, 100.0)],
            Some((100.0, Some(100))),
            Some((100.0, Some(600_000))),
            &test_theme(),
        );
        assert_eq!(est.label, "7d exhausted");
        assert!(est.eta.is_empty());
    }

    #[test]
    fn weekly_below_exhaustion_keeps_five_hour_projection() {
        let theme = test_theme();
        let est = estimate(
            10,
            &[(0, 9.0), (10, 10.0)],
            Some((10.0, Some(100))),
            Some((99.9, Some(600_000))),
            &theme,
        );
        assert_eq!(est.label, "5h");
        assert_eq!(est.color, theme.bar_ok);
        assert!(!est.eta.is_empty());
    }

    #[test]
    fn estimate_falls_back_to_7d() {
        // No 5h data → 7d stateless.
        let theme = test_theme();
        let est = estimate(0, &[], None, Some((80.0, Some(600_000))), &theme);
        assert_eq!(est.state, BurnState::Active);
        assert_eq!(est.label, "7d");
    }
    #[test]
    fn burn_render_reads_samples_file() {
        // Arrange: create a temp directory with pre-populated sample data.
        let dir = std::env::temp_dir().join(format!("claudebar-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let burn_path = dir.join("burn-5h.tsv");
        let now = 1000i64;
        // Write 10 samples: 0→50% over 10 seconds (1 pct/sec slope, starting at 50%).
        let mut content = String::new();
        for i in 0..10i64 {
            let pct = 40.0 + i as f64; // 40→49 over 9 seconds
            content.push_str(&format!("{now}\t{pct:.3}\t{}\n", now + 200));
        }
        std::fs::write(&burn_path, &content).expect("write samples file");

        // Set env var to point at our temp file.
        let prev = std::env::var("CLAUDEBAR_BURN_FILE").ok();
        // SAFETY: single-threaded test, no other env reads in flight.
        unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", burn_path.to_str().unwrap()) };

        // Two windows of data (5h at 45%, near reset).
        let input = InputData {
            rate_limits: crate::model::input::RateLimits {
                five_hour: Some(crate::model::input::Window {
                    used_percentage: crate::model::input::Coerce(Some(45.0)),
                    resets_at: crate::model::input::Coerce(Some(now + 200)),
                }),
                seven_day: Some(crate::model::input::Window {
                    used_percentage: crate::model::input::Coerce(Some(30.0)),
                    resets_at: crate::model::input::Coerce(Some(now + 5000)),
                }),
            },
            ..Default::default()
        };

        let config = Config::default();
        let theme = themes::get(&config.theme);
        let style = styles::get(&config.style);
        let th = Thresholds::default();
        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };

        let mut w = SegmentWriter::new(&theme, &style);
        let emitted = Burn.render(&ctx, &mut w);

        // Restore env var.
        match prev {
            Some(v) => unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", v) },
            None => unsafe { std::env::remove_var("CLAUDEBAR_BURN_FILE") },
        }
        // Clean up temp dir.
        let _ = std::fs::remove_dir_all(&dir);

        // Assert: render emitted burn content by reading the samples file.
        assert!(emitted, "burn should render when samples exist");
        assert!(!w.is_empty(), "writer should have content");
    }
    #[test]
    fn estimate_7d_warming_when_pct_zero() {
        // 7d window with 0% pct → Warming, label "7d".
        let theme = test_theme();
        let est = estimate(0, &[], None, Some((0.0, Some(600_000))), &theme);
        assert_eq!(est.state, BurnState::Warming);
        assert_eq!(est.label, "7d");
    }

    #[test]
    fn burn_render_warming_no_samples() {
        let dir =
            std::env::temp_dir().join(format!("claudebar-burn-warming-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let burn_path = dir.join("burn-5h.tsv");
        // Don't write any samples — the file doesn't exist yet.

        let now = 1000i64;
        let input = InputData {
            rate_limits: crate::model::input::RateLimits {
                five_hour: Some(crate::model::input::Window {
                    used_percentage: crate::model::input::Coerce(Some(45.0)),
                    resets_at: crate::model::input::Coerce(Some(now + 200)),
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let config = Config::default();
        let theme = themes::get(&config.theme);
        let style = styles::get(&config.style);
        let th = Thresholds::default();

        // Set env var for the burn file location.
        let prev = std::env::var("CLAUDEBAR_BURN_FILE").ok();
        unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", burn_path.to_str().unwrap()) };

        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };
        let mut w = SegmentWriter::new(&theme, &style);
        let emitted = Burn.render(&ctx, &mut w);

        // Restore env var.
        match prev {
            Some(v) => unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", v) },
            None => unsafe { std::env::remove_var("CLAUDEBAR_BURN_FILE") },
        }
        let _ = std::fs::remove_dir_all(&dir);

        assert!(emitted, "burn should render even without existing samples");
        assert!(!w.is_empty(), "writer should have content");
        // The render always populates at least one sample, which gives slope=0 → Idle (✓).
        assert!(
            w.as_str().contains("↗"),
            "expected burn output: {:?}",
            w.as_str()
        );
    }

    #[test]
    fn burn_render_with_far_future_reset() {
        // Reset too far in the future → sampling is skipped, but render still works.
        let dir =
            std::env::temp_dir().join(format!("claudebar-burn-farfuture-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let burn_path = dir.join("burn-5h.tsv");

        // Write samples that would make it active if read.
        let now = 1000i64;
        let mut content = String::new();
        for i in 0..10i64 {
            let pct = 40.0 + i as f64;
            content.push_str(&format!("{now}\t{pct:.3}\t2100\n"));
        }
        std::fs::write(&burn_path, &content).expect("write samples file");

        let input = InputData {
            rate_limits: crate::model::input::RateLimits {
                five_hour: Some(crate::model::input::Window {
                    used_percentage: crate::model::input::Coerce(Some(45.0)),
                    // Reset in 100000s — far beyond the 6h margin, so sampling is skipped.
                    resets_at: crate::model::input::Coerce(Some(now + 100_000)),
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let config = Config::default();
        let theme = themes::get(&config.theme);
        let style = styles::get(&config.style);
        let th = Thresholds::default();

        let prev = std::env::var("CLAUDEBAR_BURN_FILE").ok();
        unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", burn_path.to_str().unwrap()) };

        let ctx = RenderCtx {
            input: &input,
            theme: &theme,
            style: &style,
            th: &th,
            now,
            home: None,
            tz_offset_seconds: 0,
            update: None,
        };

        let mut w = SegmentWriter::new(&theme, &style);
        let emitted = Burn.render(&ctx, &mut w);

        match prev {
            Some(v) => unsafe { std::env::set_var("CLAUDEBAR_BURN_FILE", v) },
            None => unsafe { std::env::remove_var("CLAUDEBAR_BURN_FILE") },
        }
        let _ = std::fs::remove_dir_all(&dir);

        assert!(emitted, "burn should render even with far-future reset");
        assert!(!w.is_empty(), "writer should have some content");
    }

    #[test]
    fn slope_realistic_epoch_and_translation() {
        let epoch = 1_700_000_000i64;
        let samples = [(epoch, 50.0), (epoch + 4, 54.0)];
        let translated = [(epoch + 1_000_000_000, 50.0), (epoch + 1_000_000_004, 54.0)];
        for samples in [&samples[..], &translated[..]] {
            let slope = linear_slope(samples);
            assert!((slope - 1.0).abs() < 0.001, "expected 1.0, got {slope}");
            let now = samples.last().unwrap().0;
            let estimate = estimate(
                now,
                samples,
                Some((54.0, Some(now + 1000))),
                None,
                &test_theme(),
            );
            assert_eq!(estimate.state, BurnState::Active);
            assert_eq!(estimate.eta, "46s");
        }
    }

    #[test]
    fn cache_samples_use_only_current_reset_lookback_and_valid_rows() {
        let now = 1_700_000_004i64;
        let content = format!(
            "{}\t10\t100\n{}\t20\t200\n{}\t50\t200\nbad\t20\t200\n{}\tbad\t200\n{}\t99\n{}\t80\t200\n{}\t54\t200\n",
            now - 4,
            now - 3,
            now - 2,
            now - 1,
            now - 1,
            now - 20,
            now + 1
        );
        let samples = parse_samples(&content, now, 10, 200);

        assert_eq!(samples, [(now - 3, 20.0), (now - 2, 50.0)]);
        let estimate = estimate(
            now,
            &samples,
            Some((54.0, Some(now + 100))),
            None,
            &test_theme(),
        );
        assert_eq!(estimate.state, BurnState::Active);
    }
}
