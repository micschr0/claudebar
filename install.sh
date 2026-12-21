#!/usr/bin/env bash
# install.sh — one-command installer for claudebar
# Usage: curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | bash
# Uninstall: bash install.sh --uninstall (or curl ... | bash -s -- --uninstall)
# Beta channel (latest prerelease, may be unstable) — the env var must sit on
# the bash side of the pipe: `CLAUDEBAR_CHANNEL=beta curl … | bash` never reaches bash.
#   curl -fsSL https://raw.githubusercontent.com/micschr0/claudebar/main/install.sh | CLAUDEBAR_CHANNEL=beta bash
set -euo pipefail

BIN_DEST="$HOME/.claude/claudebar"
LINK_STATE="$HOME/.claude/.claudebar-installed-links"
RELEASE_CHANNEL=""
RELEASE_VERSION=""
RELEASE_API=""

configure_release() {
  RELEASE_CHANNEL="${CLAUDEBAR_CHANNEL:-stable}"
  RELEASE_VERSION="${CLAUDEBAR_VERSION:-}"
  if [ -n "$RELEASE_VERSION" ]; then
    [[ "$RELEASE_VERSION" =~ ^[0-9]{4}\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ ]] || {
      printf '\033[31mInvalid CLAUDEBAR_VERSION: %s\n' "$RELEASE_VERSION" >&2
      exit 1
    }
    RELEASE_API="https://api.github.com/repos/micschr0/claudebar/releases/tags/${RELEASE_VERSION}"
  else
    case "$RELEASE_CHANNEL" in
      stable) RELEASE_API="https://api.github.com/repos/micschr0/claudebar/releases/latest" ;;
      beta)   RELEASE_API="https://api.github.com/repos/micschr0/claudebar/releases" ;;
      *)
        printf '\033[31mUnknown CLAUDEBAR_CHANNEL: %s (expected: stable, beta)\033[0m\n' "$RELEASE_CHANNEL" >&2
        exit 1
        ;;
    esac
  fi
}

red()   { printf '\033[31m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }
bold()  { printf '\033[1m%s\033[0m\n' "$*"; }

# Pinned to HTTPS + TLS 1.2+ so a redirect or MITM can't downgrade the connection.
curl_https() { curl --proto '=https' --tlsv1.2 -fsSL "$@"; }

# GitHub allows 60 unauthenticated API requests/hour per IP; shared CI egress
# addresses exhaust that and the release lookup 403s.
api_get() {
  if [ -n "${GH_TOKEN:-}" ]; then
    curl_https -H "Authorization: Bearer $GH_TOKEN" "$@"
  else
    curl_https "$@"
  fi
}

install_hint() {
  case "$1" in
    curl) echo "  macOS:  brew install curl" ;;
    git)  echo "  macOS:  brew install git" ;;
    jq)   echo "  macOS:  brew install jq" ;;
  esac
  echo "  Linux:  sudo apt install $1   # or: sudo dnf install $1"
}

report_dependency() {
  local name="$1" consequence="$2"
  if command -v "$name" >/dev/null 2>&1; then
    printf '  %-6s %s\n' "$name" "$(command -v "$name")"
  else
    printf '\033[31m  %-6s not found — %s\033[0m\n' "$name" "$consequence"
    install_hint "$name"
  fi
}

check_dependencies() {
  bold "Checking dependencies..."
  echo ""
  report_dependency git  "the git segment stays hidden until you install it"
  report_dependency curl "prebuilt binary download will fail"
  report_dependency jq   "prebuilt binary download will fail"
  echo ""
}

