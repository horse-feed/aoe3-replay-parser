"""Extract data files from the installed game's Data.bar as plain XML.

    python tools/extract_game_data.py "<game folder>/Game/Data/Data.bar" OUT_DIR [name ...]

Names are case-insensitive paths without .XMB, e.g. abilities/abilities.xml.
Default: the files the lookup tables are built from. Needs the lz4 package.
"""
import struct
import sys
from pathlib import Path
from xml.sax.saxutils import escape, quoteattr
import lz4.block

DEFAULT = ["abilities/abilities.xml", "abilities/powers.xml", "protoy.xml", "techtreey.xml",
           "protounitcommands.xml", "battle.xml", "traderoutes.xml", "civs.xml", "mapspecifictechs.xml", "nuggets.xml",
           "strings/english/stringtabley.xml"]


class Buf:
    def __init__(self, data, pos=0):
        self.data, self.pos = data, pos

    def take(self, n):
        self.pos += n
        return self.data[self.pos - n:self.pos]

    def u32(self):
        return struct.unpack("<I", self.take(4))[0]

    def text(self):
        return self.take(self.u32() * 2).decode("utf-16-le")


def entries(bar):
    """{lowercase path: (offset, stored size)}. The table's offset is at 0x120."""
    b = Buf(bar, struct.unpack_from("<Q", bar, 0x120)[0])
    b.text()
    found = {}
    for _ in range(b.u32()):
        offset = struct.unpack("<Q", b.take(8))[0]
        sizes = [b.u32() for _ in range(3)]
        found[b.text().replace("\\", "/").lower()] = (offset, sizes[-1])
        b.u32()
    return found


def unpack(raw):
    if raw[:4] != b"alz4":
        return raw
    size, stored = struct.unpack_from("<II", raw, 4)
    return lz4.block.decompress(raw[16:16 + stored], uncompressed_size=size)


def xmb_to_xml(data):
    b = Buf(data)
    assert b.take(2) == b"X1"
    b.u32()
    assert b.take(2) == b"XR"
    b.u32(), b.u32()
    elements = [b.text() for _ in range(b.u32())]
    attributes = [b.text() for _ in range(b.u32())]
    out = []

    def node(depth):
        assert b.take(2) == b"XN"
        b.u32()
        value, name = b.text(), elements[b.u32()]
        b.u32()  # source line
        attrs = "".join(f" {attributes[b.u32()]}={quoteattr(b.text())}" for _ in range(b.u32()))
        pad, children = "  " * depth, b.u32()
        head = f"{pad}<{name}{attrs}>{escape(value)}"
        if not children:
            out.append(f"{head}</{name}>")
            return
        out.append(head)
        for _ in range(children):
            node(depth + 1)
        out.append(f"{pad}</{name}>")

    node(0)
    return "\n".join(out) + "\n"


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    out = Path(sys.argv[2])
    bar = Path(sys.argv[1]).read_bytes()
    table = entries(bar)
    homes = [k[:-4] for k in table if k.startswith("homecity")]
    for name in sys.argv[3:] or DEFAULT + homes:
        key = name.replace("\\", "/").lower()
        packed = key + ".xmb" in table
        if not packed and key not in table:
            print("not in archive:", name)
            continue
        offset, size = table[key + ".xmb" if packed else key]
        raw = unpack(bar[offset:offset + size])
        path = out / key
        path.parent.mkdir(parents=True, exist_ok=True)
        if packed:
            path.write_text(xmb_to_xml(raw), encoding="utf8")
        else:
            path.write_bytes(raw)
        print(key, path.stat().st_size)


if __name__ == "__main__":
    main()
