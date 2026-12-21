"""Generate or check the release notices from Cargo metadata and the toolchain."""

import argparse
import hashlib
import json
import re
import subprocess
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "docs/THIRD_PARTY_NOTICES.txt"
SUPPLEMENTS = ROOT / "scripts/license-supplements"
MUSL_TARGET = "x86_64-unknown-linux-musl"
# musl ships its notice outside the rust-std component; the version below is
# cross-checked against the libc.a that the release target actually links.
MUSL_COPYRIGHT = {
    "1.2.5": (
        "https://sources.debian.org/data/main/m/musl/1.2.5-3/COPYRIGHT",
        "musl-1.2.5-COPYRIGHT.txt",
    ),
}

# Upstream texts omitted from the published crates, keyed by reviewed version.
SUPPLEMENT_FILES = {
    ("libm", "0.2.16"): ("BSD-2-Clause.txt",),
    ("r-efi", "5.3.0"): ("Apache-2.0.txt", "LGPL-2.1.txt"),
    ("r-efi", "7.2.0"): ("Apache-2.0.txt", "LGPL-2.1.txt"),
    ("ratatui-termina", "0.1.0"): ("ratatui-termina.txt",),
    ("shlex", "2.0.1"): ("Apache-2.0.txt",),
    ("vtparse", "0.6.2"): ("vtparse.txt",),
    ("wezterm-input-types", "0.1.0"): ("wezterm-input-types.txt",),
    ("winapi-i686-pc-windows-gnu", "0.4.0"): ("winapi-gnu.txt",),
    ("winapi-x86_64-pc-windows-gnu", "0.4.0"): ("winapi-gnu.txt",),
}
NOTICE_NAME = re.compile(
    r"(licen[cs]es?|copying|copyright|notices?|unlicense|authors)([-_.].*)?",
    re.IGNORECASE,
)


def metadata(*args):
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", *args],
        cwd=ROOT,
    ))


def toolchain_output(*args):
    return subprocess.check_output(["rustc", *args], text=True, cwd=ROOT).strip()


