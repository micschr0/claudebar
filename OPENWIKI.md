# OpenWiki Operations

How the checked-in `openwiki/` wiki is maintained locally, and what goes wrong.

## Local only, never in CI

The wiki is generated and updated only in the local OpenCode environment through the OpenWiki MCP server and skill, using the runtime model (`host-agent/opencode`). The generated `openwiki/` tree is committed to git like any other documentation; there is no scheduled or automatic CI workflow.

- Do not add `.github/workflows/openwiki-update.yml` or any other automated wiki refresh or PR job.
- Do not configure OpenRouter, an `OPENROUTER_API_KEY` repository secret, or CI model credentials. OpenRouter calls are off limits: the account is empty and paid reruns are unwanted. Ignore any ambient key in the sandbox environment; only the runtime model is used.
- `openwiki --init` (and the MCP lifecycle with `mode: "init"`) recreates `.github/workflows/openwiki-update.yml` when it is missing. Prefer `update` for maintenance; if `init` is ever used, delete the workflow again before committing.

## Local installation

Everything lives on persistent local paths outside the repository:

- Node package: `/home/agent/.local/share/opencode/openwiki` with `package.json` and `package-lock.json` pinning `openwiki` 0.10.1, `mermaid` 12.4.1, and `jsdom` 30.1.3. The two optional peers satisfy OpenWiki's peer ranges and enable Mermaid diagram validation.
- MCP entry: `~/.config/opencode/opencode.json` starts `.../node_modules/.bin/openwiki mcp --host opencode` with:
  - `OPENWIKI_CONFIG_DIR=/home/agent/.local/share/opencode/openwiki-state`
  - `OPENWIKI_TELEMETRY_DISABLED=1`
  - `OPENWIKI_PRESERVE_LAYOUT=true` — keeps the existing page layout across updates.
- Skill: `~/.config/opencode/skills/openwiki/SKILL.md`.
- `openwiki integrations list` reports OpenCode as `modified` because of those extra environment variables; that is expected.

The standalone CLI is not configured with a model provider (`OPENWIKI_PROVIDER` is unset and no provider `.env` exists under the OpenWiki config directory). Host-driven runs do not need one: the OpenCode agent calls the `openwiki_*` MCP lifecycle tools and researches/writes pages with its own repository tools.

## Refreshing the wiki

1. Ask the local OpenCode agent to update this repository's OpenWiki (the `openwiki` skill).
2. The agent calls `openwiki_begin` (`mode: "update"`), submits a plan, completes each page job with `openwiki_submit_page`, and finishes with `openwiki_finish`.
3. Review the working-tree diff under `openwiki/` (pages, `.claims/`, `.page-manifest.json`, `.last-update.json`) and commit it locally.

Notes:

- `--update` reads the baseline git head in `openwiki/.last-update.json` and refreshes only affected pages and Claims; a clean update can skip model work.
- `--init` replaces the generated wiki while preserving `openwiki/INSTRUCTIONS.md`, the user-authored brief. Do not use it for routine updates.
- Give a run a long timeout and do not kill it mid-run; interrupted runs can leave partial state. Check `openwiki/.last-update.json` (`status`, `gitHead`, `language`) before trusting that the wiki matches `HEAD`.
- Output language is English (`en`).

## Repository configuration

- `.openwikiignore` limits the corpus to the Rust core, tests, and install/distribution/release surfaces while excluding website/media/scripts plus local build/cache state. Matching paths are hidden from discovery and may not be cited as Claim evidence.
- `openwiki/INSTRUCTIONS.md` is the repo-specific brief covering audience, scope, structure, evidence, and language rules. OpenWiki treats it as control metadata, not a generated page.
- OpenWiki refreshes the managed block between `<!-- OPENWIKI:START -->` and `<!-- OPENWIKI:END -->` in `AGENTS.md` on each run; keep project-specific instructions outside those markers.

## Gotchas

- A 402 from a provider can surface misleadingly as `Repository planning worker exited without submit_plan` from `dist/agent/repository-runner.js`. If that happens, check provider balance and quota before diagnosing a planner bug. OpenRouter remains off limits.
- The old OpenRouter/CLI cost figures are obsolete: local host-driven updates use the runtime model and need no paid OpenWiki API key.
