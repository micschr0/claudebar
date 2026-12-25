#!/usr/bin/env bash
set -euo pipefail

REPO=micschr0/claudebar
GH_HOST_NAME=github.com
REGISTRY=https://registry.npmjs.org
tmp=""

cleanup() {
  if [[ -n "$tmp" ]]; then
    rm -rf "$tmp"
    tmp=""
  fi
}
trap cleanup EXIT

die() {
  cleanup
  printf 'release-verify: %s\n' "$*" >&2
  exit 1
}

gh_public() {
  GH_HOST="$GH_HOST_NAME" gh "$@"
}

npm_public() {
  npm --registry="$REGISTRY" --@micschr0:registry="$REGISTRY" "$@"
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    return 1
  fi
}

verify_attestation() {
  local archive=$1 output
  if output=$(gh_public attestation verify "$archive" \
    --repo "$REPO" \
    --signer-workflow "$REPO/.github/workflows/release.yml" 2>&1); then
    printf 'release-verify: provenance verified\n' >&2
  else
    # Attestations are best-effort in the release workflow (see SECURITY.md).
    printf 'release-verify: warning: provenance not verified; continuing after SHA256 check\n' >&2
    printf '%s\n' "$output" >&2
  fi
}

verify_release() {
  local version=$1 release_info is_pre assets asset host_target archive actual
  local main_pkg='@micschr0/claudebar' package channel pkg_version tags_json
  local release_conclusion conclusion runs

  [[ "$version" =~ ^[0-9]{4}\.[1-9][0-9]*\.(0|[1-9][0-9]*)(-beta\.[1-9][0-9]*)?$ ]] ||
    die "invalid CalVer version: $version"

  release_info=$(gh_public release view "$version" -R "$REPO" --json isPrerelease,assets -q '.isPrerelease, (.assets[].name)') ||
    die "could not read GitHub release: $version"
  is_pre=$(printf '%s\n' "$release_info" | sed -n '1p')
  assets=$(printf '%s\n' "$release_info" | sed '1d')
  if [[ "$version" == *-beta.* ]]; then
    [[ "$is_pre" == "true" ]] || die "$version must be marked as a prerelease"
  else
    [[ "$is_pre" == "false" ]] || die "$version must not be marked as a prerelease"
  fi

  for asset in \
    claudebar-aarch64-apple-darwin.tar.gz \
    claudebar-aarch64-apple-darwin.tar.gz.sha256 \
    claudebar-aarch64-unknown-linux-musl.tar.gz \
    claudebar-aarch64-unknown-linux-musl.tar.gz.sha256 \
    claudebar-x86_64-apple-darwin.tar.gz \
    claudebar-x86_64-apple-darwin.tar.gz.sha256 \
    claudebar-x86_64-unknown-linux-musl.tar.gz \
    claudebar-x86_64-unknown-linux-musl.tar.gz.sha256 \
    sha256.sum; do
    grep -Fxq "$asset" <<< "$assets" || die "missing release asset: $asset"
  done

  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) host_target=x86_64-unknown-linux-musl ;;
    Linux-aarch64 | Linux-arm64) host_target=aarch64-unknown-linux-musl ;;
    Darwin-x86_64) host_target=x86_64-apple-darwin ;;
    Darwin-arm64) host_target=aarch64-apple-darwin ;;
    *) die "unsupported host platform: $(uname -s)-$(uname -m)" ;;
  esac
  archive="claudebar-$host_target.tar.gz"
  tmp=$(mktemp -d)
  gh_public release download "$version" -R "$REPO" --pattern "$archive" --pattern "$archive.sha256" --dir "$tmp" ||
    die "could not download $archive"

  local expected actual_hash
  expected=$(awk -v archive="$archive" '{ name=$2; sub(/^\*/, "", name); if (name == archive) { print $1; exit } }' "$tmp/$archive.sha256") ||
    die "could not read checksum file for $archive"
  [[ -n "$expected" ]] || die "checksum file has no entry for $archive"
  actual_hash=$(sha256_of "$tmp/$archive") || die "sha256sum or shasum is required"
  [[ "$actual_hash" == "$expected" ]] || die "checksum mismatch: $archive"

  verify_attestation "$tmp/$archive"
  tar -xzf "$tmp/$archive" -C "$tmp" || die "could not extract $archive"
  actual=$("$tmp/claudebar-$host_target/claudebar" --version) || die "binary failed to run: $archive"
  [[ "$actual" == "claudebar $version" ]] ||
    die "binary version mismatch: expected claudebar $version, got $actual"
  cleanup

  channel=latest
  if [[ "$version" == *-beta.* ]]; then channel=beta; fi
  for package in "$main_pkg" "$main_pkg-darwin-x64" "$main_pkg-darwin-arm64" "$main_pkg-linux-x64" "$main_pkg-linux-arm64"; do
    pkg_version=$(npm_public view "$package@$version" version) ||
      die "could not query npm for $package@$version"
    [[ "$pkg_version" == "$version" ]] || die "npm package missing: $package@$version"

    tags_json=$(npm_public view "$package" dist-tags --json) ||
      die "could not query npm dist-tags for $package"
    if ! node - "$package" "$tags_json" "$version" "$channel" <<'JS'
