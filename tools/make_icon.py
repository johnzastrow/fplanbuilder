"""Draw the app icon and write assets/icon.png and assets/icon.ico. Standard library only.

Run from the repository root:  python tools/make_icon.py
"""
import math
import pathlib
import struct
import zlib

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
BG, WALL, WINDOW, DOOR, FLOOR = (30, 58, 95), (255, 255, 255), (96, 165, 250), (74, 222, 128), (44, 82, 130)


def colour(x, y, small):
    """Colour at a point of the 256 x 256 design, or None outside the rounded square."""
    r = 48
    cx, cy = min(max(x, r), 256 - r), min(max(y, r), 256 - r)
    if math.hypot(x - cx, y - cy) > r:
        return None
    t = 24 if small else 18  # heavier walls survive at small sizes
    left, top, right, bottom = 44, 44, 212, 212
    inside = left <= x <= right and top <= y <= bottom
    wall = inside and (x < left + t or x > right - t or y < top + t or y > bottom - t)
    if wall and y < top + t and 84 <= x <= 172:
        return WINDOW if small or abs(y - (top + t / 2)) > 3 else BG
    # Door in the bottom wall, hinged on its left, swinging into the room.
    hx, hy, width = 112, bottom - t, 76
    if wall and y > bottom - t and hx <= x <= hx + width:
        return BG
    leaf = hx <= x <= hx + (t * 0.7) and hy - width <= y <= hy
    swing = x >= hx and y <= hy and abs(math.hypot(x - hx, y - hy) - width) <= (7 if small else 4)
    if leaf or swing:
        return DOOR
    if wall:
        return WALL
    return FLOOR if inside else BG


def png(size):
    n = 4  # samples per pixel edge, for smooth edges
    rows = bytearray()
    for py in range(size):
        rows.append(0)
        for px in range(size):
            hits = []
            for sy in range(n):
                for sx in range(n):
                    c = colour((px + (sx + 0.5) / n) * 256 / size, (py + (sy + 0.5) / n) * 256 / size, size <= 32)
                    if c:
                        hits.append(c)
            rgb = [round(sum(c[i] for c in hits) / len(hits)) for i in range(3)] if hits else [0, 0, 0]
            rows += bytes(rgb + [round(255 * len(hits) / (n * n))])

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


def main():
    images = [(s, png(s)) for s in SIZES]
    out = pathlib.Path("assets")
    out.mkdir(exist_ok=True)
    (out / "icon.png").write_bytes(images[-1][1])
    offset = 6 + 16 * len(images)
    directory = struct.pack("<HHH", 0, 1, len(images))
    for size, data in images:
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    (out / "icon.ico").write_bytes(directory + b"".join(d for _, d in images))


if __name__ == "__main__":
    main()
