#!/usr/bin/env bats
# Bats coverage for install.sh. The script guards its entry point
# (main runs only when executed, not sourced), so tests source it directly
# and exercise individual functions. The networked happy path is covered
# by .github/workflows/verify-install.yml.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
  INSTALL="$REPO_ROOT/install.sh"
  source "$INSTALL"
  cd "$BATS_TEST_TMPDIR"
}

@test "pinned install fails rather than building a different checkout version" {
  export CLAUDEBAR_VERSION=2026.10.24-beta.1
  HOME="$BATS_TEST_TMPDIR/home"
  BIN_DEST="$HOME/.claude/claudebar"
  LINK_STATE="$HOME/.claude/.claudebar-installed-links"
  CLAUDEBAR_SKIP_SETUP=1
  check_dependencies() { :; }
  detect_source_dir() { printf '%s' "$REPO_ROOT"; }
  detect_target() { printf '%s' x86_64-unknown-linux-musl; }
  install_prebuilt() { return 1; }
  install_from_source() { touch source-fallback; }
  link_onto_path() { :; }
  report_nerd_font() { :; }
  run main
  [ "$status" -eq 1 ]
  [ ! -e source-fallback ]
}

@test "install.sh is syntactically valid" {
  run bash -n "$INSTALL"
  [ "$status" -eq 0 ]
}

@test "sourcing install.sh does not run the installer" {
  run bash -c "source '$INSTALL'"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

# ── detect_target ──────────────────────────────────────────────────────────────

@test "detect_target honors CLAUDEBAR_TARGET override" {
  CLAUDEBAR_TARGET="aarch64-apple-darwin" run detect_target
  [ "$output" = "aarch64-apple-darwin" ]
}

@test "detect_target maps Linux x86_64 to musl triple" {
  uname() { case "$1" in -s) echo Linux ;; -m) echo x86_64 ;; esac; }
  export -f uname
  CLAUDEBAR_TARGET="" run detect_target
  [ "$output" = "x86_64-unknown-linux-musl" ]
}

@test "detect_target maps Darwin arm64 to apple triple" {
  uname() { case "$1" in -s) echo Darwin ;; -m) echo arm64 ;; esac; }
  export -f uname
  CLAUDEBAR_TARGET="" run detect_target
  [ "$output" = "aarch64-apple-darwin" ]
}

@test "detect_target prints nothing for unsupported arch" {
  uname() { case "$1" in -s) echo Linux ;; -m) echo riscv64 ;; esac; }
  export -f uname
  CLAUDEBAR_TARGET="" run detect_target
  [ -z "$output" ]
}

# ── release JSON parsing ───────────────────────────────────────────────────────

@test "CLAUDEBAR_VERSION pins beta metadata instead of selecting the channel latest" {
  run env CLAUDEBAR_CHANNEL=beta CLAUDEBAR_VERSION=2026.10.24-beta.1 bash -c '
    source "$1"
    configure_release
    api_get() {
      [ "$1" = "https://api.github.com/repos/micschr0/claudebar/releases/tags/2026.10.24-beta.1" ] || return 1
      printf "%s" "{\"tag_name\":\"2026.10.24-beta.1\"}"
    }
    release_tag "$(fetch_latest_release)"
  ' bash "$INSTALL"
  [ "$status" -eq 0 ]
  [ "$output" = "2026.10.24-beta.1" ]
}

@test "CLAUDEBAR_VERSION rejects malformed tags" {
  run env CLAUDEBAR_VERSION='../latest' bash -c '
    source "$1"
    configure_release
  ' bash "$INSTALL"
  [ "$status" -ne 0 ]
  [[ "$output" == *"Invalid CLAUDEBAR_VERSION"* ]]
}

@test "CLAUDEBAR_CHANNEL rejects unknown channels" {
  run env CLAUDEBAR_CHANNEL='nightly' bash -c '
    source "$1"
    configure_release
  ' bash "$INSTALL"
  [ "$status" -ne 0 ]
  [[ "$output" == *"Unknown CLAUDEBAR_CHANNEL"* ]]
}

@test "release_tag extracts the tag" {
  run release_tag '{"tag_name":"v1.2.3"}'
  [ "$output" = "v1.2.3" ]
}

