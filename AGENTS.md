# claudebar agent guide

claudebar is a Rust statusline renderer for Claude Code. Follow `CONTRIBUTING.md`
for development, validation, and commit rules; security reports go through
`SECURITY.md`, not public issues.

<!-- OPENWIKI:START -->

## OpenWiki

This repository has a generated `openwiki/` evidence index. It is optional just-in-time context, not required startup reading.

- Do not enumerate, preload, or search wikis at task start. Use retrieval when the user asks for it, when unfamiliar architecture or dependency behavior materially affects the task, or when source inspection leaves an important uncertainty. Stop once the question is grounded.
- When those conditions apply and OpenWiki retrieval tools are available, use `openwiki_search` for just-in-time context and `openwiki_read` for the relevant complete sections. If search returns `workspace_required`, ask which listed workspace to use and retry with its ID.
- Use `openwiki_list_workspaces` or `openwiki_list_wikis` when workspace membership itself needs to be discovered.
- If the retrieval tools are unavailable, read `openwiki/quickstart.md` and follow its links to the relevant pages.
- Treat source code and tests as authoritative. A brief's unknowns and review items are verification gaps, not automatic requirements.
- Prefer the narrowest quiet validation that proves the changed behavior. Preserve complete failure output.

Use the repository's documented maintenance process to refresh generated pages after source changes. Check its configuration and completed runs before relying on automatic updates. Do not hand-edit generated OpenWiki pages unless explicitly asked; prefer updating source code/docs and letting OpenWiki regenerate.

<!-- OPENWIKI:END -->

OpenWiki is maintained locally only; there is no CI refresh workflow. See
`OPENWIKI.md` for the setup and `openwiki/INSTRUCTIONS.md` for the repo brief;
check `openwiki/.last-update.json` before trusting the wiki's freshness.

## Agent conventions

- Issues and specs: GitHub via `gh`; see `docs/agents/issue-tracker.md`.
- Triage labels: see `docs/agents/triage-labels.md`.
- Domain docs: `GLOSSARY.md` and `docs/adr/` are optional/lazy and currently
  absent; see `docs/agents/domain.md` when present.
