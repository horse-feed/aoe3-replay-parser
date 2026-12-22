"""Make the card art, card facts and small icons of the demo page from the installed game.

    python tools/gen_cards.py DATA_DIR "<game folder>/Game"

DATA_DIR is what extract_game_data.py wrote. Writes web/cards/*.webp (named by content)
and web/cards.json: {"cards": {name: [image, age 0-4, amount, limit]},
"civs": {civ: the cards that differ for it}}. The limit is how often a card can be sent, -1
without limit. Those have a purple frame in the game (664 of 668), cards that can be sent
twice a red one. Card names are lowercase.

Also writes web/icons/*.webp and web/icons.json, {"units": {name: image}, "techs": {name: image}},
for units, buildings and technologies with a display name, and web/gui/*.webp, the pictures
of the resources and of a treasure.
Needs lz4 and Pillow.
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
ICON_SIZE = 44
HUD = "resources/images/hud/resource_{}.png"
GUI = {"xp": HUD.format("xp"), "food": HUD.format("food"), "wood": HUD.format("wood"), "coin": HUD.format("gold"),
       "influence": HUD.format("influence"), "treasure": "resources/images/icons/post_game/awards_most_treasures.png"}


def path_of(element):
    return (element.findtext("icon") or element.findtext("portraiticon") or "").strip().replace("\\", "/").lower()


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    data, game = map(Path, sys.argv[1:])
    icons = {}
    techs = [t for t in ElementTree.parse(data / "techtreey.xml").iter("tech") if t.get("name")]
    for tech in techs:
        icons[tech.get("name").lower()] = path_of(tech)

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

    def export(used, folder, size):
        """Writes the images and returns the new name of each. Files no longer used are deleted."""
        out = ROOT / "web" / folder
        out.mkdir(exist_ok=True)

        def convert(icon):
            bar, offset, length = files[icon]
            image, packed = Image.open(io.BytesIO(unpack(bar[offset:offset + length]))).convert("RGBA"), io.BytesIO()
            image.resize((size, size), Image.LANCZOS).save(packed, "WEBP", quality=80)
            name = hashlib.sha256(packed.getvalue()).hexdigest()[:10]
            (out / f"{name}.webp").write_bytes(packed.getvalue())
            return name

        used = sorted(used)
        with ThreadPoolExecutor(6) as pool:
            image = dict(zip(used, pool.map(convert, used)))
        for old in out.glob("*.webp"):
            if old.stem not in image.values():
                old.unlink()
        return image

    image = export({c[0] for cards in decks.values() for c in cards.values() if c[0]}, "cards", SIZE)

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

    def small_icons(elements):
        return {e.get("name"): path_of(e) for e in elements if e.findtext("displaynameid") and path_of(e) in files}

    small = {"units": small_icons(ElementTree.parse(data / "protoy.xml").getroot().iter("unit")),
             "techs": small_icons(t for t in techs if t.get("name").lower() not in common)}
    image = export({i for group in small.values() for i in group.values()}, "icons", ICON_SIZE)
    small = {kind: {n: image[i] for n, i in sorted(group.items())} for kind, group in small.items()}
    (ROOT / "web/icons.json").write_bytes((json.dumps(small, separators=(",", ":")).replace('",', '",\n') + "\n").encode("utf8"))
    (ROOT / "web/gui").mkdir(exist_ok=True)
    solid = lambda p: p.getchannel("A").point(lambda a: 255 * (a > 40))
    area = 0
    for name, path in GUI.items():
        bar, offset, length = files[path]
        picture = Image.open(io.BytesIO(unpack(bar[offset:offset + length]))).convert("RGBA")
        picture = picture.crop(solid(picture).getbbox())
        covered = solid(picture).histogram()[255]
        if name == "treasure":
            picture.thumbnail((ICON_SIZE, ICON_SIZE), Image.LANCZOS)
        else:  # all cover as much as the crown of the XP does at full height, in pictures of one height
            area = area or covered * (ICON_SIZE / picture.height) ** 2
            scale = (area / covered) ** 0.5
            picture = picture.resize((round(picture.width * scale), round(picture.height * scale)), Image.LANCZOS)
            sheet = Image.new("RGBA", (picture.width, ICON_SIZE))
            sheet.paste(picture, (0, (ICON_SIZE - picture.height) // 2))
            picture = sheet
        picture.save(ROOT / f"web/gui/{name}.webp", "WEBP", quality=85)
    print({kind: len(group) for kind, group in small.items()}, "small icons,", len(set(image.values())), "images")


if __name__ == "__main__":
    main()
