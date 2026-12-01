#!/usr/bin/env python3
"""Build Bracket's favicon.

The 16-pixel frame is drawn by hand. Downsampling the mark to that size turns
the brackets into grey smudges and the question mark into a blob, because at
16 pixels a stroke is one or two pixels and an anti-aliased one is neither.
The larger frames come from the SVG, where there is room for the real shape.

Each frame is stored as PNG inside the ICO and the file is assembled directly,
because Pillow's ICO writer derives every size from one image and cannot take
a different drawing per size.

    python3 scripts/make-icon.py        write web/favicon.ico
    python3 scripts/make-icon.py --show print the hand-drawn frame as text
"""

from __future__ import annotations

import io
import pathlib
import struct
import subprocess
import sys
import tempfile

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
SVG = ROOT / "web" / "icon.svg"
ICO = ROOT / "web" / "favicon.ico"

GROUND = (21, 26, 32, 255)    # --ink
JAW = (154, 167, 180, 255)    # --rule-firm
MARK = (79, 209, 197, 255)    # --over

# A pair of brackets with a question mark between them, at the only size where
# every pixel is a decision. `.` is the dark ground, `B` a bracket, `Q` the
# mark. The brackets are kept to one-pixel stems so the gap between them stays
# wide enough for the hook to read.
FRAME_16 = [
    "................",
    ".BBB........BBB.",
    ".B............B.",
    ".B............B.",
    ".B....QQQ.....B.",
    ".B...Q...Q....B.",
    ".B.......Q....B.",
    ".B......Q.....B.",
    ".B.....Q......B.",
    ".B.....Q......B.",
    ".B............B.",
    ".B.....Q......B.",
    ".B............B.",
    ".B............B.",
    ".BBB........BBB.",
    "................",
]

PALETTE = {".": GROUND, "B": JAW, "Q": MARK}


def hand_drawn() -> Image.Image:
    size = len(FRAME_16)
    image = Image.new("RGBA", (size, size))
    pixels = image.load()
    for y, row in enumerate(FRAME_16):
        if len(row) != size:
            raise SystemExit(f"row {y} is {len(row)} wide, expected {size}")
        for x, cell in enumerate(row):
            pixels[x, y] = PALETTE[cell]
    return image


def rendered(size: int, into: pathlib.Path) -> Image.Image:
    png = into / f"icon-{size}.png"
    result = subprocess.run(
        [
            "inkscape",
            str(SVG),
            "--export-type=png",
            f"--export-filename={png}",
            f"--export-width={size}",
            f"--export-height={size}",
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0 or not png.exists():
        raise SystemExit(f"inkscape failed at {size}px:\n{result.stderr[:400]}")
    return Image.open(png).convert("RGBA")


def write_ico(frames: list[Image.Image], path: pathlib.Path) -> None:
    """Assemble an ICO with one PNG payload per frame."""
    blobs = []
    for frame in frames:
        buffer = io.BytesIO()
        frame.save(buffer, format="PNG")
        blobs.append(buffer.getvalue())

    header = struct.pack("<HHH", 0, 1, len(frames))
    offset = len(header) + 16 * len(frames)
    directory = b""
    for frame, blob in zip(frames, blobs):
        width, height = frame.size
        directory += struct.pack(
            "<BBBBHHII",
            width if width < 256 else 0,
            height if height < 256 else 0,
            0,      # palette size: 0 for truecolour
            0,      # reserved
            1,      # colour planes
            32,     # bits per pixel
            len(blob),
            offset,
        )
        offset += len(blob)

    path.write_bytes(header + directory + b"".join(blobs))


def main() -> int:
    if "--show" in sys.argv:
        shade = {".": "  ", "B": "██", "Q": "▓▓"}
        print("\nthe hand-drawn 16-pixel frame\n")
        for row in FRAME_16:
            print("  " + "".join(shade[cell] for cell in row))
        print()
        return 0

    with tempfile.TemporaryDirectory(prefix="bracket-icon-") as workspace:
        into = pathlib.Path(workspace)
        frames = [hand_drawn()] + [rendered(size, into) for size in (32, 48, 64)]

    write_ico(frames, ICO)
    print(f"wrote {ICO.relative_to(ROOT)}  {ICO.stat().st_size} bytes")

    # Read it back rather than trusting the write.
    check = Image.open(ICO)
    sizes = sorted(check.ico.sizes())
    print(f"reads back as {check.format}, sizes {sizes}")
    if sizes != [(16, 16), (32, 32), (48, 48), (64, 64)]:
        raise SystemExit("the icon does not carry the sizes it should")

    # The 16 frame must be the drawing, not a resample of the SVG.
    smallest = check
    smallest.size = (16, 16)
    smallest.load()
    if smallest.convert("RGBA").tobytes() != hand_drawn().tobytes():
        raise SystemExit("the 16-pixel frame is not the hand-drawn one")
    print("the 16-pixel frame is the hand-drawn one")
    return 0


if __name__ == "__main__":
    sys.exit(main())
