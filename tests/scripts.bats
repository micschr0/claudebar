#!/usr/bin/env bats
# Bats coverage for the scripts/ tooling: shell syntax checks, the fail-fast
# guard contracts of gen-gallery.sh, and changelog splicing. Runtime behavior
# of gen_terminal_gifs.sh (needs asciinema/agg/tmux/Nerd Fonts) is intentionally
# not exercised here.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
  SCRIPTS="$REPO_ROOT/scripts"
}

setup_fake_release() {
  local root=$1 version=$2 tmp assets target archive src digest
  tmp="$root/fake-release"
  assets="$tmp/assets"
  mkdir -p "$tmp/bin" "$assets"
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=x86_64-unknown-linux-musl ;;
    Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Darwin-arm64) target=aarch64-apple-darwin ;;
  esac
  archive="claudebar-$target.tar.gz"
  src="$tmp/src/claudebar-$target"
  mkdir -p "$src"
  printf '#!/usr/bin/env bash\necho "claudebar %s"\n' "$version" > "$src/claudebar"
  chmod +x "$src/claudebar"
  tar -czf "$assets/$archive" -C "$tmp/src" "claudebar-$target"
  if command -v sha256sum >/dev/null 2>&1; then
    digest=$(sha256sum "$assets/$archive" | awk '{print $1}')
  else
    digest=$(shasum -a 256 "$assets/$archive" | awk '{print $1}')
  fi
  printf '%s *%s\n' "$digest" "$archive" > "$assets/$archive.sha256"
  : > "$tmp/npm.log"

  cat > "$tmp/bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ "${GH_HOST:-}" == "github.com" ]] || exit 1
args="$*"
case "$1 $2" in
  "release view")
    [[ "$args" == *"-R micschr0/claudebar"* ]] || exit 1
    [[ "$args" == *"--json isPrerelease,assets"* ]] || exit 1
    printf '%s\n' "${FAKE_PRERELEASE:-true}"
    printf '%s\n' \
      claudebar-aarch64-apple-darwin.tar.gz \
      claudebar-aarch64-apple-darwin.tar.gz.sha256 \
      claudebar-aarch64-unknown-linux-musl.tar.gz \
      claudebar-aarch64-unknown-linux-musl.tar.gz.sha256 \
      claudebar-x86_64-apple-darwin.tar.gz \
      claudebar-x86_64-apple-darwin.tar.gz.sha256 \
      claudebar-x86_64-unknown-linux-musl.tar.gz \
      claudebar-x86_64-unknown-linux-musl.tar.gz.sha256 \
      sha256.sum
    ;;
  "release download")
    [[ "$args" == *"-R micschr0/claudebar"* ]] || exit 1
    dir=""
    while [[ $# -gt 0 ]]; do
      if [[ "$1" == "--dir" ]]; then dir=$2; shift 2; else shift; fi
    done
    cp "$FAKE_ASSETS"/claudebar-*.tar.gz "$FAKE_ASSETS"/claudebar-*.tar.gz.sha256 "$dir/"
    ;;
  "attestation verify")
    [[ "$args" == *"--repo micschr0/claudebar"* ]] || exit 1
    [[ "$args" == *"--signer-workflow micschr0/claudebar/.github/workflows/release.yml"* ]] || exit 1
    if [[ "${FAKE_ATTESTATION:-success}" == failure ]]; then
      echo "no attestation found" >&2
      exit 1
    fi
    echo "verified"
    ;;
  "run list")
    [[ "$args" == *"-R micschr0/claudebar"* ]] || exit 1
    [[ "$args" == *"--workflow=verify-install.yml"* ]] || exit 1
    [[ "$args" == *"--event release --branch $FAKE_VERSION"* ]] || exit 1
    printf '%s\n' "${FAKE_RELEASE_CONCLUSION:-success}"
    ;;
  "api --paginate")
    [[ "$args" == *"repos/micschr0/claudebar/actions/workflows/verify-install.yml/runs?event=workflow_dispatch&branch=main"* ]] || exit 1
    if [[ -n "${FAKE_RUNS_FILE:-}" ]]; then
      cat "$FAKE_RUNS_FILE"
    elif [[ -n "${FAKE_RUNS:-}" ]]; then
      printf '%s\n' "$FAKE_RUNS"
    else
      printf '%s\n' '[{"workflow_runs":[]}]'
    fi
    ;;
  *) exit 1 ;;
esac
EOF
  cat > "$tmp/bin/npm" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