@test "release_tag is empty when no release exists" {
  run release_tag '{"message":"Not Found"}'
  [ -z "$output" ]
}

@test "find_asset_url resolves an asset by regex" {
  json='{"assets":[{"name":"claudebar-x86_64-unknown-linux-musl.tar.gz","browser_download_url":"https://github.com/x/y/releases/download/v1/claudebar-x86_64-unknown-linux-musl.tar.gz"}]}'
  run find_asset_url "$json" '^claudebar-x86_64-unknown-linux-musl\.tar\.gz$'
  [[ "$output" == https://github.com/*musl.tar.gz ]]
}

@test "find_asset_url is empty when nothing matches" {
  run find_asset_url '{"assets":[{"name":"other.zip","browser_download_url":"https://github.com/x"}]}' '^claudebar-.*\.tar\.gz$'
  [ -z "$output" ]
}

# ── require_github_host ────────────────────────────────────────────────────────

@test "require_github_host accepts github.com URLs" {
  run require_github_host "https://github.com/micschr0/claudebar/releases/download/v1/x.tar.gz"
  [ "$status" -eq 0 ]
}

@test "require_github_host rejects other hosts" {
  run require_github_host "https://evil.example.com/x.tar.gz"
  [ "$status" -eq 1 ]
  [[ "$output" == *"untrusted host"* ]]
}

@test "require_github_host rejects plain http" {
  run require_github_host "http://github.com/micschr0/claudebar/x.tar.gz"
  [ "$status" -eq 1 ]
}

@test "require_github_host rejects lookalike domains" {
  run require_github_host "https://github.com.evil.example/x.tar.gz"
  [ "$status" -eq 1 ]
}

# ── verify_checksum ────────────────────────────────────────────────────────────

@test "verify_checksum accepts text-mode sums (hash  name)" {
  echo hello > file.tar.gz
  printf '%s  file.tar.gz\n' "$(sha256_of file.tar.gz)" > sha256.sum
  run verify_checksum file.tar.gz file.tar.gz sha256.sum
  [ "$status" -eq 0 ]
}

@test "verify_checksum accepts binary-mode sums (hash *name)" {
  echo hello > file.tar.gz
  printf '%s *file.tar.gz\n' "$(sha256_of file.tar.gz)" > sha256.sum
  run verify_checksum file.tar.gz file.tar.gz sha256.sum
  [ "$status" -eq 0 ]
}

@test "verify_checksum rejects a tampered file" {
  echo hello > file.tar.gz
  printf '%s *file.tar.gz\n' "$(sha256_of file.tar.gz)" > sha256.sum
  echo tampered >> file.tar.gz
  run verify_checksum file.tar.gz file.tar.gz sha256.sum
  [ "$status" -eq 1 ]
  [[ "$output" == *"SHA256 mismatch"* ]]
}

@test "verify_checksum fails on a missing entry" {
  echo hello > file.tar.gz
  printf 'deadbeef *other.tar.gz\n' > sha256.sum
  run verify_checksum file.tar.gz file.tar.gz sha256.sum
  [ "$status" -eq 1 ]
  [[ "$output" == *"No checksum entry"* ]]
}

# ── verify_attestation ──────────────────────────────────────────────────────────
# Always non-fatal by design (status 0 on every branch) — assert that explicitly
# alongside each outcome's message, since a regressed `return 1` would still let
# the SHA256 gate mask the break in install_prebuilt().

@test "verify_attestation skips when gh is not installed" {
  command() { if [ "$1" = -v ] && [ "$2" = gh ]; then return 1; fi; builtin command "$@"; }
  run verify_attestation file.tar.gz
  [ "$status" -eq 0 ]
  [[ "$output" == *"gh CLI not installed"* ]]
}

@test "verify_attestation skips when gh predates the attestation subcommand" {
  gh() { [ "$*" = "attestation --help" ] && return 1; return 1; }
  export -f gh
  run verify_attestation file.tar.gz
  [ "$status" -eq 0 ]
  [[ "$output" == *"gh CLI too old"* ]]
}

@test "verify_attestation skips when gh is not authenticated" {
  gh() {
    case "$*" in
      "attestation --help") return 0 ;;
      "auth status") return 1 ;;
    esac
    return 1
  }
  export -f gh
  run verify_attestation file.tar.gz
  [ "$status" -eq 0 ]
  [[ "$output" == *"not authenticated"* ]]
}

