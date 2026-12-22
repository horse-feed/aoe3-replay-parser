"""Make the ground pictures and object kinds that the demo page's map uses.

    python tools/gen_map.py DATA_DIR "<game folder>/Game"

DATA_DIR is what extract_game_data.py wrote. Writes web/ground/*.webp (named by content) and
web/map.json: {"ground": {terrain name: image}, "water": {name: color},
"objects": {unit name: kind}, "treasures": {treasure name: what it holds}}. Needs lz4 and Pillow.
"""
import hashlib
import io
import json
import mmap
import re
import struct
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from xml.etree import ElementTree

from PIL import Image

from extract_game_data import entries, unpack, xmb_to_xml

ROOT = Path(__file__).resolve().parent.parent
SIZE = 128
KINDS = [("tree", {"Tree"}), ("mine", {"AbstractMine"}), ("fish", {"AbstractFish", "AbstractWhale"}), ("berries", {"AbstractFruit"}),
         ("hunt", {"Huntable"}), ("herd", {"Herdable"})]


def archive(path):
    with path.open("rb") as f:
        bar = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
    return bar, entries(bar)


def small_picture(ddt):
    """The SIZE x SIZE mip level of a DXT1 texture."""
    assert ddt[:4] == b"RTS3" and ddt[6] == 4, ddt[:8]
    width, height = struct.unpack_from("<II", ddt, 8)
    level = (width // SIZE).bit_length() - 1
    offset, length = struct.unpack_from("<II", ddt, 16 + 8 * level)
    return Image.frombytes("RGBA", (width >> level, height >> level), ddt[offset:offset + length], "bcn", 1).convert("RGB")


TREASURES = {  # what the technology of a treasure does, from its effects: the game's own texts are long and partly wrong
    "afTreasureTrickle": "+0.45 coin per second", "deTreasureTrickleCoin": "+0.25 coin per second",
    "afTreasureTrickleWood": "+0.375 wood per second", "afTreasureTrickleFood": "+0.63 food per second",
    "afTreasureTrickleXP": "+0.25 XP per second",
    "ypDecreaseFoodCostsNugget": "−5% food costs", "ypDecreaseCoinCostsNugget": "−5% coin costs",
    "ypDecreaseInfantryCostsNugget": "−5% infantry costs", "euTreasureTechInfCavFoodCost": "−5% infantry and cavalry food costs",
    "euTreasureTechMercCost": "−15% mercenary costs", "deWarshipCost": "−5% warship costs",
    "deChopTreasureTech": "+15% wood gathering", "euTreasureTechWoodBuff": "+10% wood gathering",
    "euTreasureTechBerryBuff": "+25% berry gathering", "euTreasureTechFarmBuff": "+5% farm and mill gathering", "ypNuggetShipGather": "+3% fishing",
    "ypBuildingSpeedNugget": "−5% building time", "afBuildingSpeedNugget": "−10% building time",
    "ypNuggetCavTrainSpeed": "−5% cavalry training time", "ypNuggetShipBuilding": "−5% warship training time",
    "ypPopulationCapBonus": "+5 maximum population", "afTreasureTCBL": "+1 Covered Wagon, +1 Town Center limit",
    "DEUnknownLouisianaNugget": "+1 Covered Wagon, +1 Town Center limit for the team", "DEUnknownTeamMiner": "+1 Miner for the team",
    "ypLandSurvey": "All mines revealed", "ypTreasureMap": "All treasures revealed", "ypNuggetShipLOS": "+4 ship line of sight",
    "ypNuggetCavHP": "+5% cavalry hitpoints", "euTreasureTechCavHP": "+10% cavalry hitpoints",
    "ypNuggetInfantryHP": "+5% infantry hitpoints", "bpTreasureTechInfHP": "+10% infantry hitpoints",
    "euTreasureTechRifleInfantryBonusHP": "+10 skirmisher hitpoints", "ypSettlerHPNugget": "+15% villager hitpoints",
    "euTreasureTechArtilleryHP": "+10% artillery hitpoints", "ypNuggetShipHP": "+5% warship hitpoints", "euTreasureTechExplorerbonusHP": "+50 explorer hitpoints",
    "ypNuggetCavSpeed": "+5% cavalry speed", "euTreasureTechCavSpeed": "+10% cavalry speed", "euTreasureTechCavSpeed2": "+5% cavalry speed",
    "euTreasureTechInfantrySpeed": "+10% infantry speed", "euTreasureTechArtilleryWagonSpeed": "+10% artillery and wagon speed",
    "euTreasureTechInfAtk": "+5% infantry attack", "euTreasureTechInfMeleeAtk": "+10% infantry melee attack", "deYoditTech": "+3 infantry siege attack",
    "ypNuggetCavSiege": "+10% cavalry siege attack", "ypNuggetCavVilBonus": "+0.25x hand cavalry damage against villagers",
    "euTreasureTechArtilleryAtk": "+10% artillery attack", "euTreasureTechArtilleryBonusDmg": "+0.25x artillery damage against buildings",
    "euTreasureTechWarshipAtk": "+15% warship attack", "deWarshipAttack": "+5% warship attack", "deWarshipROF": "+5% warship attack speed",
    "deShakaTech": "+50% explorer attack", "euTreasureTechHeroAtk": "+25% explorer attack", "bpTreasureTechHeroMelee": "+15% explorer melee attack",
    "euTreasureTechExplorerCavCounter": "+0.5x explorer damage against heavy cavalry", "euTreasureTechHealBuff": "+25% healing",
}


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    data, game = map(Path, sys.argv[1:])
    textures = {}
    for path in sorted((game / "Art").glob("ArtTerrainTextures*.bar")):
        bar, files = archive(path)
        for name, place in files.items():
            m = re.fullmatch(r"terrain/materials/(.+)_basecolor\.ddt", name)
            if m:
                textures[m[1]] = (bar, *place)

    out = ROOT / "web/ground"
    out.mkdir(exist_ok=True)

    def convert(name):
        bar, offset, length = textures[name]
        packed = io.BytesIO()
        small_picture(unpack(bar[offset:offset + length])).resize((SIZE, SIZE)).save(packed, "WEBP", quality=70)
        image = hashlib.sha256(packed.getvalue()).hexdigest()[:10]
        (out / f"{image}.webp").write_bytes(packed.getvalue())
        return image

    names = sorted(textures)
    with ThreadPoolExecutor(4) as pool:
        ground = dict(zip(names, pool.map(convert, names)))
    for old in out.glob("*.webp"):
        if old.stem not in ground.values():
            old.unlink()

    bar, files = archive(game / "Data/Data.bar")
    water = {}
    for name in ("waterbodies.xml.xmb", "waterbodies2.xml.xmb"):
        offset, length = files[name]
        for body in ElementTree.fromstring(xmb_to_xml(unpack(bar[offset:offset + length]))):
            rendering = body.find("rendering")
            if body.get("name") and rendering is not None and rendering.get("water_color"):
                water[body.get("name")] = "#" + "".join(f"{round(255 * min(1, float(v))):02x}" for v in rendering.get("water_color").split())

    objects = {}
    for unit in ElementTree.parse(data / "protoy.xml").getroot().iter("unit"):
        types = {(t.text or "").strip() for t in unit.iter("unittype")}
        kind = next((k for k, any_of in KINDS if types & any_of), None)
        if kind:
            objects[unit.get("name")] = kind
    names = {u.get("name").lower(): u.get("name") for u in ElementTree.parse(data / "protoy.xml").getroot().iter("unit")}
    treasures = {}  # what a treasure other than a resource holds: units, the effect of a technology, or a second resource
    for t in ElementTree.parse(data / "nuggets.xml").iter("nugget"):
        units = [u.text for u in t.iterfind("convertunit/unit")] or ([t.findtext("unittype")] if t.findtext("type") == "SpawnUnit" else [])
        units = [names.get(u.strip().lower(), u) for u in units if u]  # nuggets.xml writes some in another case
        if units or t.findtext("tech"):
            treasures[t.findtext("name")] = {"units": units} if units else {"text": TREASURES[t.findtext("tech")]}
        elif t.findtext("resource2"):  # the replay has only the first resource
            name = t.findtext("resource2").lower()
            treasures[t.findtext("name")] = {"also": [{"gold": "coin", "ships": "shipments"}.get(name, name), float(t.findtext("amount2"))]}
    text = json.dumps({"ground": ground, "water": water, "objects": objects, "treasures": treasures}, ensure_ascii=False, separators=(",", ":")).replace('",', '",\n')
    (ROOT / "web/map.json").write_bytes((text + "\n").encode("utf8"))
    print(len(ground), "ground types,", len(set(ground.values())), "images,", len(water), "waters,", {k: sum(v == k for v in objects.values()) for k, _ in KINDS})


if __name__ == "__main__":
    main()
