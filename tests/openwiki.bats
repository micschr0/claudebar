#!/usr/bin/env bats
# Bats coverage for scripts/check_openwiki_freshness.py.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/.." && pwd)"
  SCRIPTS="$REPO_ROOT/scripts"
  TMP_REPO="$BATS_TEST_TMPDIR/repo"
  mkdir -p "$TMP_REPO/openwiki"
  git -C "$TMP_REPO" init -q
  git -C "$TMP_REPO" config user.email test@example.com
  git -C "$TMP_REPO" config user.name Test
}

commit_source() {
  printf 'source %s\n' "$1" > "$TMP_REPO/README.md"
  git -C "$TMP_REPO" add README.md
  git -C "$TMP_REPO" commit -qm "docs: source $1"
}

@test "check_openwiki_freshness accepts a source commit followed by a wiki commit" {
  commit_source one
  source_rev="$(git -C "$TMP_REPO" rev-parse HEAD)"
  printf '{"status":"complete","language":"en","gitHead":"%s"}\n' \
    "$source_rev" > "$TMP_REPO/openwiki/.last-update.json"
  printf 'wiki\n' > "$TMP_REPO/openwiki/index.md"
  git -C "$TMP_REPO" add openwiki
  git -C "$TMP_REPO" commit -qm "docs(openwiki): refresh wiki"

  run python3 "$SCRIPTS/check_openwiki_freshness.py" "$TMP_REPO"
  [ "$status" -eq 0 ]
  [[ "$output" == *"freshness metadata OK"* ]]
}

@test "check_openwiki_freshness rejects an OpenWiki-only gitHead" {
  commit_source one
  printf 'old wiki\n' > "$TMP_REPO/openwiki/index.md"
  git -C "$TMP_REPO" add openwiki
  git -C "$TMP_REPO" commit -qm "docs(openwiki): refresh wiki"
  wiki_rev="$(git -C "$TMP_REPO" rev-parse HEAD)"

  printf '{"status":"complete","language":"en","gitHead":"%s"}\n' \
    "$wiki_rev" > "$TMP_REPO/openwiki/.last-update.json"
  git -C "$TMP_REPO" add openwiki
  git -C "$TMP_REPO" commit -qm "docs(openwiki): record wiki commit"

  run python3 "$SCRIPTS/check_openwiki_freshness.py" "$TMP_REPO"
  [ "$status" -eq 1 ]
  [[ "$output" == *"OpenWiki-only commit"* ]]
}

@test "check_openwiki_freshness rejects source changes after the recorded gitHead" {
  commit_source one
  source_rev="$(git -C "$TMP_REPO" rev-parse HEAD)"
  printf '{"status":"complete","language":"en","gitHead":"%s"}\n' \
    "$source_rev" > "$TMP_REPO/openwiki/.last-update.json"
  printf 'wiki\n' > "$TMP_REPO/openwiki/index.md"
  git -C "$TMP_REPO" add openwiki
  git -C "$TMP_REPO" commit -qm "docs(openwiki): refresh wiki"
  commit_source two

  run python3 "$SCRIPTS/check_openwiki_freshness.py" "$TMP_REPO"
  [ "$status" -eq 1 ]
  [[ "$output" == *"source files changed"* ]]
}