@test "verify_attestation reports success when gh verifies" {
  gh() {
    case "$*" in
      "attestation --help") return 0 ;;
      "auth status") return 0 ;;
      "attestation verify "*"--signer-workflow micschr0/claudebar/.github/workflows/release.yml") return 0 ;;
    esac
    return 1
  }
  export -f gh
  run verify_attestation file.tar.gz
  [ "$status" -eq 0 ]
  [[ "$output" == *"Build provenance verified"* ]]
}

@test "verify_attestation reports failure without aborting the install" {
  gh() {
    case "$*" in
      "attestation --help") return 0 ;;
      "auth status") return 0 ;;
      "attestation verify "*) return 1 ;;
    esac
    return 1
  }
  export -f gh
  run verify_attestation file.tar.gz
  [ "$status" -eq 0 ]
  [[ "$output" == *"Provenance verification failed"* ]]
}

# ── archive safety ─────────────────────────────────────────────────────────────

@test "archive_has_unsafe_paths passes a clean archive" {
  echo bin > claudebar
  tar -czf clean.tar.gz claudebar
  run archive_has_unsafe_paths clean.tar.gz
  [ "$status" -eq 1 ]
}

@test "archive_has_unsafe_paths flags path traversal" {
  mkdir -p sub
  echo evil > sub/x
  tar -czf evil.tar.gz -C sub --transform 's|^x$|../escape|' x
  run archive_has_unsafe_paths evil.tar.gz
  [ "$status" -eq 0 ]
}

@test "extract_archive strips the cargo-dist target directory" {
  mkdir -p claudebar-x86_64-unknown-linux-musl
  echo bin > claudebar-x86_64-unknown-linux-musl/claudebar
  tar -czf clean.tar.gz claudebar-x86_64-unknown-linux-musl
  mkdir out
  run extract_archive clean.tar.gz out
  [ "$status" -eq 0 ]
  [ -f out/claudebar ]
  [ ! -d out/claudebar-x86_64-unknown-linux-musl ]
}

@test "extract_archive refuses a traversal archive" {
  mkdir -p sub
  echo evil > sub/x
  tar -czf evil.tar.gz -C sub --transform 's|^x$|../escape|' x
  mkdir out
  run extract_archive evil.tar.gz out
  [ "$status" -eq 1 ]
  [[ "$output" == *"unsafe paths"* ]]
  [ ! -e escape ]
}

# ── install_from_source guards ─────────────────────────────────────────────────

@test "install_from_source fails without a source dir" {
  run install_from_source ""
  [ "$status" -eq 1 ]
  [[ "$output" == *"No local checkout"* ]]
}

@test "install_from_source fails without Cargo.toml" {
  mkdir empty-checkout
  run install_from_source "$PWD/empty-checkout"
  [ "$status" -eq 1 ]
  [[ "$output" == *"No Cargo.toml"* ]]
}

@test "install_from_source reports destination failure when called conditionally" {
  mkdir -p checkout/target/release bin
  touch checkout/Cargo.toml
  printf '#!/usr/bin/env bash\nexit 0\n' > checkout/target/release/claudebar
  printf '#!/usr/bin/env bash\nexit 0\n' > bin/cargo
  chmod +x checkout/target/release/claudebar bin/cargo
  touch blocked
  run env PATH="$PWD/bin:$PATH" bash -c '
    source "$1"
    BIN_DEST="$2"
    if install_from_source "$3"; then exit 0; else exit 1; fi
  ' _ "$INSTALL" "$PWD/blocked/claudebar" "$PWD/checkout"
  [ "$status" -ne 0 ]
  [ ! -e blocked/claudebar ]
}

@test "install_binary fails to move binary without replacing existing installation" {
  mkdir workdir
  printf 'new binary' > workdir/claudebar
  BIN_DEST="$PWD/claudebar"
  printf 'old binary' > "$BIN_DEST"
  mv() { return 1; }
  run install_binary "$PWD/workdir"
  [ "$status" -ne 0 ]
  [ "$(cat "$BIN_DEST")" = "old binary" ]
}