args="$*"
[[ "$args" == *"--registry=https://registry.npmjs.org"* ]] || exit 1
[[ "$args" == *"--@micschr0:registry=https://registry.npmjs.org"* ]] || exit 1
for arg in "$@"; do
  if [[ "$arg" == @micschr0/claudebar* ]]; then
    pkg="${arg%@$FAKE_VERSION}"
    printf '%s\n' "$pkg" >> "$FAKE_NPM_LOG"
  fi
done
case "$args" in
  *"@micschr0/claudebar"*) ;;
  *) exit 1 ;;
esac
if [[ "$args" == *"dist-tags --json"* ]]; then
  if [[ -n "${FAKE_BETA_TAG:-}" ]]; then
    beta=$FAKE_BETA_TAG
  elif [[ "$FAKE_VERSION" == *-beta.* ]]; then
    beta=$FAKE_VERSION
  else
    beta=2026.12.21-beta.1
  fi
  if [[ "$args" == *"-linux-arm64"* ]]; then
    beta="${FAKE_LINUX_ARM64_BETA_TAG:-$beta}"
  fi
  printf '{"beta":"%s","latest":"%s"}\n' "$beta" "${FAKE_LATEST_TAG:-2026.12.4}"
elif [[ "$args" == *"@$FAKE_VERSION version"* ]]; then
  printf '%s\n' "$FAKE_VERSION"
else
  exit 1
fi
EOF
  chmod +x "$tmp/bin/gh" "$tmp/bin/npm"
  export PATH="$tmp/bin:$PATH"
  export FAKE_ASSETS="$assets" FAKE_VERSION="$version" FAKE_NPM_LOG="$tmp/npm.log"
}

@test "syntax check: bash -n gen-gallery.sh" {
  run bash -n "$SCRIPTS/gen-gallery.sh"
  [ "$status" -eq 0 ]
}

@test "syntax check: bash -n gen_terminal_gifs.sh" {
  run bash -n "$SCRIPTS/gen_terminal_gifs.sh"
  [ "$status" -eq 0 ]
}

@test "syntax check: bash -n check_docs_links.sh" {
  run bash -n "$SCRIPTS/check_docs_links.sh"
  [ "$status" -eq 0 ]
}

@test "check_docs_links fails clearly when lychee is missing" {
  run env PATH="/usr/bin:/bin" bash "$SCRIPTS/check_docs_links.sh" "$BATS_TEST_TMPDIR"
  [ "$status" -eq 1 ]
  [[ "$output" == *"lychee 0.24.2"* ]]
}

@test "gen-gallery fails fast when the binary is missing" {
  run env CLAUDEBAR_BIN="/nonexistent/claudebar" bash "$SCRIPTS/gen-gallery.sh"
  [ "$status" -eq 1 ]
  [[ "$output" == *"binary not found"* ]]
}

@test "gen-gallery fails when no themes parse from \`list\`" {
  fake_bin="$(mktemp)"
  printf '#!/usr/bin/env bash\necho garbage\n' > "$fake_bin"
  chmod +x "$fake_bin"
  run env CLAUDEBAR_BIN="$fake_bin" bash "$SCRIPTS/gen-gallery.sh"
  rm -f "$fake_bin"
  [ "$status" -eq 1 ]
  [[ "$output" == *"no themes parsed"* ]]
}