class TextExtractor(HTMLParser):
    """Turns the toolchain's HTML copyright file into stable plain text."""

    BLOCKS = {"p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "tr", "pre", "br"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []

    def handle_starttag(self, tag, attrs):
        if tag in self.BLOCKS:
            self.parts.append("\n")

    def handle_endtag(self, tag):
        if tag in self.BLOCKS:
            self.parts.append("\n")

    def handle_data(self, data):
        self.parts.append(data)

    def text(self):
        lines = []
        for line in "".join(self.parts).splitlines():
            line = " ".join(line.split())
            if line or (lines and lines[-1]):
                lines.append(line)
        return "\n".join(lines).strip()


def runtime_components():
    """Reads the Rust standard library and musl libc that the release links."""
    toolchain = dict(
        line.split(": ", 1)
        for line in toolchain_output("-vV").splitlines() if ": " in line
    )
    sysroot = Path(toolchain_output("--print", "sysroot"))
    notice = sysroot / "share/doc/rust/COPYRIGHT-library.html"
    if not notice.is_file():
        raise SystemExit(f"{notice} is missing; install the rustc component of the toolchain")
    extractor = TextExtractor()
    extractor.feed(notice.read_text(encoding="utf-8"))
    rust_notice = extractor.text()
    if "Rust Standard Library" not in rust_notice:
        raise SystemExit(f"{notice} did not yield the Rust standard library notice")

    libdir = Path(toolchain_output("--print", "target-libdir", "--target", MUSL_TARGET))
    libc = libdir / "self-contained" / "libc.a"
    if not libc.is_file():
        raise SystemExit(f"{libc} is missing; run: rustup target add {MUSL_TARGET}")
    archive = libc.read_bytes()
    versions = {value.decode() for value in re.findall(rb"\x00(1\.[0-9]+\.[0-9]+)\x00", archive)}
    if len(versions) != 1:
        raise SystemExit(f"Cannot determine one musl version in {libc}: {sorted(versions)}")
    musl_version = versions.pop()
    if musl_version not in MUSL_COPYRIGHT:
        raise SystemExit(
            f"musl libc {musl_version} has no vendored COPYRIGHT. Add "
            f"scripts/license-supplements/musl-{musl_version}-COPYRIGHT.txt and register it "
            "in MUSL_COPYRIGHT."
        )
    musl_url, musl_file = MUSL_COPYRIGHT[musl_version]
    musl_notice = (SUPPLEMENTS / musl_file).read_text(encoding="utf-8-sig").rstrip()
    if "Permission is hereby granted" not in musl_notice:
        raise SystemExit(f"{SUPPLEMENTS / musl_file} is not a musl COPYRIGHT file")

    return {
        "rust": (toolchain, rust_notice),
        "musl": (musl_version, hashlib.sha256(archive).hexdigest(), musl_url, musl_notice),
    }


def build_dependencies(resolve):
    nodes = {node["id"]: node["deps"] for node in resolve["nodes"]}
    pending = [resolve["root"]]
    reachable = set()
    while pending:
        package = pending.pop()
        if package not in reachable:
            reachable.add(package)
            pending.extend(
                dep["pkg"] for dep in nodes[package]
                if any(kind["kind"] != "dev" for kind in dep["dep_kinds"])
            )
    return reachable


def notice_files(package):
    directory = Path(package["manifest_path"]).parent
    files = {
        path for path in directory.rglob("*")
        if NOTICE_NAME.fullmatch(path.name) and path.is_file()
    }
    if package["license_file"]:
        files.add(directory / package["license_file"])
    yield from ((path.relative_to(directory), path) for path in sorted(files))

    key = package["name"], package["version"]
    for name in SUPPLEMENT_FILES.get(key, ()):
        yield f"Supplement: {name}", SUPPLEMENTS / name


def render():
    graph = metadata("--all-features")
    root = graph["resolve"]["root"]
    packages = sorted(
        (package for package in graph["packages"] if package["id"] != root),
        key=lambda package: (package["name"], package["version"], package["source"] or ""),
    )
    config = graph["metadata"]["dist"]
    flags = []
    if config.get("all-features"):
        flags.append("--all-features")
    if not config.get("default-features", True):
        flags.append("--no-default-features")
    if config.get("features"):
        flags.extend(["--features", ",".join(config["features"])])
    builds = {
        target: build_dependencies(metadata("--filter-platform", target, *flags)["resolve"])
        for target in config["targets"]
    }
    texts = {}

    def remember(label, text):
        text = "\n".join(line.rstrip() for line in text.splitlines()).strip()
        if not text:
            raise SystemExit(f"{label}: empty license or attribution text")
        text_id = hashlib.sha256(text.encode("utf-8")).hexdigest()
        texts[text_id] = text
        return text_id[:16]

    runtime = runtime_components()
    toolchain, rust_notice = runtime["rust"]
    musl_version, libc_digest, musl_url, musl_notice = runtime["musl"]
    lines = [
        "claudebar — Third-party notices",
        "Generated by python3 scripts/third_party_notices.py. Do not edit.",
        "",
        f"Cargo inventory: {len(packages)} third-party packages, across all features and platforms.",
        "Release build targets are shown per crate (normal and build dependency edges;",
        "build-only code is not necessarily linked). Other entries cover source builds",
        "for other targets/features and development dependencies.",
        "Licenses are quoted as declared; alternatives do not imply simultaneous use.",
        "Copies of identical texts are shared by reference.",
        "",
        "Runtime components in the release binaries",
        "",
        f"Rust standard library {toolchain['release']} ({toolchain['commit-hash'][:9]}, {toolchain['commit-date']})",
        f"  Source: rustc {toolchain['release']} ({toolchain['commit-hash']}); "
        f"{MUSL_TARGET} std from the pinned toolchain is the reference platform "
        "for this notice (macOS and Linux ARM release binaries link their own "
        "target std from the same toolchain)",
        "  License: Apache-2.0 OR MIT",
        f"  Copyright notice: {remember('Rust standard library', rust_notice)}",
        "",
        f"musl libc {musl_version}",
        f"  Source: the musl libc compiled into each Linux musl archive; sha256 {libc_digest} is "
        f"exemplary for {MUSL_TARGET} (aarch64-unknown-linux-musl links the same musl source)",
        "  License: MIT, with the third-party portions named in its COPYRIGHT",
        f"  COPYRIGHT ({musl_url}): {remember('musl libc COPYRIGHT', musl_notice)}",
        "",
    ]
    for package in packages:
        name, version = package["name"], package["version"]
        license_info = package["license"] or package["license_file"]
        files = list(notice_files(package))
        if not license_info or not (
            package["license_file"] or (name, version) in SUPPLEMENT_FILES
            or any(path.name.lower().startswith(("licen", "copying", "unlicense")) for _, path in files)
        ):
            raise SystemExit(f"{name} {version}: missing license metadata or texts")
        targets = [target for target, ids in builds.items() if package["id"] in ids]
        lines.extend([
            f"{name} {version}",
            f"  Source: {package['source'] or 'local'}",
            f"  License: {license_info}",
            f"  Release build targets: {', '.join(targets) or 'none'}",
        ])
        for label, path in files:
            text = path.read_text(encoding="utf-8-sig")
            lines.append(f"  {label}: {remember(f'{name} {version} {label}', text)}")
        lines.append("")

    lines += ["License and attribution texts", ""]
    for text_id, text in sorted(texts.items()):
        lines.extend([f"----- {text_id[:16]} -----", text, ""])
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Fail if the notices are stale.")
    args = parser.parse_args()
    generated = render().encode("utf-8")
    if args.check:
        if not OUTPUT.is_file() or OUTPUT.read_bytes() != generated:
            raise SystemExit("Third-party notices are stale. Run python3 scripts/third_party_notices.py.")
        print("Third-party notices are up to date.")
    else:
        OUTPUT.write_bytes(generated)