detect_source_dir() {
  case "$0" in
    */*) cd "$(dirname "$0")" 2>/dev/null && pwd || true ;;
    *)   [ -f "${PWD}/Cargo.toml" ] && printf '%s' "$PWD" || true ;;
  esac
}

# Prints the Rust target triple for this OS/arch, or nothing if unsupported.
# CLAUDEBAR_TARGET overrides detection (used by verify-install.yml).
detect_target() {
  if [ -n "${CLAUDEBAR_TARGET:-}" ]; then
    printf '%s' "$CLAUDEBAR_TARGET"
    return
  fi
  local os arch
  os=$(uname -s)
  arch=$(uname -m)
  case "$arch" in
    arm64|aarch64) arch="aarch64" ;;
    x86_64)        arch="x86_64"  ;;
    *) return ;;
  esac
  case "$os" in
    Linux)  printf '%s-unknown-linux-musl' "$arch" ;;
    Darwin) printf '%s-apple-darwin'       "$arch" ;;
  esac
}

LATEST_RELEASE_JSON=""
fetch_latest_release() {
  if [ -z "$LATEST_RELEASE_JSON" ]; then
    LATEST_RELEASE_JSON=$(api_get "$RELEASE_API")
    # beta channel hits the /releases list (newest first, includes prereleases);
    # stable hits /releases/latest, which is already a single object.
    if [ -z "$RELEASE_VERSION" ] && [ "$RELEASE_CHANNEL" = "beta" ]; then
      LATEST_RELEASE_JSON=$(printf '%s' "$LATEST_RELEASE_JSON" | jq -c '.[0] // empty')
    fi
  fi
  printf '%s' "$LATEST_RELEASE_JSON"
}

release_tag() {
  printf '%s' "$1" | jq -r '.tag_name // empty'
}

# Resolves asset names by pattern instead of hand-building filenames — the
# naming scheme is owned by the release workflow (cargo-dist) and has changed before.
find_asset_url() {
  local json="$1" regex="$2"
  printf '%s' "$json" | jq -r --arg re "$regex" \
    '[.assets[] | select(.name | test($re))][0].browser_download_url // empty'
}

# Download URLs come from the GitHub API response, which is otherwise trusted
# blindly — reject anything not hosted on github.com.
require_github_host() {
  case "$1" in
    https://github.com/*) return 0 ;;
    *)
      red "Refusing to download from untrusted host: $1"
      return 1
      ;;
  esac
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# Accepts both sha256sum output formats: "hash  name" and "hash *name".
verify_checksum() {
  local file="$1" archive_name="$2" sums_file="$3"
  local expected actual
  expected=$(awk -v name="$archive_name" \
    '{ f = $2; sub(/^\*/, "", f); if (f == name) { print $1; exit } }' \
    "$sums_file")
  if [ -z "$expected" ]; then
    red "No checksum entry for ${archive_name} in sha256.sum"
    return 1
  fi
  actual=$(sha256_of "$file")
  if [ "$actual" != "$expected" ]; then
    red "SHA256 mismatch — aborting (download may be tampered or corrupted)"
    red "  Expected: ${expected}"
    red "  Actual:   ${actual}"
    return 1
  fi
  green "SHA256 verified"
}

# Build-provenance check via GitHub artifact attestations. Defense-in-depth on
# top of the mandatory SHA256 gate — informative, never fatal. gh needs auth
# even for public repos, so unauthenticated gh counts as skipped, not failed.
# --signer-workflow scopes trust to release.yml specifically; --repo alone only
# proves the attestation belongs to this repo, not that release.yml signed it.
verify_attestation() {
  local file="$1" out
  if ! command -v gh >/dev/null 2>&1; then
    bold "Provenance check skipped (gh CLI not installed)"
    return 0
  fi
  if ! gh attestation --help >/dev/null 2>&1; then
    bold "Provenance check skipped (gh CLI too old — 'gh attestation' unavailable)"
    return 0
  fi
  if ! gh auth status >/dev/null 2>&1; then
    bold "Provenance check skipped (gh CLI not authenticated)"
    return 0
  fi
  bold "Verifying build provenance (gh attestation verify)..."
  if out=$(gh attestation verify "$file" \
    --repo micschr0/claudebar \
    --signer-workflow micschr0/claudebar/.github/workflows/release.yml \
    2>&1); then
    green "Build provenance verified — artifact was built by this repo's release workflow"
  else
    red "Provenance verification failed, continuing (SHA256 already verified):"
    printf '%s\n' "$out" >&2
  fi
  return 0
}