@test "install_binary fails when chmod fails" {
  mkdir workdir
  printf 'new binary' > workdir/claudebar
  BIN_DEST="$PWD/claudebar"
  chmod() { return 1; }
  run install_binary "$PWD/workdir"
  [ "$status" -ne 0 ]
  [ "$(cat "$BIN_DEST")" = "new binary" ]
  [[ "$output" != *"installed"* ]]
}

@test "install_binary keeps notices from the archive and clears them for legacy archives" {
  mkdir workdir
  BIN_DEST="$PWD/claudebar"
  printf 'new binary' > workdir/claudebar
  printf 'release notices' > workdir/THIRD_PARTY_NOTICES.txt
  run install_binary "$PWD/workdir"
  [ "$status" -eq 0 ]
  cmp workdir/THIRD_PARTY_NOTICES.txt "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"

  rm workdir/THIRD_PARTY_NOTICES.txt
  printf 'older binary' > workdir/claudebar
  run install_binary "$PWD/workdir"
  [ "$status" -eq 0 ]
  [ ! -e "${BIN_DEST}-THIRD_PARTY_NOTICES.txt" ]
}

# The notices must never trail the binary: any failure before the binary is
# replaced leaves the previous installation, notices included, untouched.
@test "install_binary aborts before replacing the binary when the notices fail" {
  mkdir workdir
  BIN_DEST="$PWD/claudebar"
  printf 'old binary' > "$BIN_DEST"
  printf 'old notices' > "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  printf 'new binary' > workdir/claudebar
  printf 'new notices' > workdir/THIRD_PARTY_NOTICES.txt
  install() { return 1; }
  run install_binary "$PWD/workdir"
  [ "$status" -ne 0 ]
  [ "$(cat "$BIN_DEST")" = "old binary" ]
  [ "$(cat "${BIN_DEST}-THIRD_PARTY_NOTICES.txt")" = "old notices" ]
  [[ "$output" == *"left unchanged"* ]]
}

@test "install_binary restores the previous notices when the binary cannot be replaced" {
  mkdir workdir
  BIN_DEST="$PWD/claudebar"
  printf 'old binary' > "$BIN_DEST"
  printf 'old notices' > "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  printf 'new binary' > workdir/claudebar
  printf 'new notices' > workdir/THIRD_PARTY_NOTICES.txt
  mv() { [ "$2" = "$BIN_DEST" ] && return 1; command mv "$@"; }
  run install_binary "$PWD/workdir"
  [ "$status" -ne 0 ]
  [ "$(cat "$BIN_DEST")" = "old binary" ]
  [ "$(cat "${BIN_DEST}-THIRD_PARTY_NOTICES.txt")" = "old notices" ]
}

@test "install_binary refuses a notices path that is a directory" {
  mkdir workdir
  BIN_DEST="$PWD/claudebar"
  printf 'old binary' > "$BIN_DEST"
  mkdir "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  printf 'marker' > "${BIN_DEST}-THIRD_PARTY_NOTICES.txt/keep"
  printf 'new binary' > workdir/claudebar
  printf 'new notices' > workdir/THIRD_PARTY_NOTICES.txt
  run install_binary "$PWD/workdir"
  [ "$status" -ne 0 ]
  [ "$(cat "$BIN_DEST")" = "old binary" ]
  [ -d "${BIN_DEST}-THIRD_PARTY_NOTICES.txt" ]
  [ "$(cat "${BIN_DEST}-THIRD_PARTY_NOTICES.txt/keep")" = "marker" ]
  [ ! -e "${BIN_DEST}-THIRD_PARTY_NOTICES.txt/THIRD_PARTY_NOTICES.txt" ]
  [[ "$output" == *"not a regular file"* ]]
}

