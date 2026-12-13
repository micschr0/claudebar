"""Generate or check the license files shipped with the bundled fonts.

Every embedded text and font file is pinned to the SHA-256 of its upstream
source, so an edited or outdated copy fails --check without network access.
"""

import argparse
import hashlib
import re
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NERD = "https://raw.githubusercontent.com/ryanoasis/nerd-fonts"
SPDX = "https://raw.githubusercontent.com/spdx/license-list-data/v3.28.0/text"

SOURCES = {
    "docs/assets/fonts/LICENSE.txt": {
        "font": "docs/assets/fonts/SymbolsNerdFontMono.woff2",
        "title": "Symbols Nerd Font Mono — third-party licenses",
        "lead": (
            "SymbolsNerdFontMono.woff2 is a WOFF2 subset of Symbols Nerd Font Mono\n"
            "from Nerd Fonts 3.4.0. Copyright (c) 2016, Ryan McIntyre.\n"
            "The subset ships only Font Awesome, Material Design, Octicons,\n"
            "Powerline and Powerline Extra Symbols glyphs."
        ),
        "texts": {
            "Symbols Nerd Font Mono": f"{NERD}/v3.4.0/patched-fonts/NerdFontsSymbolsOnly/LICENSE",
            "Nerd Fonts": f"{NERD}/v3.4.0/LICENSE",
            "Font Awesome": f"{NERD}/v3.4.0/src/glyphs/font-awesome/LICENSE.txt",
            "Material Design Icons": f"{NERD}/v3.4.0/src/glyphs/materialdesign/LICENSE",
            "Octicons": f"{NERD}/v3.4.0/src/glyphs/octicons/LICENSE",
            "Powerline Extra Symbols": f"{NERD}/v3.4.0/src/glyphs/powerline-extra/LICENSE",
            "Powerline Symbols": f"{NERD}/v3.4.0/src/glyphs/powerline-symbols/LICENSE.txt",
            "Apache-2.0": "https://www.apache.org/licenses/LICENSE-2.0.txt",
            "CC-BY-4.0": f"{SPDX}/CC-BY-4.0.txt",
        },
    },
    "video/public/fonts/LICENSE.txt": {
        "font": "video/public/fonts/HackNerdFontMono-Regular.ttf",
        "title": "Hack Nerd Font Mono — third-party licenses",
        "lead": (
            "HackNerdFontMono-Regular.ttf is the unmodified Hack Nerd Font Mono file\n"
            "from Nerd Fonts 3.3.0, which patches Hack with the glyph sets named below.\n"
            "Weather Icons is by Erik Flowers, Codicons by Microsoft Corporation,\n"
            "Devicons by Theodore Vorillas."
        ),
        "texts": {
            "Hack Nerd Font Mono": f"{NERD}/v3.3.0/patched-fonts/Hack/Regular/LICENSE.md",
            "Nerd Fonts": f"{NERD}/v3.3.0/LICENSE",
            "Codicons": f"{NERD}/v3.3.0/src/glyphs/codicons/LICENSE.txt",
            "Font Awesome": f"{NERD}/v3.3.0/src/glyphs/font-awesome/LICENSE.txt",
            "Material Design Icons": f"{NERD}/v3.3.0/src/glyphs/materialdesign/LICENSE",
            "Octicons": f"{NERD}/v3.3.0/src/glyphs/octicons/LICENSE",
            "Pomicons": f"{NERD}/v3.3.0/src/glyphs/pomicons/LICENSE",
            "Powerline Extra Symbols": f"{NERD}/v3.3.0/src/glyphs/powerline-extra/LICENSE",
            "Powerline Symbols": f"{NERD}/v3.3.0/src/glyphs/powerline-symbols/LICENSE.txt",
            "Weather Icons": f"{NERD}/v3.3.0/src/glyphs/weather-icons/OFL.txt",
            "Apache-2.0": "https://www.apache.org/licenses/LICENSE-2.0.txt",
            "CC-BY-4.0": f"{SPDX}/CC-BY-4.0.txt",
            "Devicon": "https://raw.githubusercontent.com/devicons/devicon/04e093260dc29ea3effc89d3948479d6773b5d3a/LICENSE",
            "Devicons": "https://raw.githubusercontent.com/vorillaz/devicons/8947499eeac633315de2a76fde08fc71619dd4ba/LICENSE",
            "Font Awesome Extension": "https://raw.githubusercontent.com/AndreLZGava/font-awesome-extension/09d80249058ee8018a45da30add4339289dbb466/LICENCE",
            "Font Logos": "https://raw.githubusercontent.com/lukas-w/font-logos/v1.3.0/LICENSE",
            "IEC Power Symbols": "https://raw.githubusercontent.com/jloughry/Unicode/d50497815991a1e44563a99b8fbd52913bb33d46/LICENSE.txt",
            "Seti-UI": "https://raw.githubusercontent.com/jesseweed/seti-ui/2d6c5e68b4ded73c92dac291845ee44e1182d511/LICENSE.md",
        },
    },
}