archive_has_unsafe_paths() {
  local paths
  paths=$(tar -tf "$1") || return 1
  grep -qE '(^|/)\.\.(/|$)|^/' <<< "$paths"
}

extract_archive() {
  local archive="$1" dest="$2"
  if archive_has_unsafe_paths "$archive"; then
    red "Archive contains unsafe paths (.. or absolute) — aborting"
    return 1
  fi
  # gVisor returns ENOSYS when tar creates a directory then opens files in it.
  tar --no-same-owner --strip-components=1 -xf "$archive" -C "$dest"
}

# The notices are installed before the binary and every failure aborts the
# install, so an installed binary never ends up without the texts for its own
# dependencies. Older pinned releases carry no notices; their stale texts are
# removed instead of being paired with a different binary.
NOTICES_BACKUP=""

begin_notices_install() {
  local source="$1" dest="${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  NOTICES_BACKUP=""
  # install(1) would write inside a directory or through a symlink and still
  # succeed, leaving the texts somewhere else; refuse any occupied non-file.
  if [ -e "$dest" ] || [ -L "$dest" ]; then
    if [ -L "$dest" ] || [ ! -f "$dest" ]; then
      red "Refusing to install the third-party notices: ${dest} is not a regular file."
      return 1
    fi
    NOTICES_BACKUP="${dest}.previous"
    mv "$dest" "$NOTICES_BACKUP" || return 1
  fi
  if [ -f "$source" ]; then
    install -m 0644 "$source" "$dest" || return 1
  else
    bold "This build ships no third-party notices; removed the previous copy."
  fi
}

commit_notices() {
  if [ -n "$NOTICES_BACKUP" ]; then
    rm -f "$NOTICES_BACKUP" 2>/dev/null || :
  fi
  NOTICES_BACKUP=""
}

restore_notices() {
  local dest="${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
  rm -f "$dest" 2>/dev/null || :
  if [ -n "$NOTICES_BACKUP" ]; then
    mv "$NOTICES_BACKUP" "$dest" 2>/dev/null || :
  fi
  NOTICES_BACKUP=""
}

install_binary() {
  local workdir="$1" src
  src=$(find "$workdir" -maxdepth 2 -type f -name claudebar | head -n1)
  if [ -z "$src" ]; then
    red "Extracted archive did not contain a claudebar binary"
    return 1
  fi
  if ! begin_notices_install "${src%/*}/THIRD_PARTY_NOTICES.txt"; then
    red "Failed to install third-party notices; ${BIN_DEST} was left unchanged."
    restore_notices
    return 1
  fi
  if ! mv "$src" "$BIN_DEST"; then
    red "Failed to replace ${BIN_DEST}; restored the previous third-party notices."
    restore_notices
    return 1
  fi
  commit_notices
  chmod +x "$BIN_DEST" || return 1
}

# Returns 0 on success, 1 on a recoverable failure. main decides whether to
# build from source. Checksum mismatch or an untrusted host is fatal.
install_prebuilt() {
  local target="$1" workdir="$2"
  local release tag archive url sums_url

  release=$(fetch_latest_release)
  tag=$(release_tag "$release")
  if [ -z "$tag" ]; then
    bold "No prebuilt release found"
    return 1
  fi

  url=$(find_asset_url "$release" "^claudebar-${target}\\.tar\\.gz$")
  sums_url=$(find_asset_url "$release" '^(SHA256SUMS\.txt|sha256\.sum)$')
  if [ -z "$url" ]; then
    red "No release asset found for target ${target} in ${tag}"
    return 1
  fi
  if [ -z "$sums_url" ]; then
    red "No checksum file found in release ${tag}"
    return 1
  fi
  require_github_host "$url" || exit 1
  require_github_host "$sums_url" || exit 1
  archive="${url##*/}"

  bold "Downloading ${archive}..."
  if ! curl_https "$url" -o "${workdir}/${archive}"; then
    red "Download failed — binary may not exist for this release yet"
    return 1
  fi
  curl_https "$sums_url" -o "${workdir}/sha256.sum"
  verify_checksum "${workdir}/${archive}" "$archive" "${workdir}/sha256.sum" || exit 1
  verify_attestation "${workdir}/${archive}"

  extract_archive "${workdir}/${archive}" "$workdir" || exit 1
  install_binary "$workdir" || exit 1
  green "claudebar ${tag} installed to ${BIN_DEST}"
}