const [pkg, raw, version, channel] = process.argv.slice(2);
let tags;
try {
  tags = JSON.parse(raw);
} catch {
  console.error(`release-verify: invalid npm dist-tags JSON for ${pkg}`);
  process.exit(1);
}
const parts = value => {
  const m = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/.exec(value || "");
  if (!m) return null;
  return [BigInt(m[1]), BigInt(m[2]), BigInt(m[3]), m[4] ? 0n : 1n, BigInt(m[4] || 0)];
};
const compare = (left, right) => {
  for (let i = 0; i < left.length; i++) {
    if (left[i] !== right[i]) return left[i] < right[i] ? -1 : 1;
  }
  return 0;
};
if (!/^\d+\.\d+\.\d+$/.test(tags.latest || "")) {
  console.error(`release-verify: npm latest dist-tag for ${pkg} is not stable: ${tags.latest ?? "missing"}`);
  process.exit(1);
}
if (tags.beta !== undefined && !/^\d+\.\d+\.\d+-beta\.\d+$/.test(tags.beta || "")) {
  console.error(`release-verify: npm beta dist-tag for ${pkg} is not a beta version: ${tags.beta ?? "missing"}`);
  process.exit(1);
}
const current = tags[channel];
const currentParts = parts(current);
const versionParts = parts(version);
if (!currentParts || !versionParts) {
  console.error(`release-verify: npm ${channel} dist-tag for ${pkg} is missing or invalid: ${current ?? "missing"}`);
  process.exit(1);
}
if (current !== version && compare(currentParts, versionParts) <= 0) {
  console.error(`release-verify: npm ${channel} dist-tag for ${pkg} is ${current}; expected ${version} or newer`);
  process.exit(1);
}
JS
    then
      die "npm dist-tag check failed for $package"
    fi
  done

  release_conclusion=$(gh_public run list -R "$REPO" --workflow=verify-install.yml --event release --branch "$version" --limit 1 --json conclusion -q '.[0].conclusion') ||
    die "could not query verify-install workflow for $version"
  conclusion=$release_conclusion
  if [[ "$release_conclusion" != "success" ]]; then
    runs=$(gh_public api --paginate --slurp "repos/$REPO/actions/workflows/verify-install.yml/runs?event=workflow_dispatch&branch=main&per_page=100") ||
      die "could not query manual verify-install runs for $version"
    conclusion=$(node -e '
const fs = require("node:fs");
const [version] = process.argv.slice(1);
let pages;
try {
  pages = JSON.parse(fs.readFileSync(0, "utf8"));
} catch {
  console.error("release-verify: invalid verify-install workflow response");
  process.exit(1);
}
const runs = pages.flatMap(page => Array.isArray(page) ? page : page.workflow_runs || []);
const match = runs.find(run =>
  run.event === "workflow_dispatch"
  && run.head_branch === "main"
  && run.display_title === `Verify install.sh ${version}`);
if (match) process.stdout.write(match.conclusion || "");
' "$version" <<< "$runs") || die "could not parse verify-install workflow response for $version"
    [[ -n "$conclusion" ]] || conclusion=$release_conclusion
  fi
  [[ "$conclusion" == "success" ]] ||
    die "verify-install workflow for $version is not successful: ${conclusion:-missing}"

  printf 'release-verify: %s OK\n' "$version"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  [[ $# -eq 1 ]] || {
    echo "usage: release-verify.sh <version>" >&2
    exit 1
  }
  verify_release "$1"
fi