@test "splice_changelog inserts release after Unreleased and cleans Unreleased bullets" {
  tmp="$BATS_TEST_TMPDIR"
  cat > "$tmp/changelog.md" <<'EOF'
# Changelog

<!-- next-release -->

## [Unreleased]

### Fixed
- Keep unreleased fix
- Ship fix (#1)

### Removed
- Ship removed item (#2)

### Documentation
- Keep unreleased doc

## [2026.10.1](https://example.test/compare/2026.9.1...2026.10.1)

### Fixed
- Older fix
EOF
  cat > "$tmp/section.md" <<'EOF'
## [2026.11.1](https://example.test/compare/2026.10.1...2026.11.1)

### Fixed
- Ship fix (#1)

### Removed
- Ship removed item (#2)

### Added
- New item (#3)
EOF
  cat > "$tmp/expected.md" <<'EOF'
# Changelog

<!-- next-release -->

## [Unreleased]

### Fixed
- Keep unreleased fix

### Documentation
- Keep unreleased doc

## [2026.11.1](https://example.test/compare/2026.10.1...2026.11.1)

### Fixed
- Ship fix (#1)

### Removed
- Ship removed item (#2)

### Added
- New item (#3)

## [2026.10.1](https://example.test/compare/2026.9.1...2026.10.1)

### Fixed
- Older fix
EOF
  run python3 "$SCRIPTS/splice_changelog.py" "$tmp/section.md" "$tmp/changelog.md"
  [ "$status" -eq 0 ]
  diff -u "$tmp/expected.md" "$tmp/changelog.md"
}

@test "splice_changelog falls back to the marker when Unreleased is absent" {
  tmp="$BATS_TEST_TMPDIR"
  cat > "$tmp/changelog.md" <<'EOF'
# Changelog

<!-- next-release -->

## [2026.10.1](https://example.test/compare/2026.9.1...2026.10.1)

### Fixed
- Older fix
EOF
  cat > "$tmp/section.md" <<'EOF'
## [2026.11.1](https://example.test/compare/2026.10.1...2026.11.1)

### Added
- New item (#3)
EOF
  run python3 "$SCRIPTS/splice_changelog.py" "$tmp/section.md" "$tmp/changelog.md"
  [ "$status" -eq 0 ]
  marker_line="$(grep -n '^<!-- next-release -->$' "$tmp/changelog.md" | cut -d: -f1)"
  new_line="$(grep -n '^## \[2026\.11\.1\]' "$tmp/changelog.md" | cut -d: -f1)"
  old_line="$(grep -n '^## \[2026\.10\.1\]' "$tmp/changelog.md" | cut -d: -f1)"
  [ "$marker_line" -lt "$new_line" ]
  [ "$new_line" -lt "$old_line" ]
}

@test "splice_changelog keeps the first duplicate version heading and drops its body" {
  tmp="$BATS_TEST_TMPDIR"
  cat > "$tmp/changelog.md" <<'EOF'
# Changelog

<!-- next-release -->

## [Unreleased]

## [2026.10.1](https://example.test/first)

### Fixed
- Older fix

## [2026.10.1](https://example.test/duplicate)

### Fixed
- Duplicate body

## [2026.9.1](https://example.test/older)

### Fixed
- Oldest body
EOF
  cat > "$tmp/section.md" <<'EOF'
## [2026.11.1](https://example.test/compare/2026.10.1...2026.11.1)

### Added
- New item (#3)
EOF
  run python3 "$SCRIPTS/splice_changelog.py" "$tmp/section.md" "$tmp/changelog.md"
  [ "$status" -eq 0 ]
  [ "$(grep -c '^## \[2026\.10\.1\]' "$tmp/changelog.md")" -eq 1 ]
  grep -q '^## \[2026\.10\.1\](https://example.test/first)$' "$tmp/changelog.md"
  ! grep -q 'example.test/duplicate' "$tmp/changelog.md"
  ! grep -q 'Duplicate body' "$tmp/changelog.md"
  grep -q '^## \[2026\.9\.1\](https://example.test/older)$' "$tmp/changelog.md"
  grep -q '^- Oldest body$' "$tmp/changelog.md"
}

@test "splice_changelog fails clearly on missing marker or malformed section" {
  tmp="$BATS_TEST_TMPDIR"
  printf '## [2026.10.1]\n- old\n' > "$tmp/changelog.md"
  printf '## [2026.11.1]\n### Fixed\n- new\n' > "$tmp/section.md"
  run python3 "$SCRIPTS/splice_changelog.py" "$tmp/section.md" "$tmp/changelog.md"
  [ "$status" -ne 0 ]
  [[ "$output" == *"next-release"* ]]

  printf '# Changelog\n\n<!-- next-release -->\n' > "$tmp/changelog.md"
  printf '### Fixed\n- new\n' > "$tmp/section.md"
  run python3 "$SCRIPTS/splice_changelog.py" "$tmp/section.md" "$tmp/changelog.md"
  [ "$status" -ne 0 ]
  [[ "$output" == *"heading"* ]]
}

@test "release_verify accepts a fully published beta via script entry point" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -eq 0 ]
  [[ "$output" == *"provenance verified"* ]]
  [[ "$output" == *"release-verify: 2026.12.22-beta.1 OK"* ]]
  [ "$(sort -u "$FAKE_NPM_LOG" | wc -l | tr -d ' ')" -eq 5 ]
  grep -qx '@micschr0/claudebar-linux-arm64' "$FAKE_NPM_LOG"
}

@test "release_verify accepts a stable release via script entry point" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.24
  export FAKE_PRERELEASE=false FAKE_LATEST_TAG=2026.12.24
  run bash "$SCRIPTS/release_verify.sh" 2026.12.24
  [ "$status" -eq 0 ]
  [[ "$output" == *"release-verify: 2026.12.24 OK"* ]]
}

@test "release_verify rejects a checksum file that names another archive" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  checksum_file=$(find "$BATS_TEST_TMPDIR/fake-release/assets" -name '*.sha256')
  digest=$(awk '{print $1}' "$checksum_file")
  printf '%s *other.tar.gz\n' "$digest" > "$checksum_file"
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -ne 0 ]
  [[ "$output" == *"checksum file has no entry"* ]]
}

@test "release_verify rejects a mismatched platform npm beta dist-tag" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_BETA_TAG=2026.12.28-beta.1
  export FAKE_LINUX_ARM64_BETA_TAG=2026.12.22-beta.0
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -ne 0 ]
  [[ "$output" == *"npm beta dist-tag for @micschr0/claudebar-linux-arm64 is 2026.12.22-beta.0; expected 2026.12.22-beta.1 or newer"* ]]
}

@test "release_verify accepts an npm backfill when a newer beta owns the channel" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_BETA_TAG=2026.12.28-beta.1
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -eq 0 ]
  [[ "$output" == *"release-verify: 2026.12.22-beta.1 OK"* ]]
}

@test "release_verify rejects a newer beta under npm latest for a stable release" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.24
  export FAKE_PRERELEASE=false FAKE_LATEST_TAG=2026.12.28-beta.1
  run bash "$SCRIPTS/release_verify.sh" 2026.12.24
  [ "$status" -ne 0 ]
  [[ "$output" == *"npm latest dist-tag for @micschr0/claudebar is not stable: 2026.12.28-beta.1"* ]]
}

