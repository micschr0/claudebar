# Security Policy

## Supported Versions

claudebar uses [CalVer](https://calver.org/) (`YYYY.M.D`) with no maintained
LTS branches. Only the latest published release receives security fixes.

| Version                | Supported          |
| ---------------------- | ------------------ |
| Latest published release | :white_check_mark: |
| Older releases         | :x:                |

## Reporting a Vulnerability

Do not open a public GitHub issue for security vulnerabilities. Instead, use
GitHub's private reporting flow:
[Report a vulnerability](https://github.com/micschr0/claudebar/security/advisories/new).

Include:

- A description of the vulnerability and its impact.
- Reproduction steps. For render-pipeline issues, a minimal JSON input in the
  style of `fixtures/*.json` is the fastest repro path.
- The affected version (`claudebar --version`).

claudebar is solo-maintained. Expect a best-effort acknowledgment within a
few days — there is no formal SLA.

## Verifying a release

The release workflow attempts to attach a [GitHub artifact
attestation](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations)
to each `claudebar-*.tar.gz`. Attestation generation is best-effort and may be
absent if GitHub's attestation service failed during the release; the SHA256
checksum files remain mandatory.

When an attestation is present, verify it was signed by this repository's
release workflow specifically (not just any workflow in the repo):

```bash
gh attestation verify claudebar-x86_64-unknown-linux-musl.tar.gz \
  --repo micschr0/claudebar \
  --signer-workflow micschr0/claudebar/.github/workflows/release.yml
```

Replace the archive name with another target triple, e.g.
`claudebar-aarch64-apple-darwin.tar.gz`. `install.sh` runs this check
automatically when `gh` is installed and authenticated; when `gh` is absent or
verification fails, install continues with a warning after the mandatory SHA256
check.

Attestations cover the GitHub Release archives. npm/pnpm installs are covered
by npm registry integrity for the published package tarballs; the npm release
workflow does not re-verify the release archive attestations before repackaging.

Provenance verification is available via `install.sh` or the manual `gh
attestation verify` command — it does **not** apply to Homebrew installs, which
are limited to the formula's SHA256 checksum (`HOMEBREW_VERIFY_ATTESTATIONS`
only covers `homebrew/core` bottles, not third-party taps).