install_from_source() {
  local src_dir="$1"
  if [ -z "$src_dir" ]; then
    bold "No local checkout detected — cargo build requires source."
    return 1
  fi
  if [ ! -f "${src_dir}/Cargo.toml" ]; then
    bold "No Cargo.toml in ${src_dir} — cannot build from source."
    return 1
  fi
  if ! command -v cargo >/dev/null 2>&1; then
    bold "cargo not found."
    return 1
  fi
  bold "Building from source with cargo..."
  if ! cargo build --locked --release --manifest-path "${src_dir}/Cargo.toml"; then
    red "cargo build failed."
    return 1
  fi
  if ! begin_notices_install "${src_dir}/docs/THIRD_PARTY_NOTICES.txt"; then
    red "Failed to install third-party notices; ${BIN_DEST} was left unchanged."
    restore_notices
    return 1
  fi
  if ! install -m 0755 "${src_dir}/target/release/claudebar" "$BIN_DEST"; then
    red "Failed to install claudebar to ${BIN_DEST}; restored the previous third-party notices."
    restore_notices
    return 1
  fi
  commit_notices
  green "claudebar built and installed to ${BIN_DEST}"
}

# Tracks only symlinks this installer created, so uninstall does not delete
# manually created links that happen to share the same target.
record_installed_link() {
  local link="$1"
  case "$link" in
    /*) ;;
    *) link="$PWD/$link" ;;
  esac
  mkdir -p "$(dirname "$LINK_STATE")"
  if [ ! -f "$LINK_STATE" ] || ! grep -Fxq -- "$link" "$LINK_STATE"; then
    printf '%s\n' "$link" >> "$LINK_STATE"
  fi
}

is_recorded_link() {
  local link="$1"
  [ -f "$LINK_STATE" ] && grep -Fxq -- "$link" "$LINK_STATE"
}

# Makes `claudebar` runnable from any shell. Skips if it already resolves
# (e.g. a Homebrew install) so we never shadow it.
link_onto_path() {
  if command -v claudebar >/dev/null 2>&1; then
    return 0
  fi

  local dir target=""
  for dir in "/usr/local/bin" "$HOME/.local/bin" "$HOME/bin"; do
    case ":$PATH:" in *":$dir:"*) ;; *) continue ;; esac
    if [ -d "$dir" ] && [ -w "$dir" ]; then
      target="$dir"
      break
    fi
  done

  if [ -n "$target" ]; then
    ln -sf "$BIN_DEST" "$target/claudebar"
    record_installed_link "$target/claudebar"
    green "Linked claudebar onto PATH: ${target}/claudebar"
    return 0
  fi

  target="$HOME/.local/bin"
  mkdir -p "$target"
  ln -sf "$BIN_DEST" "$target/claudebar"
  record_installed_link "$target/claudebar"
  green "Linked claudebar → ${target}/claudebar"
  red "  ${target} is not on your PATH — the 'claudebar' command won't resolve yet."
  echo "  Add it:  echo 'export PATH=\"${target}:\$PATH\"' >> ~/.zshrc   # or ~/.bashrc, then restart your shell"
}

uninstall_claudebar() {
  local removed=0 link
  if [ -L "$BIN_DEST" ] || [ -f "$BIN_DEST" ] || [ -f "${BIN_DEST}-THIRD_PARTY_NOTICES.txt" ]; then
    rm -f "$BIN_DEST" "${BIN_DEST}-THIRD_PARTY_NOTICES.txt"
    green "Removed ${BIN_DEST} and its third-party notices."
    removed=1
  fi
  if [ -f "$LINK_STATE" ]; then
    while IFS= read -r link || [ -n "$link" ]; do
      [ -n "$link" ] || continue
      if [ -L "$link" ] && [ "$(readlink "$link")" = "$BIN_DEST" ]; then
        rm -f "$link"
        green "Removed symlink ${link}"
        removed=1
      fi
    done < "$LINK_STATE"
  fi
  for link in /usr/local/bin/claudebar "$HOME/.local/bin/claudebar" "$HOME/bin/claudebar"; do
    if [ -L "$link" ] && [ "$(readlink "$link")" = "$BIN_DEST" ] && ! is_recorded_link "$link"; then
      bold "Left manual/legacy symlink in place: ${link}"
      echo "  It was not created by the installer; remove it manually if desired: rm '${link}'"
    fi
  done
  rm -f "$LINK_STATE" 2>/dev/null || :
  if [ "$removed" -eq 0 ]; then
    bold "No claudebar installation found at ${BIN_DEST}."
  fi
  echo "Remove the Claude Code statusLine entry and config directory separately if desired."
}

check_nerd_font() {
  if command -v fc-list >/dev/null 2>&1; then
    if fc-list :family 2>/dev/null | grep -i 'nerd' >/dev/null; then
      return 0
    fi
  fi
  local dir
  for dir in "/usr/share/fonts" "/usr/local/share/fonts" "$HOME/.local/share/fonts" "$HOME/.fonts"; do
    if [ -d "$dir" ] && find "$dir" -maxdepth 1 \( -name '*Nerd*' -o -name '*nerd*' \) \( -name '*.ttf' -o -name '*.otf' \) -print -quit 2>/dev/null | grep . >/dev/null; then
      return 0
    fi
  done
  return 1
}

report_nerd_font() {
  if check_nerd_font; then
    green "✓ Nerd Font detected"
  else
    red "⚠ No Nerd Font detected. The statusline uses powerline glyphs — install a Nerd Font for best results: https://www.nerdfonts.com"
    if [ "$(uname -s)" = "Darwin" ]; then
      echo "  macOS:  brew install --cask font-hack-nerd-font"
    fi
    echo "Tip: run 'claudebar config' and choose the 'ascii' style for glyph-free rendering."
  fi
}

workdir=""

main() {
  local src_dir target installed=1

  if [ "${1:-}" = "--uninstall" ]; then
    uninstall_claudebar
    return
  fi

  configure_release

  if [ "$RELEASE_CHANNEL" = "beta" ]; then
    bold "⚠ Beta channel — installing the latest prerelease, which may be unstable."
  fi

  check_dependencies
  mkdir -p "$HOME/.claude"

  workdir=$(mktemp -d)
  trap 'rm -rf "$workdir"' EXIT
  src_dir=$(detect_source_dir)

  target=$(detect_target)
  if [ -n "$target" ]; then
    if install_prebuilt "$target" "$workdir"; then
      installed=0
    fi
  else
    bold "No prebuilt binary for $(uname -s)/$(uname -m) — skipping download"
  fi

  if [ "$installed" -ne 0 ] && [ -z "$RELEASE_VERSION" ]; then
    bold "Falling back to cargo build..."
    if install_from_source "$src_dir"; then
      installed=0
    fi
  fi

  if [ "$installed" -ne 0 ]; then
    if [ -n "$RELEASE_VERSION" ]; then
      red "Could not install requested release ${RELEASE_VERSION}; source fallback is disabled for pinned installs."
    else
      red "No installation method succeeded (no prebuilt binary for this platform and no local cargo build available)."
      echo "Install Rust (https://rustup.rs) and re-run from a checkout, or wait for a prebuilt release for your platform."
    fi
    exit 1
  fi

  if [ -n "${CLAUDEBAR_SKIP_SETUP:-}" ]; then
    echo "Skipping setup (CLAUDEBAR_SKIP_SETUP is set)"
  else
    "$BIN_DEST" setup --yes --force --binary-path "$BIN_DEST"
  fi
  link_onto_path

  echo ""
  bold "Installation complete."
  echo "Restart Claude Code — claudebar appears on the next turn."
  echo ""
  report_nerd_font
  echo ""
  echo "Troubleshooting: run 'claudebar doctor', or visit https://micschr0.github.io/claudebar/"
}

if [[ "${BASH_SOURCE[0]:-$0}" == "$0" ]]; then
  main "$@"
fi
