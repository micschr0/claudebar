#!/usr/bin/env bats
# Bats coverage for the scripts/ tooling: shell syntax checks, the fail-fast
# guard contracts of gen-gallery.sh, and changelog splicing. Runtime behavior
# of gen_terminal_gifs.sh (needs asciinema/agg/tmux/Nerd Fonts) is intentionally
# not exercised here.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
  SCRIPTS="$REPO_ROOT/scripts"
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