@test "prune_prereleases orders beta numbers and preserves newer and unknown tags" {
  source "$REPO_ROOT/scripts/prune-prereleases.sh"
  gh() {
    if [[ "$*" == "release list"* ]]; then
      printf '%s\n' 2026.10.24-beta.2 2026.10.24-beta.10 2026.10.24-beta.999999999999999999999999 2026.10.25-beta.1 odd-tag 2026.10.23-beta.9
    else
      printf '%s\n' "$5" >> deleted
    fi
  }
  prune_prereleases 2026.10.24-beta.10
  [ "$(cat deleted)" = $'2026.10.24-beta.2\n2026.10.23-beta.9' ]
}

@test "prune_prereleases preserves beta archives when publishing stable" {
  source "$REPO_ROOT/scripts/prune-prereleases.sh"
  gh() {
    if [[ "$*" == "release list"* ]]; then
      printf '%s\n' 2026.10.24-beta.1 2026.10.24-beta.999999999999999999999999 2026.10.25-beta.1 2026.10.23-beta.9
    else
      printf '%s\n' "$5" >> deleted
    fi
  }
  prune_prereleases 2026.10.24
  [ ! -e deleted ]
}

@test "prune_prereleases skips unknown current tag" {
  source "$REPO_ROOT/scripts/prune-prereleases.sh"
  gh() { printf '%s\n' 2026.10.24-beta.1; }
  run prune_prereleases nonsense
  [ "$status" -eq 0 ]
  [[ "$output" == *"skipping prerelease pruning"* ]]
}

@test "install_from_source succeeds when destination is installable" {
  mkdir -p checkout/target/release checkout/docs bin destination
  touch checkout/Cargo.toml
  printf '#!/usr/bin/env bash\nexit 0\n' > checkout/target/release/claudebar
  printf 'source notices' > checkout/docs/THIRD_PARTY_NOTICES.txt
  printf '#!/usr/bin/env bash\nexit 0\n' > bin/cargo
  chmod +x checkout/target/release/claudebar bin/cargo
  run env PATH="$PWD/bin:$PATH" bash -c '
    source "$1"
    BIN_DEST="$2"
    if install_from_source "$3"; then exit 0; else exit 1; fi
  ' _ "$INSTALL" "$PWD/destination/claudebar" "$PWD/checkout"
  [ "$status" -eq 0 ]
  [ -x destination/claudebar ]
  cmp checkout/docs/THIRD_PARTY_NOTICES.txt destination/claudebar-THIRD_PARTY_NOTICES.txt
}

@test "install_from_source leaves the binary untouched when the notices fail" {
  mkdir -p checkout/target/release checkout/docs bin destination
  touch checkout/Cargo.toml
  printf 'new binary' > checkout/target/release/claudebar
  printf 'new notices' > checkout/docs/THIRD_PARTY_NOTICES.txt
  printf '#!/usr/bin/env bash\nexit 0\n' > bin/cargo
  chmod +x checkout/target/release/claudebar bin/cargo
  printf 'old binary' > destination/claudebar
  printf 'old notices' > destination/claudebar-THIRD_PARTY_NOTICES.txt
  run env PATH="$PWD/bin:$PATH" bash -c '
    source "$1"
    BIN_DEST="$2"
    install() { return 1; }
    if install_from_source "$3"; then exit 0; else exit 1; fi
  ' _ "$INSTALL" "$PWD/destination/claudebar" "$PWD/checkout"
  [ "$status" -ne 0 ]
  [ "$(cat destination/claudebar)" = "old binary" ]
  [ "$(cat destination/claudebar-THIRD_PARTY_NOTICES.txt)" = "old notices" ]
}

@test "uninstall_claudebar removes the binary, notices and only installer-recorded symlinks" {
  mkdir -p "$BATS_TEST_TMPDIR/home/.claude" "$BATS_TEST_TMPDIR/home/.local/bin" "$BATS_TEST_TMPDIR/home/bin"
  HOME="$BATS_TEST_TMPDIR/home"
  BIN_DEST="$HOME/.claude/claudebar"
  LINK_STATE="$HOME/.claude/.claudebar-installed-links"
  printf 'binary' > "$BIN_DEST"
  printf 'notices' > "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  ln -s "$BIN_DEST" "$HOME/.local/bin/claudebar"
  record_installed_link "$HOME/.local/bin/claudebar"
  # manual symlink to the same target, never recorded by the installer
  ln -s "$BIN_DEST" "$HOME/bin/claudebar"
  run uninstall_claudebar
  [ "$status" -eq 0 ]
  [ ! -e "$BIN_DEST" ]
  [ ! -e "${BIN_DEST}-THIRD_PARTY_NOTICES.txt" ]
  [ ! -L "$HOME/.local/bin/claudebar" ]
  [ -L "$HOME/bin/claudebar" ]
  [ "$(readlink "$HOME/bin/claudebar")" = "$BIN_DEST" ]
  [ ! -e "$LINK_STATE" ]
  [[ "$output" == *"Removed symlink $HOME/.local/bin/claudebar"* ]]
  [[ "$output" == *"Left manual/legacy symlink in place: $HOME/bin/claudebar"* ]]
  [[ "$output" == *"remove it manually"* ]]
}

