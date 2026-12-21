#!/usr/bin/env python3
"""Splice a generated release section into CHANGELOG.md.

Usage:
  python3 scripts/splice_changelog.py SECTION_FILE [CHANGELOG_FILE]

CHANGELOG_FILE defaults to CHANGELOG.md. The new release section is inserted
after the `## [Unreleased]` block so Unreleased stays at the top below the
`<!-- next-release -->` marker. If there is no Unreleased block, the section is
inserted directly after the marker. Bullets that moved from Unreleased into the
new release section are removed from Unreleased (and empty `###` subsections
are dropped). Duplicate version headings keep the first occurrence; each later
duplicate heading and its section body are dropped until the next line starting
with `## `.
"""
import re
import sys

MARKER = "<!-- next-release -->"
UNRELEASED_RE = re.compile(r"^##\s+\[Unreleased\]\s*$")
SECTION_HEADING_RE = re.compile(r"^##\s+\[")
BULLET_RE = re.compile(r"^\s*[-*+]\s+")
VERSION_HEADING_RE = re.compile(
    r"^## \[([0-9]+\.[0-9]+\.[0-9]+(?:-[a-zA-Z]+\.[0-9]+)?)\]"
)


def is_bullet(line):
    return bool(BULLET_RE.match(line))


def trim_blank(lines):
    start = 0
    end = len(lines)
    while start < end and not lines[start].strip():
        start += 1
    while end > start and not lines[end - 1].strip():
        end -= 1
    return lines[start:end]


def clean_unreleased(block_lines, released_bullets):
    heading = block_lines[0]
    body = [
        line
        for line in block_lines[1:]
        if not (is_bullet(line) and line.strip() in released_bullets)
    ]

    preamble = []
    subsections = []
    for line in body:
        if line.startswith("### "):
            subsections.append((line, []))
        elif subsections:
            subsections[-1][1].append(line)
        else:
            preamble.append(line)

    result = [heading]
    preamble = trim_blank(preamble)
    if preamble:
        result.extend([""] + preamble)
    for sub_heading, content in subsections:
        content = trim_blank(content)
        if not content:
            continue
        result.extend(["", sub_heading] + content)
    return result


def splice_changelog(changelog_text, section_text):
    lines = changelog_text.splitlines()
    section_lines = trim_blank(section_text.splitlines())
    if not section_lines:
        raise ValueError("section file is empty")
    if not SECTION_HEADING_RE.match(section_lines[0]):
        raise ValueError("section file must start with a '## [<version>]' heading")

    marker_idx = next(
        (i for i, line in enumerate(lines) if MARKER in line), None
    )
    if marker_idx is None:
        raise ValueError(f"CHANGELOG is missing the {MARKER} marker")

    unreleased_idx = next(
        (i for i, line in enumerate(lines) if UNRELEASED_RE.match(line)), None
    )
    if unreleased_idx is not None:
        if unreleased_idx < marker_idx:
            raise ValueError(
                "## [Unreleased] must appear below the next-release marker"
            )
        block_end = len(lines)
        for i in range(unreleased_idx + 1, len(lines)):
            if lines[i].startswith("## "):
                block_end = i
                break
        released_bullets = {
            line.strip() for line in section_lines if is_bullet(line)
        }
        block = clean_unreleased(lines[unreleased_idx:block_end], released_bullets)
        prefix = trim_blank(lines[:unreleased_idx])
        suffix = trim_blank(lines[block_end:])
        result = prefix + [""] + block + [""] + section_lines
        if suffix:
            result += [""] + suffix
    else:
        prefix = lines[: marker_idx + 1]
        suffix = trim_blank(lines[marker_idx + 1 :])
        result = prefix + [""] + section_lines
        if suffix:
            result += [""] + suffix

    seen = set()
    deduped = []
    skipping_duplicate = False
    for line in result:
        if skipping_duplicate:
            if line.startswith("## "):
                skipping_duplicate = False
            else:
                continue
        match = VERSION_HEADING_RE.match(line)
        if match:
            version = match.group(1)
            if version in seen:
                skipping_duplicate = True
                continue
            seen.add(version)
        deduped.append(line)
    deduped = trim_blank(deduped)
    return "\n".join(deduped) + "\n"


def read_text(path, label):
    try:
        with open(path, encoding="utf-8") as handle:
            return handle.read()
    except OSError as exc:
        raise ValueError(f"cannot read {label} {path}: {exc}") from exc


def main(argv):
    if len(argv) not in (1, 2):
        print(
            "usage: python3 scripts/splice_changelog.py SECTION_FILE [CHANGELOG_FILE]",
            file=sys.stderr,
        )
        return 2
    section_path = argv[0]
    changelog_path = argv[1] if len(argv) == 2 else "CHANGELOG.md"
    try:
        section_text = read_text(section_path, "section file")
        changelog_text = read_text(changelog_path, "changelog")
        updated = splice_changelog(changelog_text, section_text)
        with open(changelog_path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(updated)
    except (ValueError, OSError) as exc:
        print(f"splice_changelog.py: error: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
