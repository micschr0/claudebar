#!/usr/bin/env python3
"""Check that relative Markdown links and inline-code repo paths exist as tracked files."""

import os
import posixpath
import re
import subprocess
import sys
import urllib.parse

ROOT = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip()


def tracked_files():
    out = subprocess.check_output(["git", "-C", ROOT, "ls-files"], text=True)
    return set(out.splitlines())


TRACKED = tracked_files()

# Hand-maintained documentation only; openwiki/ and video/ are generated or notes.
DOCS = sorted(
    f
    for f in TRACKED
    if (f in ("AGENTS.md", "README.md") or (f.startswith("docs/") and f.endswith(".md")))
)

# Optional convention files documented in docs/agents/domain.md: absence is intentional.
ALLOW_MISSING = {"GLOSSARY.md", "GLOSSARY-MAP.md", "docs/adr"}

PREFIXES = ("docs/", "scripts/", "src/", "tests/", ".github/")
FENCE_RE = re.compile(r"^\s*(```+|~~~+)")
# [text](target) / ![alt](target), with optional <...> and optional title.
LINK_RE = re.compile(r"!?\[[^\]]*\]\(\s*(?:<([^<>]+)>|([^)\s]+))(?:\s+[\"'][^\"']*[\"'])?\s*\)")
REF_RE = re.compile(r"^\s*\[[^\]]+\]:\s*(?:<([^<>]+)>|(\S+))")
SCHEME_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")


def exists(path):
    path = path.strip()
    if path in TRACKED:
        return True
    prefix = path.rstrip("/") + "/"
    return path.endswith("/") and any(item.startswith(prefix) for item in TRACKED)


def skipped_target(target):
    if target.startswith(("http://", "https://", "mailto:", "#")):
        return True
    return any(ch in target for ch in "*?{}")


def link_ok(doc, raw):
    target = raw.strip()
    if skipped_target(target):
        return True
    if target.startswith("repo://"):
        path = target[len("repo://") :].split("#", 1)[0]
        return exists(path)
    if SCHEME_RE.match(target):
        return True
    path = urllib.parse.unquote(target.split("#", 1)[0].split("?", 1)[0])
    if not path:
        return True
    if path.startswith("/"):
        resolved = path.lstrip("/")
    else:
        resolved = posixpath.normpath(posixpath.join(posixpath.dirname(doc), path))
    if resolved.startswith("../"):
        return False
    if resolved in ALLOW_MISSING or resolved.rstrip("/") in ALLOW_MISSING:
        return True
    return exists(resolved)


def looks_like_repo_path(token):
    if not token or token.startswith(("-", "~", "/", "http://", "https://", "mailto:")):
        return False
    if any(ch in token for ch in "<>*?${}"):
        return False
    if token.endswith(".md"):
        return True
    return token.startswith(PREFIXES)


def code_ok(token):
    token = re.sub(r":\d+(?:-\d+)?$", "", token)
    if token in ALLOW_MISSING or token.rstrip("/") in ALLOW_MISSING:
        return True
    return exists(token)


def main():
    errors = []
    checked = 0
    for doc in DOCS:
        with open(os.path.join(ROOT, doc), encoding="utf-8") as fh:
            lines = fh.read().splitlines()
        in_fence = False
        for number, line in enumerate(lines, start=1):
            if FENCE_RE.match(line):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            for regex in (LINK_RE, REF_RE):
                for match in regex.finditer(line):
                    target = match.group(1) or match.group(2)
                    checked += 1
                    if not link_ok(doc, target):
                        errors.append(f"{doc}:{number}: missing link target {target!r}")
            for match in re.finditer(r"(`+)(.+?)\1", line):
                for raw in match.group(2).split():
                    token = raw.strip("()[]{}.,;:'\"")
                    if not looks_like_repo_path(token):
                        continue
                    checked += 1
                    if not code_ok(token):
                        errors.append(f"{doc}:{number}: missing referenced path {token!r}")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        print(f"{len(errors)} missing reference(s) across {len(DOCS)} markdown files", file=sys.stderr)
        return 1
    print(f"Checked {checked} references across {len(DOCS)} markdown files; all exist.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