# SHA-256 of every upstream text above and of the shipped font files.
PINS = {
    "docs/assets/fonts/SymbolsNerdFontMono.woff2": "e33a0a84451a3b20fb629608bb28838040185f9de18a3490559383afdc1fce8c",
    "video/public/fonts/HackNerdFontMono-Regular.ttf": "b6b3a81c25611de86e41ff66a85b18d85d3154f23429bf8e23fee4781d00fc7b",
    f"{NERD}/v3.4.0/patched-fonts/NerdFontsSymbolsOnly/LICENSE": "4164518b1370c5f61096f1e2f3f99f4fca58c4f5f4876c31a7dc7db1c30b2d43",
    f"{NERD}/v3.3.0/patched-fonts/Hack/Regular/LICENSE.md": "975f4e3121924d086eec4211913515ab253e0b059fdeccfb616f0933c6d9a5fb",
    f"{NERD}/v3.4.0/LICENSE": "c805d804b2d9806fcabf7ff4e6c8b3f67eba1b56ead8ac339940ca1d69dc6751",
    f"{NERD}/v3.3.0/LICENSE": "c805d804b2d9806fcabf7ff4e6c8b3f67eba1b56ead8ac339940ca1d69dc6751",
    f"{NERD}/v3.4.0/src/glyphs/codicons/LICENSE.txt": "95df2e9564862e51d69683a899b6dcc8218d577057bdf67322880769ff85f29e",
    f"{NERD}/v3.4.0/src/glyphs/font-awesome/LICENSE.txt": "e939f0d8b2c2a601506ff781c197a1211a29a36d7b6eca3cdc94812b00b7da5b",
    f"{NERD}/v3.4.0/src/glyphs/materialdesign/LICENSE": "851f7d948bdf4051c85885a2856df5339d987fdd1c90b0af2b349de792ab5fe5",
    f"{NERD}/v3.4.0/src/glyphs/octicons/LICENSE": "b3117844f72a05a1edfefbb720d6826585efdb758caed7d32c179adf4a91e4d3",
    f"{NERD}/v3.4.0/src/glyphs/pomicons/LICENSE": "7d56bdde142b3e867fe75bb808143384ae212e1292493ce967fc4adac61b8c7c",
    f"{NERD}/v3.4.0/src/glyphs/powerline-extra/LICENSE": "584d8e2bc81bb25407a22bcc83f2dfa1f28a4764df2ca3f0ef7392e3af7e3aa3",
    f"{NERD}/v3.4.0/src/glyphs/powerline-symbols/LICENSE.txt": "c45b46fb537fe5b85b3ceb2c42870fdeceb4b9fed32e92aa00f08036268f8533",
    f"{NERD}/v3.4.0/src/glyphs/weather-icons/OFL.txt": "58f762de2822aa42f76cd98b7788ac2ed2a77132945e7c10d10b6f10147a4f72",
    f"{NERD}/v3.3.0/src/glyphs/codicons/LICENSE.txt": "95df2e9564862e51d69683a899b6dcc8218d577057bdf67322880769ff85f29e",
    f"{NERD}/v3.3.0/src/glyphs/font-awesome/LICENSE.txt": "e939f0d8b2c2a601506ff781c197a1211a29a36d7b6eca3cdc94812b00b7da5b",
    f"{NERD}/v3.3.0/src/glyphs/materialdesign/LICENSE": "851f7d948bdf4051c85885a2856df5339d987fdd1c90b0af2b349de792ab5fe5",
    f"{NERD}/v3.3.0/src/glyphs/octicons/LICENSE": "b3117844f72a05a1edfefbb720d6826585efdb758caed7d32c179adf4a91e4d3",
    f"{NERD}/v3.3.0/src/glyphs/pomicons/LICENSE": "7d56bdde142b3e867fe75bb808143384ae212e1292493ce967fc4adac61b8c7c",
    f"{NERD}/v3.3.0/src/glyphs/powerline-extra/LICENSE": "584d8e2bc81bb25407a22bcc83f2dfa1f28a4764df2ca3f0ef7392e3af7e3aa3",
    f"{NERD}/v3.3.0/src/glyphs/powerline-symbols/LICENSE.txt": "c45b46fb537fe5b85b3ceb2c42870fdeceb4b9fed32e92aa00f08036268f8533",
    f"{NERD}/v3.3.0/src/glyphs/weather-icons/OFL.txt": "58f762de2822aa42f76cd98b7788ac2ed2a77132945e7c10d10b6f10147a4f72",
    "https://www.apache.org/licenses/LICENSE-2.0.txt": "283ea6cc2997a1a70da0049e09adf9317bb60ca1b51279b65196b83a69e1996b",
    f"{SPDX}/CC-BY-4.0.txt": "4c3c0cad4496cdf420b45909eeba725243fb7709878fc1f8dff9e39357773b46",
    "https://raw.githubusercontent.com/devicons/devicon/04e093260dc29ea3effc89d3948479d6773b5d3a/LICENSE": "35a8bb686e0ec4f23368612b1771b0e0b7ec34bb085c4618c5d84b8fef50fc1e",
    "https://raw.githubusercontent.com/vorillaz/devicons/8947499eeac633315de2a76fde08fc71619dd4ba/LICENSE": "1847e0e0698142ed4347c1441a9fa81c8fbddd44b1d8bbcd5e3647f991759d7f",
    "https://raw.githubusercontent.com/AndreLZGava/font-awesome-extension/09d80249058ee8018a45da30add4339289dbb466/LICENCE": "8f1e75767e293db8804b10a072877ade6dd5e331e1847e5a9982f34557ec899d",
    "https://raw.githubusercontent.com/lukas-w/font-logos/v1.3.0/LICENSE": "79d0fc44716007dddc375601bca8879ad45bc1165bf9342b7a16572b4f41abe8",
    "https://raw.githubusercontent.com/jloughry/Unicode/d50497815991a1e44563a99b8fbd52913bb33d46/LICENSE.txt": "8e35fcbd083a5079306d6e8646c3241b38191f971460aeec2d05bbc6946cbbcb",
    "https://raw.githubusercontent.com/jesseweed/seti-ui/2d6c5e68b4ded73c92dac291845ee44e1182d511/LICENSE.md": "a2def52c9b796e2201cca7c4386cd2db793f4394b549d650af0e2309e5704963",
}
MARKER = re.compile(r"^----- (.+?) \| (\S+) \| sha256:([0-9a-f]{64}) -----$", re.MULTILINE)


