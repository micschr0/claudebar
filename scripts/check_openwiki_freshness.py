#!/usr/bin/env python3
"""Validate that openwiki/.last-update.json points at a source commit."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

GIT_HEAD_RE = re.compile(r"^[0-9a-f]{40}$")


def git(repo: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        check=check,
        capture_output=True,
        text=True,
    )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Check openwiki/.last-update.json against the checkout."
    )
    parser.add_argument("repo", nargs="?", default=".", help="repository root")
    args = parser.parse_args()
    repo = Path(args.repo).resolve()
    metadata_path = repo / "openwiki" / ".last-update.json"

    try:
        metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: cannot read {metadata_path}: {exc}", file=sys.stderr)
        return 1

    if metadata.get("status") != "complete":
        print("error: openwiki/.last-update.json status is not complete", file=sys.stderr)
        return 1
    if metadata.get("language") != "en":
        print("error: openwiki/.last-update.json language is not en", file=sys.stderr)
        return 1

    git_head = metadata.get("gitHead")
    if not isinstance(git_head, str) or not GIT_HEAD_RE.fullmatch(git_head):
        print("error: openwiki/.last-update.json has no valid gitHead", file=sys.stderr)
        return 1

    if git(repo, "cat-file", "-e", f"{git_head}^{{commit}}", check=False).returncode != 0:
        print(
            f"warning: gitHead {git_head} is not available locally "
            "(history may have been rewritten); skipping git checks",
            file=sys.stderr,
        )
        return 0

    changed = git(
        repo, "diff-tree", "--root", "--no-commit-id", "--name-only", "-r", git_head
    ).stdout.splitlines()
    if all(path.startswith("openwiki/") for path in changed):
        print(
            "error: gitHead points to an OpenWiki-only commit; finish the update "
            "lifecycle against the source commit before committing openwiki/",
            file=sys.stderr,
        )
        return 1

    later = git(
        repo,
        "diff",
        "--name-only",
        git_head,
        "HEAD",
        "--",
        ".",
        ":(top,exclude)openwiki/**",
    ).stdout.splitlines()
    if later:
        print(
            "error: source files changed since the recorded OpenWiki update:",
            file=sys.stderr,
        )
        for path in later[:10]:
            print(f"  {path}", file=sys.stderr)
        if len(later) > 10:
            print(f"  ... and {len(later) - 10} more", file=sys.stderr)
        return 1

    print(f"OpenWiki freshness metadata OK (gitHead {git_head[:12]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
