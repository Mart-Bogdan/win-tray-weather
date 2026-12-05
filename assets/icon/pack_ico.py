"""Pack PNG files into an .ico unchanged (PNG-compressed entries, Windows Vista+).

usage: uv run pack_ico.py out.ico a.png b.png ...
Each PNG must be square, at most 256 px, 32-bit RGBA or palette.
"""
import struct
import sys
from pathlib import Path


def png_size(data: bytes) -> tuple[int, int]:
    if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        raise SystemExit("not a PNG")
    return struct.unpack(">II", data[16:24])


def main() -> None:
    out, *srcs = sys.argv[1:]
    blobs = [Path(s).read_bytes() for s in srcs]
    header = struct.pack("<HHH", 0, 1, len(blobs))
    offset = 6 + 16 * len(blobs)
    entries = b""
    for b in blobs:
        w, h = png_size(b)
        if w != h or w > 256:
            raise SystemExit(f"bad size {w}x{h}")
        # width/height byte 0 means 256; colour count 0, planes 1, 32 bpp
        entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(b), offset)
        offset += len(b)
    Path(out).write_bytes(header + entries + b"".join(blobs))
    print(f"{out}: {offset} bytes, {len(blobs)} entries")


main()
