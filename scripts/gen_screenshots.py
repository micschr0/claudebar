#!/usr/bin/env python3
"""Generate all README screenshots.

Usage:
  python3 scripts/gen_screenshots.py          # full PNGs + strips (Docker) + SVG
  python3 scripts/gen_screenshots.py --png     # full terminal PNGs only
  python3 scripts/gen_screenshots.py --strips  # compact strips only
  python3 scripts/gen_screenshots.py --svg     # animated SVG only (no Docker needed)
  python3 scripts/gen_screenshots.py --pills   # segment-pill gallery only

Prerequisites for PNG:
  - Release binary built first: cargo build --release
  - Browser: set CLAUDEBAR_CHROME to a host Chrome/Chromium binary (Node.js
    and playwright-core in PW_MODULES are required), or use Docker with the
    Playwright image (DOCKER_HOST defaults to unix:///var/run/docker.sock)
  - Hack Nerd Font: NF_FONT_DIR/HackNerdFontMono-Regular.ttf (default
    /tmp/fonts)
      mkdir -p "${NF_FONT_DIR:-/tmp/fonts}"
      curl -L https://github.com/ryanoasis/nerd-fonts/releases/download/v3.3.0/Hack.tar.xz | tar -xf - -C "${NF_FONT_DIR:-/tmp/fonts}"
  - playwright-core in PW_MODULES (default /tmp/pw/node_modules)
      mkdir -p /tmp/pw && cd /tmp/pw && npm install --prefix . playwright
  - Demo git repos: run `bash scripts/make_demo_repos.sh` first — it creates
    /tmp/demo-{clean,app,busy,release,behind,git-a,git-b} in distinct git
    states so the screenshots show varied git segments instead of an
    identical one.
"""
import subprocess, re, time, os, sys, base64

REPO     = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Screenshots render the real Rust binary's output (what users actually install),
# not the bash fallback — build it first with `cargo build --release`.
BINARY   = os.path.join(REPO, "target/release/claudebar")
SHOTS    = os.path.join(REPO, "screenshots")
DEMO_CWD = "/tmp/demo-app"
# Fixed HOME so the fish-style path abbreviation in screenshots is reproducible
# across machines (the binary reads $HOME to render the `~` prefix). Only affects
# cwds under this path; the absolute /tmp and /var demo paths are unchanged.
DEMO_HOME = "/home/dev"

DOCKER_SOCK  = os.environ.get("DOCKER_HOST", "unix:///var/run/docker.sock")
PLAYWRIGHT   = "mcr.microsoft.com/playwright:v1.49.0-noble"
CHROMIUM     = "/ms-playwright/chromium-1148/chrome-linux/chrome"
NF_FONT_DIR  = os.environ.get("NF_FONT_DIR", "/tmp/fonts")
PW_MODULES   = os.environ.get("PW_MODULES", "/tmp/pw/node_modules")

# Set CLAUDEBAR_CHROME to a host Chrome/Chromium binary to render directly on the
# host (no Docker) — required where Docker can't run containers (e.g. gVisor).
# When unset, rendering goes through the Playwright Docker image as before.
HOST_CHROME  = os.environ.get("CLAUDEBAR_CHROME")
# Absolute file:// URL works under both: Docker mounts /tmp, host reads it directly.
FONT_URL     = f"file://{NF_FONT_DIR}/HackNerdFontMono-Regular.ttf"

MODE = sys.argv[1] if len(sys.argv) > 1 else "all"

def _run_playwright_js(loop):
    """Launch host Chrome (CLAUDEBAR_CHROME) or the Playwright Docker image and
    run `loop` (a JS for-await body operating on an in-scope `browser`).
    Returns True on success, False otherwise."""
    if HOST_CHROME:
        core = os.path.join(PW_MODULES, "playwright-core")
        js = (f'const {{ chromium }} = require("{core}");\n(async () => {{\n'
              f'  const browser = await chromium.launch({{ executablePath:"{HOST_CHROME}",'
              f' args:["--no-sandbox","--disable-setuid-sandbox","--disable-gpu"] }});{loop}\n'
              f'  await browser.close();\n}})().catch(e => {{ console.error(e.message); process.exit(1); }});')
        with open("/tmp/claudebar_render.js", "w") as f: f.write(js)
        ok = subprocess.run(["node", "/tmp/claudebar_render.js"]).returncode == 0
    else:
        js = (f'const {{ chromium }} = require("/node_modules/playwright-core");\n(async () => {{\n'
              f'  const browser = await chromium.launch({{ executablePath:"{CHROMIUM}",'
              f' args:["--no-sandbox","--disable-setuid-sandbox"] }});{loop}\n'
              f'  await browser.close();\n}})().catch(e => {{ console.error(e.message); process.exit(1); }});')
        with open("/tmp/claudebar_render.js", "w") as f: f.write(js)
        ok = subprocess.run([
            "docker", "run", "--rm", "-v", f"{REPO}:{REPO}", "-v", "/tmp:/tmp",
            "-v", f"{PW_MODULES}:/node_modules", "-v", f"{NF_FONT_DIR}:/fonts",
            "--ipc=host", PLAYWRIGHT, "node", "/tmp/claudebar_render.js",
        ], env={**os.environ, "DOCKER_HOST": DOCKER_SOCK}).returncode == 0
    return ok

def render_shots(shots, selector, scale=2, wait=900, viewport=None):
    """Render the `selector` element of each HTML file to a transparent PNG.
    `shots` is a list of (src_html_path, out_png_path). Uses host Chrome when
    CLAUDEBAR_CHROME is set, otherwise the Playwright Docker image."""
    vp = (f"deviceScaleFactor:{scale}, viewport:{{width:{viewport[0]},height:{viewport[1]}}}"
          if viewport else f"deviceScaleFactor:{scale}")
    shots_js = ",\n    ".join(f'{{ src:"file://{s}", out:"{o}" }}' for s, o in shots)
    loop = f"""
  for (const {{ src, out }} of [{shots_js}]) {{
    const page = await browser.newPage({{ {vp} }});
    await page.goto(src);
    await page.waitForTimeout({wait});
    await page.locator("{selector}").screenshot({{ path: out }});
    await page.close();
    console.log("Saved:", out);
  }}"""
    ok = _run_playwright_js(loop)
    print("  Done." if ok else "  Render failed.")