@test "record_installed_link stores an absolute path once" {
  HOME="$BATS_TEST_TMPDIR/home"
  LINK_STATE="$HOME/.claude/.claudebar-installed-links"
  mkdir -p "$HOME/.claude"
  record_installed_link "$HOME/.local/bin/claudebar"
  record_installed_link "$HOME/.local/bin/claudebar"
  [ "$(wc -l < "$LINK_STATE" | tr -d ' ')" -eq 1 ]
  [ "$(cat "$LINK_STATE")" = "$HOME/.local/bin/claudebar" ]
}

@test "link_onto_path records the link and uninstall removes it with the state file" {
  home="$BATS_TEST_TMPDIR/home"
  mkdir -p "$home/.claude" "$home/.local/bin"
  printf 'binary' > "$home/.claude/claudebar"
  printf 'notices' > "$home/.claude/claudebar-THIRD_PARTY_NOTICES.txt"
  link_path="$home/.local/bin/claudebar"
  state="$home/.claude/.claudebar-installed-links"
  minimal_path="$home/.local/bin:/usr/bin:/bin"

  run env HOME="$home" PATH="$minimal_path" bash -c '
    source "$1"
    link_onto_path
  ' _ "$INSTALL"
  [ "$status" -eq 0 ]
  [ -L "$link_path" ]
  [ "$(readlink "$link_path")" = "$home/.claude/claudebar" ]
  [ "$(cat "$state")" = "$link_path" ]

  run env HOME="$home" PATH="$minimal_path" bash -c '
    source "$1"
    uninstall_claudebar
  ' _ "$INSTALL"
  [ "$status" -eq 0 ]
  [ ! -L "$link_path" ]
  [ ! -e "$home/.claude/claudebar" ]
  [ ! -e "$home/.claude/claudebar-THIRD_PARTY_NOTICES.txt" ]
  [ ! -e "$state" ]
}

@test "bash install.sh --uninstall ignores invalid release env and removes binary" {
  home="$BATS_TEST_TMPDIR/home"
  mkdir -p "$home/.claude"
  printf 'binary' > "$home/.claude/claudebar"
  printf 'notices' > "$home/.claude/claudebar-THIRD_PARTY_NOTICES.txt"
  run env HOME="$home" CLAUDEBAR_VERSION='../bad' CLAUDEBAR_CHANNEL='bogus' \
    bash "$INSTALL" --uninstall
  [ "$status" -eq 0 ]
  [ ! -e "$home/.claude/claudebar" ]
  [ ! -e "$home/.claude/claudebar-THIRD_PARTY_NOTICES.txt" ]
  [[ "$output" != *"Invalid CLAUDEBAR_VERSION"* ]]
  [[ "$output" != *"Unknown CLAUDEBAR_CHANNEL"* ]]
}

@test "main --uninstall runs uninstall without installing" {
  mkdir -p "$BATS_TEST_TMPDIR/home/.claude"
  HOME="$BATS_TEST_TMPDIR/home"
  BIN_DEST="$HOME/.claude/claudebar"
  LINK_STATE="$HOME/.claude/.claudebar-installed-links"
  printf 'binary' > "$BIN_DEST"
  check_dependencies() { touch unexpected; }
  detect_target() { touch unexpected; }
  run main --uninstall
  [ "$status" -eq 0 ]
  [ ! -e "$BIN_DEST" ]
  [ ! -e unexpected ]
}