def normalize(text):
    return "\n".join(line.rstrip() for line in text.splitlines()).strip()


def digest(text):
    return hashlib.sha256(text.encode("utf-8") if isinstance(text, str) else text).hexdigest()


def check_font(config):
    if digest((ROOT / config["font"]).read_bytes()) != PINS[config["font"]]:
        return f"{config['font']} does not match its pinned SHA-256"
    return None


def render(config):
    if problem := check_font(config):
        raise SystemExit(problem)
    body = [config["title"], config["lead"]]
    for key, url in config["texts"].items():
        with urllib.request.urlopen(url, timeout=30) as response:
            text = normalize(response.read().decode("utf-8-sig"))
        if digest(text) != PINS[url]:
            raise SystemExit(f"{url} no longer matches its pinned SHA-256")
        body.append(f"----- {key} | {url} | sha256:{PINS[url]} -----\n\n{text}")
    return "\n\n".join(body) + "\n"


def check(path, config):
    if problem := check_font(config):
        return problem
    sections = MARKER.split(path.read_text(encoding="utf-8"))
    if len(sections) != 1 + 4 * len(config["texts"]):
        return f"{path}: expected {len(config['texts'])} license sections"
    if sections[0].strip() != f"{config['title']}\n\n{config['lead']}":
        return f"{path}: header or lead text changed"
    for index, (key, url) in enumerate(config["texts"].items()):
        found_key, found_url, found_hash, text = sections[1 + 4 * index:5 + 4 * index]
        if found_key != key:
            return f"{path}: expected section {key!r}, found {found_key!r}"
        if found_url != url or found_hash != PINS[url]:
            return f"{path}: {key} no longer points at the pinned {url}"
        if digest(text.strip()) != found_hash:
            return f"{path}: {key} text differs from {url}"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Fetch the pinned sources and rewrite the files.")
    parser.add_argument("--check", action="store_true", help="Verify the files against their pins, offline.")
    args = parser.parse_args()
    if args.write:
        for name, config in SOURCES.items():
            (ROOT / name).write_text(render(config), encoding="utf-8")
            print(f"wrote {name}")
    if args.check or not args.write:
        failures = [problem for name, config in SOURCES.items() if (problem := check(ROOT / name, config))]
        if failures:
            raise SystemExit("\n".join(failures))
        print("Font licenses match their pinned sources.")


if __name__ == "__main__":
    main()
