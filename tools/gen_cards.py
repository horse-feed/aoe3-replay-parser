"""Make the card art and card facts of the demo page from the installed game.

    python tools/gen_cards.py DATA_DIR "<game folder>/Game"

DATA_DIR is what extract_game_data.py wrote. Writes web/cards/*.webp (named by content)
and web/cards.json: {"cards": {name: [image, age 0-4, amount, limit]},
"civs": {civ: the cards that differ for it}}. The limit is how often a card can be sent, -1
without limit. Those have a purple frame in the game (664 of 668), cards that can be sent twice a red one. Card names are lowercase. Needs lz4 and Pillow.
"""
import collections
import hashlib
import io
import json
import mmap
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from xml.etree import ElementTree

from PIL import Image

from extract_game_data import entries, unpack

ROOT = Path(__file__).resolve().parent.parent
SIZE = 96


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    data, game = map(Path, sys.argv[1:])
    icons = {}
    for tech in ElementTree.parse(data / "techtreey.xml").iter("tech"):
        if tech.get("name"):
            icons[tech.get("name").lower()] = (tech.findtext("icon") or "").strip().replace("\\", "/").lower()

    files = {}
    for path in sorted((game / "UI").glob("UI*.bar")):
        with path.open("rb") as f:
            bar = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        files.update({k: (bar, *place) for k, place in entries(bar).items()})

    # The parser's names of the civilizations, by their place in civs.xml.
    names = dict(re.findall(r'(\d+)u32 => "([^"]+)"', (ROOT / "src/lookup/small_maps.rs").read_text("utf8").split("};")[0]))
    decks = {}
    for i, civ in enumerate(ElementTree.parse(data / "civs.xml").getroot().iter("civ"), 1):
        home = data / (civ.findtext("homecityfilename") or "-").strip().lower()
        if str(i) not in names or not home.is_file():
            continue
        cards = decks[names[str(i)]] = {}
        for card in ElementTree.parse(home).iter("card"):
            name = (card.findtext("name") or "").strip().lower()
            if name in icons and name not in cards:
                icon = icons.get((card.findtext("overrideicontech") or "").strip().lower()) or icons[name]
                cards[name] = [icon if icon in files else "", int(card.findtext("age")), int(card.findtext("displayunitcount") or 0), int(card.findtext("maxcount"))]

    out = ROOT / "web/cards"
    out.mkdir(exist_ok=True)

    def convert(icon):
        bar, offset, size = files[icon]
        image, packed = Image.open(io.BytesIO(unpack(bar[offset:offset + size]))).convert("RGBA"), io.BytesIO()
        image.resize((SIZE, SIZE), Image.LANCZOS).save(packed, "WEBP", quality=80)
        name = hashlib.sha256(packed.getvalue()).hexdigest()[:10]
        (out / f"{name}.webp").write_bytes(packed.getvalue())
        return name

    used = sorted({c[0] for cards in decks.values() for c in cards.values() if c[0]})
    with ThreadPoolExecutor(6) as pool:
        image = dict(zip(used, pool.map(convert, used)))
    for old in out.glob("*.webp"):
        if old.stem not in image.values():
            old.unlink()

    votes = collections.defaultdict(collections.Counter)
    for cards in decks.values():
        for name, card in cards.items():
            card[0] = image.get(card[0], "")
            votes[name][tuple(card)] += 1
    common = {name: list(v.most_common(1)[0][0]) for name, v in sorted(votes.items())}
    civs = {civ: {n: c for n, c in cards.items() if c != common[n]} for civ, cards in decks.items()}
    text = json.dumps({"cards": common, "civs": {c: d for c, d in civs.items() if d}}, ensure_ascii=False, separators=(",", ":")).replace("],", "],\n")
    (ROOT / "web/cards.json").write_bytes((text + "\n").encode("utf8"))
    print(len(decks), "civilizations,", len(common), "cards,", len(set(image.values())), "images, without image:", [n for n, c in common.items() if not c[0]])


if __name__ == "__main__":
    main()
