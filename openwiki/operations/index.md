# Files

- [CI and release pipeline](ci-and-release.md) - How claudebar gets from a merged PR to a published release — the Cargo.toml-as-source-of-truth CalVer ritual, the GitHub Actions that build, gate, tag, build-with-cargo-dist, repackage to npm, and verify installs, and the deny-by-default security posture behind tags, releases, and tokens.
- [Install methods and distribution](install-and-distribution.md) - Every way claudebar gets onto a machine — install.sh (curl | bash), Homebrew tap, mise, and the npm/pnpm wrapper plus per-platform packages — and what SHA256 + build-provenance verification each performs, plus the cargo-dist assets they all consume.