@test "release_verify rejects a stable version under npm beta" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_BETA_TAG=2026.12.22
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -ne 0 ]
  [[ "$output" == *"npm beta dist-tag for @micschr0/claudebar is not a beta version: 2026.12.22"* ]]
}

@test "release_verify accepts a manual verify-install success on main for the tag" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_RELEASE_CONCLUSION=failure
  export FAKE_RUNS='[{"workflow_runs":[{"event":"workflow_dispatch","head_branch":"main","display_title":"Verify install.sh 2026.12.22-beta.1","conclusion":"success"}]}]'
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -eq 0 ]
  [[ "$output" == *"release-verify: 2026.12.22-beta.1 OK"* ]]
}

@test "release_verify accepts manual success on a later large paginated page" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_RELEASE_CONCLUSION=failure
  runs_file="$BATS_TEST_TMPDIR/runs.json"
  python3 - "$runs_file" <<'PY'
import json
import sys

filler = "x" * 70000
pages = [
    {"workflow_runs": [{
        "event": "workflow_dispatch",
        "head_branch": "main",
        "display_title": "Verify install.sh 2026.12.1-beta.1",
        "conclusion": "failure",
        "filler": filler,
    }]},
    {"workflow_runs": [{
        "event": "workflow_dispatch",
        "head_branch": "main",
        "display_title": "Verify install.sh 2026.12.22-beta.1",
        "conclusion": "success",
        "filler": filler,
    }]},
]
with open(sys.argv[1], "w", encoding="utf-8") as handle:
    json.dump(pages, handle)
PY
  export FAKE_RUNS_FILE="$runs_file"
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -eq 0 ]
  [[ "$output" == *"release-verify: 2026.12.22-beta.1 OK"* ]]
}

@test "release_verify ignores a manual verify-install success from another ref" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_RELEASE_CONCLUSION=failure
  export FAKE_RUNS='[{"workflow_runs":[{"event":"workflow_dispatch","head_branch":"feature","display_title":"Verify install.sh 2026.12.22-beta.1","conclusion":"success"}]}]'
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -ne 0 ]
  [[ "$output" == *"verify-install workflow for 2026.12.22-beta.1 is not successful: failure"* ]]
}

@test "release_verify rejects a failed verify-install run" {
  setup_fake_release "$BATS_TEST_TMPDIR" 2026.12.22-beta.1
  export FAKE_RELEASE_CONCLUSION=failure
  run bash "$SCRIPTS/release_verify.sh" 2026.12.22-beta.1
  [ "$status" -ne 0 ]
  [[ "$output" == *"verify-install workflow for 2026.12.22-beta.1 is not successful: failure"* ]]
}
