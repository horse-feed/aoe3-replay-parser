"""Make the tables that let the demo page read the game's messages in every language.

    python tools/gen_messages.py DATA_DIR [OLDER_DATA_DIR ...]

Each folder is what extract_game_data.py wrote; the newest comes first, older ones add names
that changed since. Writes web/messages/<language>.json: "done" and "shipped" are the texts of
"X improvement complete." and "X Shipment has arrived." around the name, "research" and
"shipments" go from a name to its technologies, and "cards" from a card's own message to it.
"rescues" goes from the message for a rescued unit, with %s for the player, to the treasures with it.
Also writes web/messages.json: the "done" and "shipped" texts of all languages.
"""
import json
import re
import sys
from collections import defaultdict
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parent.parent
DONE, SHIPPED = "19142", "110130"
PLACE = re.compile(r"%\d?(?:\.\d)?(?:ls|[sd])|%\d")


def clean(text):
    return re.sub(r"\s+", " ", re.sub(r"<[^<>]*>", "", text or "")).strip()


def strings(data, language):
    path = data / "strings" / language / "stringtabley.xml"
    return {e.get("_locid"): clean("".join(e.itertext())) for e in ElementTree.parse(path).iter("string")}


def technologies(data):
    """(name, display name id, own-message ids, frame ids) of every technology."""
    found = []
    for tech in ElementTree.parse(data / "techtreey.xml").getroot().iter("tech"):
        effects = [(e.get("type"), (e.text or "").strip()) for e in tech.iter("effect")]
        found.append((tech.get("name"), tech.findtext("displaynameid"), [t for k, t in effects if k == "TextOutput"],
                      [t for k, t in effects if k == "TextOutputTechName"], any(f.text == "HomeCity" for f in tech.iter("flag"))))
    return found


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    folders = [Path(a) for a in sys.argv[1:]]
    trees = [technologies(f) for f in folders]
    out = ROOT / "web/messages"
    out.mkdir(exist_ok=True)
    frames = {}
    for path in sorted((folders[0] / "strings").iterdir()):
        table = {"research": defaultdict(list), "shipments": defaultdict(list), "cards": defaultdict(list), "rescues": defaultdict(list)}

        def add(kind, text, tech):
            if text and tech not in table[kind][text]:
                table[kind][text].append(tech)

        for folder, tree in zip(folders, trees):
            text = strings(folder, path.name)
            if folder is folders[0]:
                frames[path.name] = {k: PLACE.split(text[i], 1) for k, i in (("done", DONE), ("shipped", SHIPPED))}
            for treasure in ElementTree.parse(folder / "nuggets.xml").iter("nugget"):
                message = text.get(treasure.findtext("applystringid"), "")
                if treasure.findtext("type") == "ConvertUnit" and PLACE.search(message):
                    add("rescues", PLACE.sub("%s", message, 1), treasure.findtext("name"))
            for tech, name, own, framed, card in tree:
                name = text.get(name)
                if name and not card:
                    add("research", name, tech)
                for i in own:
                    add("cards", text.get(i), tech)
                for i in framed:
                    if i == SHIPPED:
                        add("shipments", name, tech)
                    elif name and i in text:
                        add("cards", clean(PLACE.sub(lambda _: name, text[i])), tech)
        write(out / f"{path.name}.json", {**frames[path.name], **table})
    write(ROOT / "web/messages.json", frames)


def write(path, table):
    text = json.dumps(table, ensure_ascii=False, separators=(",", ":"), sort_keys=True).replace('],"', '],\n"')
    path.write_bytes((text + "\n").encode("utf8"))
    print(path.relative_to(ROOT), len(text.encode("utf8")) // 1000, "KB")


if __name__ == "__main__":
    main()
