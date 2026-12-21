# claudebar

**A powerline statusline for Claude Code: segments, themes, and a live TUI configurator in a single native binary.**

This is the npm distribution package for [claudebar](https://github.com/micschr0/claudebar).
It installs the prebuilt native binary for your platform and exposes it on your `PATH` as `claudebar`.

## Install

```bash
npm install -g @micschr0/claudebar
```

pnpm (or Yarn/Bun) works too: pnpm reads the same npm-registry
`optionalDependencies` and selects the right platform package via `os`/`cpu`:

```bash
pnpm add -g @micschr0/claudebar
```

Then wire it into Claude Code:

```bash
claudebar setup
```

The native binary is shipped prebuilt in the matching
`@micschr0/claudebar-<platform>` optional dependency; no postinstall download is
performed. The `claudebar` command itself is a small Node launcher
(`bin/claudebar.js`, requiring Node.js 14 or newer) that resolves the package for
your platform and executes its binary.

Because the launcher runs through Node, Node must remain available on `PATH`
wherever `claudebar` is invoked — including Claude Code hooks created by
`claudebar setup`.

## Support

- macOS (Intel x64, Apple silicon arm64)
- Linux (x64, arm64 — musl builds)

Other install methods (Homebrew, mise, `install.sh`) and full documentation:
<https://github.com/micschr0/claudebar>
