#!/usr/bin/env bash
set -euo pipefail

repo_root="${1:-$(git rev-parse --show-toplevel)}"
cd "$repo_root"
repo_root="$(pwd)"

if ! command -v lychee >/dev/null 2>&1; then
  echo "lychee 0.24.2 is required for the Markdown link check" >&2
  exit 1
fi

mapfile -t docs < <(git ls-files '*.md' ':!openwiki/**' ':!video/archive/**')
lychee --offline --no-progress --include-fragments=anchor-only --root-dir "$repo_root" "${docs[@]}"