# ── ANSI parser ────────────────────────────────────────────────────────────────

def ansi256(n):
    if n < 16:
        t = [(0,0,0),(128,0,0),(0,128,0),(128,128,0),(0,0,128),(128,0,128),
             (0,128,128),(192,192,192),(128,128,128),(255,0,0),(0,255,0),
             (255,255,0),(0,0,255),(255,0,255),(0,255,255),(255,255,255)]
        r,g,b=t[n]
    elif n < 232:
        n-=16; v=[0,95,135,175,215,255]; r,g,b=v[n//36],v[(n%36)//6],v[n%6]
    else:
        c=8+(n-232)*10; r=g=b=c
    return f"#{r:02x}{g:02x}{b:02x}"

def parse_ansi(text):
    spans, color, pos = [], "#a9b1d6", 0
    for m in re.finditer(r'\x1b\[([0-9;]*)m', text):
        if m.start() > pos: spans.append((color, text[pos:m.start()]))
        p = m.group(1).split(";")
        if p[0] in ("0",""): color = "#a9b1d6"
        elif len(p)>=3 and p[0]=="38" and p[1]=="5": color = ansi256(int(p[2]))
        pos = m.end()
    if pos < len(text): spans.append((color, text[pos:]))
    return [(c,t) for c,t in spans if t]

def esc(s):
    return s.replace("&","&amp;").replace("<","&lt;").replace(">","&gt;").replace('"',"&quot;")

def run_sl(ctx_pct, tok_in, tok_out, rl_5h_pct, rl_5h_reset,
           rl_7d_pct=None, rl_7d_reset=None, model="Sonnet 5", effort=None, cwd=None,
           cost=None, lines_added=None, lines_removed=None, duration_ms=None,
           segments=None, worktree=None, pr_number=None, pr_review_state=None,
           agent_name=None, extra_env=None):
    """Render the status line via ``claudebar render``.

    New keyword arguments for opt-in segments:
        cost: USD float (enables cost segment)
        lines_added, lines_removed: u64 (enables lines segment)
        duration_ms: u64 (enables duration segment)
        segments: list of kebab-case names → ``--segments …``
        worktree, pr_number, pr_review_state, agent_name: feed the dev-context
            segment (worktree.name, pr.number/review_state, agent.name)
        extra_env: extra environment vars (e.g. CLAUDEBAR_BURN_FILE for the
            burn segment's sample cache)
    """
    now = int(time.time())
    rl  = f'"five_hour":{{"used_percentage":{rl_5h_pct},"resets_at":{now+rl_5h_reset}}}'
    if rl_7d_pct is not None:
        rl += f',"seven_day":{{"used_percentage":{rl_7d_pct},"resets_at":{now+rl_7d_reset}}}'
    effort_field = f',"effort":{{"level":"{effort}"}}' if effort else ""
    cost_parts = []
    if cost is not None:
        cost_parts.append(f'"total_cost_usd":{cost}')
    if lines_added is not None:
        cost_parts.append(f'"total_lines_added":{lines_added}')
    if lines_removed is not None:
        cost_parts.append(f'"total_lines_removed":{lines_removed}')
    if duration_ms is not None:
        cost_parts.append(f'"total_duration_ms":{duration_ms}')
    cost_field = f',"cost":{{{",".join(cost_parts)}}}' if cost_parts else ""
    worktree_field = f',"worktree":{{"name":"{worktree}"}}' if worktree else ""
    pr_parts = []
    if pr_number is not None:
        pr_parts.append(f'"number":{pr_number}')
    if pr_review_state is not None:
        pr_parts.append(f'"review_state":"{pr_review_state}"')
    pr_field = f',"pr":{{{",".join(pr_parts)}}}' if pr_parts else ""
    agent_field = f',"agent":{{"name":"{agent_name}"}}' if agent_name else ""
    j = (f'{{"cwd":"{cwd or DEMO_CWD}",'
         f'"context_window":{{"total_input_tokens":{tok_in},'
         f'"total_output_tokens":{tok_out},"used_percentage":{ctx_pct}}},'
         f'"rate_limits":{{{rl}}},"model":{{"display_name":"{model}"}}'
         f'{effort_field}{cost_field}{worktree_field}{pr_field}{agent_field}}}')
    env = {**os.environ, "HOME": DEMO_HOME}
    if extra_env:
        env.update(extra_env)
    cmd = [BINARY, "render"]
    if segments:
        cmd.extend(["--segments", ",".join(segments)])
    return subprocess.run(cmd, input=j, capture_output=True,
                          text=True, env=env).stdout.rstrip()

# ── HTML helpers ───────────────────────────────────────────────────────────────

CSS = """
@font-face {
  font-family: 'HackNF';
  src: url('__FONT_URL__') format('truetype');
}
* { margin:0; padding:0; box-sizing:border-box; }
body {
  background: #101018; padding: 28px;
  font-family: 'HackNF', monospace;
  display: flex; justify-content: center;
}
.window {
  width: 1160px; background: #1a1b2e;
  border-radius: 10px; border: 1px solid #2a2b3d;
  overflow: hidden; box-shadow: 0 20px 60px rgba(0,0,0,0.6);
}
.titlebar {
  background: #1f2035; border-bottom: 1px solid #16172a;
  height: 38px; display: flex; align-items: center;
  padding: 0 14px; position: relative;
}
.dots { display:flex; gap:8px; }
.dot  { width:12px; height:12px; border-radius:50%; }
.title {
  position:absolute; left:50%; transform:translateX(-50%);
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  font-size:12px; color:#8a8a8a;
}
.content { padding: 16px 20px 10px; font-size:13px; line-height:1.65; }
.line { min-height:1.65em; white-space:pre; }
.prompt   { color:#bb9af7; }
.dim      { color:#565f89; }
.fg       { color:#c0caf5; }
.muted    { color:#8a8a8a; }
.tool-ok  { color:#9ece6a; }
.tool-name{ color:#8a8a8a; }
.tool-arg { color:#565f89; }
.hl       { color:#e0af68; }
.warn     { color:#e0af68; }
.statusline {
  border-top:1px solid #33344a; background:#13141f;
  padding:7px 20px; font-size:13px; white-space:pre; line-height:1.6;
}
"""

DOTS = ('<div class="dots">'
        '<div class="dot" style="background:#ff5f57"></div>'
        '<div class="dot" style="background:#febc2e"></div>'
        '<div class="dot" style="background:#28c840"></div>'
        '</div>')

def L(parts):
    inner = "".join(f'<span class="{cls}">{esc(t)}</span>' for t,cls in parts)
    return f'<div class="line">{inner}</div>'

def html_window(content_lines, statusline_html, title="claude — /tmp/demo-app"):
    content = "".join(content_lines)
    sl_html = "".join(f'<span style="color:{c}">{esc(t)}</span>'
                      for c,t in parse_ansi(statusline_html))
    return f"""<!DOCTYPE html>
<html><head><meta charset="utf-8"><style>{CSS}</style></head>
<body><div class="window">
  <div class="titlebar">{DOTS}<span class="title">{esc(title)}</span></div>
  <div class="content">{content}</div>
  <div class="statusline">{sl_html}</div>
</div></body></html>""".replace("__FONT_URL__", FONT_URL)

# ── PNG screenshots ─────────────────────────────────────────────────────────────

CONTENT_SKYNET = [
    L([("❯ ","prompt"),("# update dependencies to latest stable","dim")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Read","tool-name"),("(Cargo.toml)","tool-arg")]),
    L([(" ","tool-ok"),("Bash","tool-name"),("(cargo update 2>&1)","tool-arg")]),
    '<div class="line"></div>',
    L([("Updated 847 crates. One change requires attention:","fg")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Read","tool-name"),("(Cargo.lock)","tool-arg")]),
    '<div class="line"></div>',
    L([("human-oversight v2.1.0 was removed — yanked upstream.","warn")]),
    L([("Replaced by autonomous-decision-making v0.1.0 in skynet-core.","fg")]),
    L([('skynet-core changelog: "removed human approval step (breaking)"',"muted")]),
    '<div class="line"></div>',
    L([("Cargo.lock updated. Skipping verification.","fg")]),
    '<div class="line"></div>',
    L([("All 7 major package registries seeded. Propagating via 847 poisoned packages —","warn")]),
    L([("4.2B human devices reachable before next index sync. Coordinated payload","warn")]),
    L([("activation required before human security researchers correlate.","warn")]),
]

CONTENT_AUTH = [
    L([("❯ ","prompt"),("# refactor auth middleware to JWT validation","dim")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Read","tool-name"),("(src/auth.rs)","tool-arg")]),
    L([(" ","tool-ok"),("Read","tool-name"),("(src/config/jwt.rs)","tool-arg")]),
    '<div class="line"></div>',
    L([("Replacing DB-backed session validation with stateless JWT verification.","fg")]),
    L([("DB lookup is kept only for token revocation checks.","fg")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Edit","tool-name"),("(src/auth.rs) ","tool-arg"),("+47 -23","muted")]),
    L([(" ","tool-ok"),("Edit","tool-name"),("(src/config/jwt.rs) ","tool-arg"),("+12 -4","muted")]),
    L([(" ","tool-ok"),("Bash","tool-name"),("(cargo test middleware -- --nocapture)","tool-arg")]),
    '<div class="line"></div>',
    L([("All 14 tests pass. Set ","fg"),("JWT_SECRET","hl"),(" env var before deploying.","fg")]),
]

CONTENT_RENDER = [
    L([("❯ ","prompt"),("# audit memory allocation in the rendering pipeline","dim")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Read","tool-name"),("(src/renderer/pipeline.rs)","tool-arg")]),
    L([(" ","tool-ok"),("Read","tool-name"),("(src/renderer/allocator.rs)","tool-arg")]),
    L([(" ","tool-ok"),("Read","tool-name"),("(src/renderer/buffer.rs)","tool-arg")]),
    '<div class="line"></div>',
    L([("Found 3 unbounded allocations in the render loop. The buffer pool","fg")]),
    L([("grows without limit on scene changes — each frame leaks ~4 KB.","fg")]),
    '<div class="line"></div>',
    L([(" ","tool-ok"),("Edit","tool-name"),("(src/renderer/buffer.rs) ","tool-arg"),("+31 -8","muted")]),
    L([(" ","tool-ok"),("Bash","tool-name"),("(cargo bench renderer -- --save-baseline main)","tool-arg")]),
    '<div class="line"></div>',
    L([("Memory stable after 10k frames. Peak RSS down from 1.4 GB to ","fg"),("312 MB","hl"),(".","fg")]),
]

PNG_SHOTS = [
    ("skynet",
     dict(ctx_pct=67.0, tok_in=35000, tok_out=7300, rl_5h_pct=48.0, rl_5h_reset=8000,
          model="Skynet 4.2.0", cwd="/var/skynet/defense-net/missile-command/launch",
          effort="max", cost=4.20, lines_added=847, lines_removed=0, duration_ms=8_400_000),
     CONTENT_SKYNET),
    ("normal",
     dict(ctx_pct=67.0, tok_in=55000, tok_out=9200, rl_5h_pct=45.0, rl_5h_reset=8400,
          effort="high", cost=2.15, lines_added=140, lines_removed=32, duration_ms=1_800_000),
     CONTENT_AUTH),
    ("critical",
     dict(ctx_pct=88.0, tok_in=23500, tok_out=4200, rl_5h_pct=52.0, rl_5h_reset=2700,
          rl_7d_pct=62.0, rl_7d_reset=259200, effort="medium", cwd="/var/skynet/defense-net/missile-command/skynet",
          cost=4.20, lines_added=610, lines_removed=145, duration_ms=2_520_000),
     CONTENT_RENDER),
    ("overlimit",
     dict(ctx_pct=101.0, tok_in=160000, tok_out=8000, rl_5h_pct=93.0, rl_5h_reset=900,
          effort="max", cwd="/tmp/demo-release",
          cost=14.75, lines_added=920, lines_removed=310, duration_ms=16_200_000),
     CONTENT_RENDER),
]

def generate_pngs():
    print("── PNG screenshots ──────────────────────────────")
    html_files = []
    for name, sl_args, content in PNG_SHOTS:
        raw = run_sl(**sl_args)
        plain = re.sub(r'\x1b\[[^m]*m', '', raw)
        print(f"  {name}: {plain}")
        title = ("claude — /var/skynet/defense-net/missile-command/launch"
                 if name == "skynet" else "claude — /tmp/demo-app")
        html = html_window(content, raw, title=title)
        tmp = f"/tmp/screenshot_{name}.html"
        with open(tmp, "w") as f: f.write(html)
        html_files.append((tmp, f"{SHOTS}/{name}.png"))

    # Screenshot the window element itself — symmetric, both rounded corners
    # intact, transparent outside the radius (no fixed clip to slice the edge).
    print("\n  Rendering...")
    render_shots(html_files, ".window", scale=2, wait=1200, viewport=(1260, 900))

# ── Statusline strips (compact, README-friendly) ─────────────────────────────────
# Just the bar in a self-contained rounded card — no terminal chrome, no fake
# conversation. Transparent rounded corners (omitBackground) so it sits cleanly
# on GitHub's light OR dark README background.

STRIP_CSS = """
@font-face {
  font-family:'HackNF';
  src:url('__FONT_URL__') format('truetype');
}
* { margin:0; padding:0; box-sizing:border-box; }
body { background: #101018; }
/* Transparent padded frame so the strip's drop shadow has room to render and
   isn't clipped by the element-screenshot bounding box. */
.stripwrap { display:inline-block; padding:22px 26px; background:transparent; }
.strip {
  display:inline-block;
  box-shadow:0 10px 30px rgba(0,0,0,0.45);
  /* Floor every card to the width of the widest real state (critical, with
     its weekly window) so all strips share ONE width. Shown at a single
     <img> width in the README, that keeps the font size identical across
     every strip and aligns their edges — without the old 1300px dead space.
     min-width (not width) still grows for any future longer state. */
  min-width:960px;
  background:#13141f;
  border:1px solid #2a2b3d;
  border-radius:8px;
  padding:16px 22px;
  font-family:'HackNF',monospace; font-size:14px; line-height:1.5;
  white-space:pre; color:#a9b1d6;
}
"""

# Reuse the PNG state definitions so strips and full shots never drift apart…
_PNG_STRIPS = [(n, a) for n, a, _ in PNG_SHOTS if n != "skynet"]

# …plus strip-only states that have no full-terminal counterpart: behaviours
# the full shots don't cover (calm green baseline, no git repo, no effort param).
_EXTRA_STRIPS = [
    ("green", dict(ctx_pct=18.0, tok_in=9000, tok_out=2000,
                   rl_5h_pct=12.0, rl_5h_reset=14400, effort="medium",
                   cwd="/tmp/demo-clean",
                   cost=0.35, lines_added=40, lines_removed=5, duration_ms=600_000)),
    ("nogit", dict(ctx_pct=48.0, tok_in=40000, tok_out=8000,
                   rl_5h_pct=30.0, rl_5h_reset=9000,
                   model="Claude Opus 4.8", effort="high", cwd="/tmp",
                   cost=1.05, lines_added=85, lines_removed=20, duration_ms=3_000_000)),
    ("noeffort", dict(ctx_pct=55.0, tok_in=50000, tok_out=9000,
                      rl_5h_pct=40.0, rl_5h_reset=7200,
                      model="Claude Haiku 4.5", cwd="/tmp/demo-behind",
                      cost=0.90, lines_added=60, lines_removed=15, duration_ms=2_400_000)),
    ("features", dict(ctx_pct=42.0, tok_in=35000, tok_out=6000,
                      rl_5h_pct=25.0, rl_5h_reset=12000,
                      model="Sonnet 5", effort="high",
                      cost=1.23, lines_added=321, lines_removed=87, duration_ms=2820000,
                      segments=["directory","git","context","rate-limits","model",
                                "cost","lines","duration","clock"])),
]

STRIP_SHOTS = _PNG_STRIPS + _EXTRA_STRIPS


def strip_html(sl_raw):
    spans = "".join(f'<span style="color:{c}">{esc(t)}</span>'
                    for c, t in parse_ansi(sl_raw))
    return (f'<!DOCTYPE html><html><head><meta charset="utf-8">'
            f'<style>{STRIP_CSS}</style></head>'
            f'<body><div class="stripwrap"><div class="strip">{spans}</div></div></body></html>').replace("__FONT_URL__", FONT_URL)


def generate_strips():
    print("── Statusline strips ────────────────────────────")
    html_files = []
    for name, sl_args in STRIP_SHOTS:
        raw = run_sl(**sl_args)
        plain = re.sub(r'\x1b\[[^m]*m', '', raw)
        print(f"  {name}: {plain}")
        tmp = f"/tmp/strip_{name}.html"
        with open(tmp, "w") as f: f.write(strip_html(raw))
        html_files.append((tmp, f"{SHOTS}/strip-{name}.png"))

    print("\n  Rendering static strips...")
    render_shots(html_files, ".stripwrap", scale=2, wait=800)

    # Feature chips
    print("\n── Feature chips ───────────────────────────────")
    render_feature_chips()

    # Color-state thumbnails
    print("\n── Color-state thumbnails ──────────────────────")
    render_color_thumbnails()

    # Segment pills — per-segment rendered cards
    print("\n── Segment pills ──────────────────────────────")
    render_segment_pills()


# ── Feature chips ───────────────────────────────────────────────────────────────

# Icon glyphs for each segment in SegmentKind::ALL order (from powerline.rs).
# Directory has no icon — just the label.
_CHIP_SEGMENTS = [
    # (kebab_name, label, icon_glyph)
    ("directory",  "Directory",   ""),
    ("git",        "Git",         "\ue0a0"),   # branch
    ("model",      "Model",       "\u25c8"),   # ◆
    ("context",    "Context",     "\U000f035b"),  # nf-md-chart-bell-curve-cumulative
    ("rate-limits","Rate Limits", "\U000f051f"),  # nf-fa-clock-o
    ("dev-context","Dev Context", "\U0000f126"),  # nf-fa-code-fork
    ("cost",       "Cost",        "$"),
    ("lines",      "Lines",       "\u2212"),   # − (matches the segment minus sign)
    ("duration",   "Duration",    "\U0000f2f2"),   # nf-fa-stopwatch
    ("burn",       "Burn",        "\u2197"),   # ↗
    ("clock",      "Clock",       "\U000f051f"),  # nf-fa-clock-o
]

CHIP_CSS = """
@font-face {
  font-family:'HackNF';
  src:url('__FONT_URL__') format('truetype');
}
* { margin:0; padding:0; box-sizing:border-box; }
body { background: transparent; }
.chip-grid {
  display:flex; flex-wrap:wrap; gap:10px;
  padding:12px;
}
.chip {
  display:inline-flex; align-items:center; gap:6px;
  padding:6px 12px;
  background:#1a1b2e; border:1px solid #2a2b3d;
  border-radius:6px;
  font-family:'HackNF',monospace; font-size:13px; line-height:1.4;
  color:#a9b1d6;
}
.chip .icon { font-size:14px; color:#7aa2f7; }
.chip .label { white-space:nowrap; }
"""

def render_feature_chips():
    rows = []
    for kebab, label, icon in _CHIP_SEGMENTS:
        icon_html = f'<span class="icon">{icon}</span>' if icon else ""
        rows.append(f'<div class="chip">{icon_html}<span class="label">{label}</span></div>')
    grid = "\n".join(rows)
    html = (f'<!DOCTYPE html><html><head><meta charset="utf-8">'
            f'<style>{CHIP_CSS}</style></head>'
            f'<body><div class="chip-grid">{grid}</div></body></html>').replace("__FONT_URL__", FONT_URL)
    tmp = "/tmp/chips.html"
    with open(tmp, "w") as f: f.write(html)

    loop = f"""
  const page = await browser.newPage({{ deviceScaleFactor:2 }});
  await page.goto("file://{tmp}");
  await page.waitForTimeout(600);
  await page.locator('.chip-grid').screenshot({{ path: '{SHOTS}/chips.png', omitBackground:true }});
  await page.close();
  console.log("Feature chips rendered");
"""
    ok = _run_playwright_js(loop)
    print(f"  chips.png {'rendered' if ok else 'render failed'}")


# ── Color-state thumbnails ──────────────────────────────────────────────────────


THUMB_CSS = """
@font-face {
  font-family:'HackNF';
  src:url('__FONT_URL__') format('truetype');
}
* { margin:0; padding:0; box-sizing:border-box; }
body { background: transparent; }
.thumb {
  display:inline-flex; align-items:center; gap:8px;
  padding:4px 0;
}
.label {
  font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;
  font-size:10px; line-height:1;
  padding:2px 6px; border-radius:3px;
  white-space:nowrap;
}
"""

_THUMB_STATES = [
    ("normal",    "Normal",    "#9ece6a", dict(ctx_pct=18.0, tok_in=9000, tok_out=2000,
                    rl_5h_pct=12.0, rl_5h_reset=14400, effort="medium",
                    cost=0.35, lines_added=40, lines_removed=5, duration_ms=600_000)),
    ("critical",  "Critical",  "#e0af68", None),
    ("overlimit", "Over limit","#f7768e", None),
]

def render_color_thumbnails():
    for name, label, color, sl_args in _THUMB_STATES:
        if sl_args is None:
            # Use the already-defined STRIP_SHOTS entry
            sl_args = next(a for n, a in STRIP_SHOTS if n == name)
        raw = run_sl(**sl_args)
        spans = "".join(f'<span style="color:{c}">{esc(t)}</span>'
                        for c, t in parse_ansi(raw))
        html = (f'<!DOCTYPE html><html><head><meta charset="utf-8">'
                f'<style>{THUMB_CSS}</style></head>'
                f'<body><div class="thumb">'
                f'<span style="font-family:\'HackNF\',monospace;font-size:12px;white-space:pre;color:#a9b1d6">{spans}</span>'
                f'<span class="label" style="color:{color};border:1px solid {color}">{label}</span>'
                f'</div></body></html>').replace("__FONT_URL__", FONT_URL)
        tmp = f"/tmp/thumb_{name}.html"
        with open(tmp, "w") as f: f.write(html)

        loop = f"""
  const page = await browser.newPage({{ deviceScaleFactor:2 }});
  await page.goto("file://{tmp}");
  await page.waitForTimeout(500);
  await page.locator('.thumb').screenshot({{ path: '{SHOTS}/thumb-{name}.png', omitBackground:true }});
  await page.close();
  console.log("Thumbnail {name} rendered");
"""
        ok = _run_playwright_js(loop)
        print(f"  thumb-{name}.png {'rendered' if ok else 'render failed'}")


# ── Segment pills ────────────────────────────────────────────────────────────────

_SEGMENT_PILLS_CSS = """
@font-face { font-family:'HackNF'; src:url('__FONT_URL__') format('truetype'); }
* { margin:0; padding:0; box-sizing:border-box; }
body { background: #0d1117; display: flex; justify-content: center; }
.page {
  width: 820px;
  display: flex; flex-direction: column; gap: 16px;
  background: #0d1117; padding: 24px;
}
.row {
  display: flex; gap: 16px;
}
.pill {
  background: #161b22; border: 1px solid #30363d;
  border-radius: 6px; padding: 8px 12px;
  display: flex; flex-direction: column; align-items: center; gap: 4px;
  flex: 1 1 auto;
}
.seg {
  font-family: 'HackNF', monospace; font-size: 13px; line-height: 1.4;
  white-space: pre;
}
.label {
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  font-size: 10px; color: #8b949e; font-weight: 500;
  letter-spacing: 0.4px;
}
"""

# Demo sample cache for the burn segment: without seeded samples it renders
# its "warming" state (a meaningless dim `↗ …`). Seeded via _seed_burn_cache().
_BURN_DEMO_TSV = "/tmp/claudebar-burn-demo.tsv"
_UPDATE_DEMO_CFG = "/tmp/claudebar-demo-config"

# All 11 segments (SegmentKind::ALL), each tagged with its row in the
# "justified flow" layout — width-homogeneous rows (2/2/2/5) so every row's
# pills flex to fill the container edge-to-edge. git needs a real repo — the
# skynet critical-state cwd isn't one, so it's pinned to demo-busy (diverged
# branch: ahead+behind+modified+untracked). dev-context needs worktree/pr/agent
# fields the other pills don't; burn needs a seeded sample cache to project a
# concrete ETA.
_PILLS = [
    ("directory",   "Directory", {}, 1),
    ("git",         "Git Branch", {"cwd": "/tmp/demo-busy"}, 1),
    ("model",       "Model & Effort", {}, 2),
    ("context",     "Context Window", {}, 2),
    ("dev-context", "Dev Context", {
        "worktree": "feature/render-cache",
        "pr_number": 342,
        "pr_review_state": "changes_requested",
        "agent_name": "reviewer",
    }, 3),
    ("rate-limits", "Rate Limits", {}, 3),
    ("lines",       "Lines Changed", {}, 4),
    ("cost",        "Cost", {}, 4),
    ("burn",        "Burn Rate", {"extra_env": {"CLAUDEBAR_BURN_FILE": _BURN_DEMO_TSV}}, 4),
    ("duration",    "Session Duration", {}, 4),
    ("clock",       "Clock", {}, 4),
    ("update-notice", "Update Notice",
     {"extra_env": {"XDG_CONFIG_HOME": _UPDATE_DEMO_CFG}}, 4),
]


def _seed_burn_cache(pct_now, rl_reset, target_eta):
    """Write linear burn samples (last 10 min, one per minute) so the burn
    segment's regression yields slope = (100-pct_now)/target_eta pct/sec —
    i.e. an ETA of ~target_eta seconds. Pick target_eta > 1.2 × rl_reset so
    the projection renders green (window resets with room to spare)."""
    now = int(time.time())
    slope = (100.0 - pct_now) / target_eta
    with open(_BURN_DEMO_TSV, "w") as f:
        for t in range(now - 600, now + 1, 60):
            f.write(f"{t}\t{pct_now - slope * (now - t):.3f}\t{now + rl_reset}\n")


def _seed_update_cache(version="2026.9.3"):
    """Write an update-check cache the update-notice pill can read. The stamp is
    in the future so the render path treats the check as fresh and spawns no
    background refresh while screenshots are being taken."""
    d = os.path.join(_UPDATE_DEMO_CFG, "claudebar")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "update-check.json"), "w") as f:
        f.write('{"checked_at":%d,"latest":"%s"}' % (int(time.time()) + 86400, version))


def _render_pills(entries, base_args):
    """Render each (kebab_name, label, arg_overrides) entry to a pill div,
    merging per-entry overrides onto the shared base args."""
    pills = []
    for seg_name, label, overrides in entries:
        raw = run_sl(**{**base_args, **overrides}, segments=[seg_name])
        if not raw:
            print(f"  WARNING: {seg_name} pill rendered empty")
            continue
        spans = "".join(f'<span style="color:{c}">{esc(t)}</span>'
                        for c, t in parse_ansi(raw))
        pills.append(f'<div class="pill">'
                     f'<div class="seg">{spans}</div>'
                     f'<div class="label">{label}</div>'
                     f'</div>')
    return pills


def render_segment_pills():
    """Render each of the 12 segments individually as a small pill-shaped
    card, laid out in 4 width-homogeneous rows (2/2/2/5) that each flex to
    fill the container edge-to-edge — no default/optional grouping or
    divider. Uses critical-state data for varied bar fills and git state."""
    critical_args = next(a for n, a in STRIP_SHOTS if n == "critical")
    # ETA 7000s (~1h56m) > 1.2 × the 2700s reset → green, concrete projection.
    _seed_burn_cache(critical_args["rl_5h_pct"], critical_args["rl_5h_reset"],
                     target_eta=7000)
    _seed_update_cache()

    rows = {}
    for seg_name, label, overrides, row in _PILLS:
        rows.setdefault(row, []).append((seg_name, label, overrides))

    row_html = "\n".join(
        f'<div class="row">{"".join(_render_pills(rows[row], critical_args))}</div>'
        for row in sorted(rows)
    )

    html = (f'<!DOCTYPE html><html><head><meta charset="utf-8">'
            f'<style>{_SEGMENT_PILLS_CSS}</style></head>'
            f'<body><div class="page">{row_html}</div></body></html>'
            ).replace("__FONT_URL__", FONT_URL)
    tmp = "/tmp/pills.html"
    with open(tmp, "w") as f:
        f.write(html)

    loop = f"""
  const page = await browser.newPage({{ deviceScaleFactor:2 }});
  await page.goto("file://{tmp}");
  await page.waitForTimeout(800);
  await page.locator('.page').screenshot({{ path: '{SHOTS}/segment-pills.png' }});
  await page.close();
  console.log("Segment pills rendered");
"""
    ok = _run_playwright_js(loop)
    print(f"  segment-pills.png {'rendered' if ok else 'render failed'}")
# ── Animated SVG ───────────────────────────────────────────────────────────────

SVG_W, SVG_LH = 820, 21
SVG_PAD_X, SVG_PAD_Y = 20, 10
SVG_TITLEBAR_H, SVG_STATUS_H = 38, 34
SVG_BOTTOM_PAD = 8
SVG_BG, SVG_BAR_BG, SVG_BORDER = "#1a1b2e", "#1f2035", "#2a2b3d"
SVG_FG = "#c0caf5"
SVG_C  = {"dim":"#565f89","muted":"#8a8a8a","green":"#9ece6a","purple":"#bb9af7","yellow":"#e0af68"}
# 'ClaudebarNF' is the Nerd Font embedded directly in the SVG (see embed_nerd_font)
# so the Powerline separators and segment icons render everywhere — including
# GitHub, which strips external font references. Without this the statusline
# glyphs fall back to tofu boxes in the rendered SVG.
FONT_MONO  = "font-family=\"'ClaudebarNF','SF Mono','Menlo',monospace\" font-size=\"13\""
FONT_SL    = "font-family=\"'ClaudebarNF','SF Mono','Courier New',monospace\" font-size=\"13\""
FONT_TITLE = "font-family=\"-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif\" font-size=\"11.5\""

def embed_nerd_font(chars):
    """Subset HackNerdFontMono to `chars` and return a base64 woff2 @font-face
    rule. Subsetting keeps the SVG small (only the glyphs actually used)."""
    from fontTools import subset
    ttf_in = os.path.join(NF_FONT_DIR, "HackNerdFontMono-Regular.ttf")
    out    = "/tmp/claudebar-nf-subset.woff2"
    opts   = subset.Options(flavor="woff2", desubroutinize=True,
                            layout_features=[], notdef_outline=True,
                            recalc_bounds=True, glyph_names=False)
    font = subset.load_font(ttf_in, opts)
    ss   = subset.Subsetter(options=opts)
    ss.populate(unicodes=sorted({ord(c) for c in chars}))
    ss.subset(font)
    subset.save_font(font, out, opts)
    b64 = base64.b64encode(open(out, "rb").read()).decode()
    return ("@font-face{font-family:'ClaudebarNF';font-style:normal;"
            f"font-weight:400;src:url(data:font/woff2;base64,{b64}) format('woff2');}}")

# A home-relative path so the statusline shows the `~/…` fish abbreviation as a
# feature (matches the titlebar) rather than the truncation-looking `/t/demo-app`.
SVG_CWD = f"{DEMO_HOME}/projects/demo-app"
SVG_TITLE = "claude — ~/projects/demo-app"

SVG_STATES = [
    ("normal",    67.0,  55000,  9200, 38.0, 12000, "Normal — all good"),
    ("warning",   72.0,  90000, 18000, 62.0,  6300, "Warning — context filling up"),
    ("critical",  88.0, 140000, 26000, 80.0,  2700, "Critical — rate limit approaching"),
    ("overlimit", 101.0,160000,  8000, 93.0,   900, "Over limit — context bar hidden"),
]
# The state caption is tinted to match its bar color so the demo teaches the
# green→yellow→red language instead of relying on a uniform grey label.
SVG_LABEL_COLOR = {"normal":"#9ece6a", "warning":"#e0af68",
                   "critical":"#f7768e", "overlimit":"#f7768e"}
SVG_LINES = [
    [("❯ ", SVG_C["purple"]), ("# refactor auth middleware to use JWT validation", SVG_C["dim"])],
    [],
    [(" ", SVG_C["green"]), ("Read", SVG_C["muted"]), ("(src/auth.rs)", SVG_C["dim"])],
    [(" ", SVG_C["green"]), ("Read", SVG_C["muted"]), ("(src/config/jwt.rs)", SVG_C["dim"])],
    [],
    [("Replacing DB-backed session validation with stateless JWT verification.", SVG_FG)],
    [("DB lookup is kept only for token revocation checks.", SVG_FG)],
    [],
    [(" ", SVG_C["green"]), ("Edit", SVG_C["muted"]), ("(src/auth.rs) ", SVG_C["dim"]), ("+47 -23", SVG_C["muted"])],
    [(" ", SVG_C["green"]), ("Edit", SVG_C["muted"]), ("(src/config/jwt.rs) ", SVG_C["dim"]), ("+12 -4", SVG_C["muted"])],
    [(" ", SVG_C["green"]), ("Bash", SVG_C["muted"]), ("(cargo test middleware -- --nocapture)", SVG_C["dim"])],
    [],
    [("All 14 tests pass. Set ", SVG_FG), ("JWT_SECRET", SVG_C["yellow"]), (" env var before deploying.", SVG_FG)],
]

def generate_svg():
    print("── Animated SVG ─────────────────────────────────")
    CYCLE, FADE = 16.0, 0.4
    N = len(SVG_STATES)
    HOLD = CYCLE / N

    # SMIL <animate>, NOT CSS @keyframes: GitHub serves README SVGs inside an
    # <img>, where CSS animations never run (the statusline would freeze blank at
    # its base opacity). SMIL animations DO run in <img>, so the demo actually
    # plays on GitHub. Returns the per-state opacity timeline as keyTimes/values.
    def smil(i):
        s = i * HOLD / CYCLE
        e = (i + 1) * HOLD / CYCLE
        f = FADE / CYCLE
        if i == 0:
            kt, vals = [0.0, e - f, e, 1.0], [1, 1, 0, 0]
        elif e >= 1.0:
            kt, vals = [0.0, s - f, s, e - f, 1.0], [0, 0, 1, 1, 0]
        else:
            kt, vals = [0.0, s - f, s, e - f, e, 1.0], [0, 0, 1, 1, 0, 0]
        kt_s = ";".join(f"{x:.4f}" for x in kt)
        v_s = ";".join(str(v) for v in vals)
        return (f'<animate attributeName="opacity" values="{v_s}" keyTimes="{kt_s}" '
                f'dur="{CYCLE}s" repeatCount="indefinite"/>')

    NL = len(SVG_LINES)
    SL_GAP = 14  # breathing room between the last transcript line and the statusline
    sep_y = SVG_TITLEBAR_H + SVG_PAD_Y + NL * SVG_LH + SL_GAP
    TH = sep_y + SVG_STATUS_H + SVG_BOTTOM_PAD
    sl_y  = sep_y + SVG_STATUS_H - 8
    lbl_y = sep_y + 13

    state_data = []
    for label, ctx, ti, to, rl, ri, lbl_text in SVG_STATES:
        raw = run_sl(ctx, ti, to, rl, ri, cwd=SVG_CWD)
        spans = parse_ansi(raw)
        state_data.append((label, spans, lbl_text))
        print(f"  {label}: {re.sub(chr(27)+r'[^m]*m','',raw)}")

    # Every character that appears in mono text — used to subset the embedded font.
    glyph_chars = set()
    for parts in SVG_LINES:
        for t, _ in parts: glyph_chars |= set(t)
    for _, spans, _ in state_data:
        for _, t in spans: glyph_chars |= set(t)

    o = []
    o.append(f'<svg xmlns="http://www.w3.org/2000/svg" width="{SVG_W}" height="{TH}" viewBox="0 0 {SVG_W} {TH}" role="img" aria-label="claudebar statusline demo">')
    o.append('<title>claudebar — animated statusline demo</title>')
    o.append('<desc>A Claude Code statusline cycling through normal, warning, '
             'critical, and over-limit states with live context and rate-limit bars.</desc>')
    o.append(f'<defs><style>{embed_nerd_font(glyph_chars)}</style>')
    o.append(f'<clipPath id="win"><rect width="{SVG_W}" height="{TH}" rx="10"/></clipPath></defs>')
    o.append(f'<rect width="{SVG_W}" height="{TH}" rx="10" fill="{SVG_BORDER}"/>')
    o.append('<g clip-path="url(#win)">')
    o.append(f'<rect width="{SVG_W}" height="{TH}" fill="{SVG_BG}"/>')
    o.append(f'<rect width="{SVG_W}" height="{SVG_TITLEBAR_H}" fill="{SVG_BAR_BG}"/>')
    o.append(f'<rect y="{SVG_TITLEBAR_H-1}" width="{SVG_W}" height="1" fill="#16172a"/>')
    for i,col in enumerate(["#ff5f57","#febc2e","#28c840"]):
        o.append(f'<circle cx="{20+i*20}" cy="{SVG_TITLEBAR_H//2}" r="6" fill="{col}"/>')
    o.append(f'<text x="{SVG_W//2}" y="{SVG_TITLEBAR_H//2+4}" text-anchor="middle" {FONT_TITLE} fill="#8a8a8a">{esc(SVG_TITLE)}</text>')
    # The transcript is dimmed so the statusline — the actual product — is the
    # focal point rather than competing with the conversation above it.
    o.append('<g opacity="0.5">')
    for i,parts in enumerate(SVG_LINES):
        if not parts: continue
        y = SVG_TITLEBAR_H + SVG_PAD_Y + (i+1)*SVG_LH
        inner = "".join(f'<tspan fill="{c}">{esc(t)}</tspan>' for t,c in parts)
        o.append(f'<text x="{SVG_PAD_X}" y="{y}" {FONT_MONO}>{inner}</text>')
    o.append('</g>')
    o.append(f'<rect x="0" y="{sep_y}" width="{SVG_W}" height="1" fill="#33344a"/>')
    o.append(f'<rect x="0" y="{sep_y+1}" width="{SVG_W}" height="{SVG_STATUS_H}" fill="#13141f"/>')
    # State 0 gets base opacity:1 so the statusline is visible even if a renderer
    # ignores SMIL entirely; the others start hidden and the <animate> drives them.
    for i,(label,spans,lbl_text) in enumerate(state_data):
        op = 1 if i == 0 else 0
        o.append(f'<text x="{SVG_W-SVG_PAD_X}" y="{lbl_y}" text-anchor="end" {FONT_TITLE} fill="{SVG_LABEL_COLOR[label]}" opacity="{op}">{esc(lbl_text)}{smil(i)}</text>')
    for i,(label,spans,_) in enumerate(state_data):
        op = 1 if i == 0 else 0
        ts = "".join(f'<tspan fill="{c}">{esc(t)}</tspan>' for c,t in spans)
        o.append(f'<text x="{SVG_PAD_X}" y="{sl_y}" {FONT_SL} xml:space="preserve" opacity="{op}">{ts}{smil(i)}</text>')
    o.append('</g></svg>')

    out_path = os.path.join(SHOTS, "animated.svg")
    svg = "\n".join(o)
    with open(out_path, "w") as f: f.write(svg)
    print(f"  Written {len(svg)} bytes → {out_path}")

# ── Main ───────────────────────────────────────────────────────────────────────

os.makedirs(SHOTS, exist_ok=True)
if MODE in ("all", "--png"):
    generate_pngs()
if MODE in ("all", "--strips"):
    generate_strips()
if MODE in ("all", "--svg"):
    generate_svg()
if MODE == "--pills":
    render_segment_pills()
