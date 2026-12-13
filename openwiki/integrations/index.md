# Files

- [Claude Code hook integration (statusLine)](claude-code-hook.md) - How claudebar plugs into Claude Code as a statusLine hook — the settings.json wiring produced by setup, the stdin session-JSON contract with its forgiving Coerce parse, and the runtime constraints of the per-turn render hot path.
- [Plain-text float readout](float-readout.md) - How claudebar emits a one-line ANSI-free status summary to ~/.claude/claudebar-float.txt on each live render — the ASCII-style, color-stripped, best-effort seam for piping the status line to tmux, a terminal status bar, or a menu-bar app.
