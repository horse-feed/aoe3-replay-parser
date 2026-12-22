"""Make the English names and the age messages (of all extracted languages) of the demo page.

    python tools/gen_names.py DATA_DIR

DATA_DIR is what extract_game_data.py wrote. Writes web/names.json.
"""
import json
import re
import sys
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parent.parent

# Seen in old replays, no longer in the game.
OLD_TECHS = {"DENatVasaKoncerz": "Koncerz"}


def web_names(data):
    strings = {s.get("_locid"): s.text or "" for s in ElementTree.parse(data / "strings/english/stringtabley.xml").iter("string")}

    def names(file, tag):
        found = {}
        for e in ElementTree.parse(data / file).iter(tag):
            text = re.sub(r"<[^>]*>", "", strings.get(e.findtext("displaynameid"), "")).strip()
            if e.get("name") and text and text != e.get("name") and len(text) < 70 and "%" not in text:
                found[e.get("name")] = text
        return found

    # "%s has reached the ... AGE!" in every language that was extracted, for Ages II to V.
    ages = [set(), set(), set(), set()]
    for path in sorted(data.glob("strings/*/stringtabley.xml")):
        for s in ElementTree.parse(path).iter("string"):
            symbol = re.fullmatch(r"cStringPlayersColonyReachedAge([2-5])", s.get("symbol") or "")
            if symbol:
                ages[int(symbol[1]) - 2].add(s.text.replace("\u00a0", " ").strip())
    both = {"ages": [sorted(a) for a in ages], "units": names("protoy.xml", "unit"), "techs": {**OLD_TECHS, **names("techtreey.xml", "tech")}}
    return json.dumps(both, ensure_ascii=False, separators=(",", ":"), sort_keys=True).replace('","', '",\n"') + "\n"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    (ROOT / "web/names.json").write_bytes(web_names(Path(sys.argv[1])).encode("utf8"))


if __name__ == "__main__":
    main()
