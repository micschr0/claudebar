# OpenWiki Brief

- **Purpose:** Maintain a technical wiki for contributors and coding agents working on claudebar.
- **Scope:** Document the Rust status-line core (`src/`, `tests/`, `Cargo.toml`), its configuration, themes/styles, TUI, Claude Code hook integration, update path, and how releases and installers are built and distributed. Treat `docs/` (website), `scripts/`, `video/`, `screenshots/`, and `assets/` as out of scope; `.openwikiignore` enforces this.
- **Audience:** Engineers changing claudebar, not end-user marketing.
- **Structure:** Keep the existing hierarchical page layout unless source changes warrant a new page. Preserve `quickstart.md` as the task-routing entry point and keep cross-page links current.
- **Evidence:** Ground substantive claims in current source, tests, and manifests with line-level citations. Prefer `src/` and `tests/` over generated pages or website prose.
- **Language:** Write all generated wiki prose and human-readable frontmatter in English (`en`); keep code identifiers, paths, commands, and URLs unchanged.
- **Maintenance:** Refresh locally through the OpenWiki skill/MCP lifecycle and commit the resulting `openwiki/` diff. Never add scheduled CI workflows, automated wiki PRs, or OpenRouter credentials.
