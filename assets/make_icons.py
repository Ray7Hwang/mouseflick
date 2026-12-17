"""Draw MouseFlick's icons: the SVGs the settings window and README show, and
the two .ico files built into the program (running and paused).

    python assets/make_icons.py

Needs rsvg-convert (librsvg) on the PATH and Pillow. Every size of the .ico
is drawn on its own: from 32 pixels up the trail glows, below that it is a
plain, heavier line, so that the tray icon stays sharp.
"""

import io
import shutil
import struct
import subprocess
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
SIZES = [16, 20, 24, 28, 32, 36, 40, 48, 64, 256]

TRAIL = "M6 25.5 C7 18.75 9.5 13.5 14.75 9.75"
NEON = "#4c97ff"
CORE = "#cfe2ff"


def pointer(x: float, y: float, s: float) -> str:
    """The arrow of a pointer, its tip at (x, y), s times its size on the grid."""
    points = [(0, 0), (0, 19.55), (4.68, 14.88), (7.4, 20.32), (10.29, 18.87), (8.5, 15.3), (15.3, 15.3)]
    return "M" + " L".join(f"{x + a * s:.2f} {y + b * s:.2f}" for a, b in points) + " Z"


def svg(paused: bool, small: bool) -> str:
    """The icon on a grid of 32 × 32: a graphite tile, a neon gesture trail
    and the pointer at its end. Paused, the trail goes and the pointer greys."""
    inset, side, round_ = (0.5, 31, 6) if small else (1.25, 29.5, 7)
    tip = pointer(14.75, 6.5, 0.95) if small else pointer(16, 8.5, 0.8)
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none">',
        "  <defs>",
        '    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">',
        '      <stop offset="0" stop-color="#2b3038"/>',
        '      <stop offset="1" stop-color="#0f1216"/>',
        "    </linearGradient>",
        '    <filter id="glow" x="-50%" y="-50%" width="200%" height="200%">',
        '      <feGaussianBlur stdDeviation="1.125"/>',
        "    </filter>",
        "  </defs>",
        f'  <rect x="{inset}" y="{inset}" width="{side}" height="{side}" rx="{round_}" fill="url(#tile)"/>',
        # A faint light edge, so that the tile shows on a dark taskbar too.
        f'  <rect x="{inset + 0.25}" y="{inset + 0.25}" width="{side - 0.5}" height="{side - 0.5}"'
        f' rx="{round_ - 0.25}" stroke="#fff" stroke-opacity="{0.22 if small else 0.12}" stroke-width="0.5"/>',
    ]
    if not paused:
        if small:
            parts.append(f'  <path d="{TRAIL}" stroke="{NEON}" stroke-width="3.75" stroke-linecap="round"/>')
        else:
            parts += [
                f'  <path d="{TRAIL}" stroke="{NEON}" stroke-width="3.75" stroke-linecap="round" filter="url(#glow)"/>',
                f'  <path d="{TRAIL}" stroke="{NEON}" stroke-width="2" stroke-linecap="round"/>',
                f'  <path d="{TRAIL}" stroke="{CORE}" stroke-opacity="0.8" stroke-width="0.625" stroke-linecap="round"/>',
            ]
    fill = "#c9cdd3" if paused else "#fff"
    parts.append(
        f'  <path d="{tip}" fill="{fill}" stroke="#000" stroke-width="{1.75 if small else 1.125}"'
        ' stroke-linejoin="round"/>'
    )
    parts.append("</svg>")
    return "\n".join(parts) + "\n"


def render(source: str, px: int) -> Image.Image:
    png = subprocess.run(
        [shutil.which("rsvg-convert") or "rsvg-convert", "-w", str(px), "-h", str(px)],
        input=source.encode(),
        capture_output=True,
        check=True,
    ).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def dib(image: Image.Image) -> bytes:
    """A 32-bit bitmap as an .ico holds it: bottom-up, with an AND mask."""
    w, h = image.size
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = [image.crop((0, y, w, y + 1)).tobytes("raw", "BGRA") for y in range(h - 1, -1, -1)]
    mask_row = ((w + 31) // 32) * 4
    return header + b"".join(rows) + b"\0" * (mask_row * h)


def ico(paused: bool, path: Path) -> None:
    frames = []
    for px in SIZES:
        image = render(svg(paused, small=px < 32), px)
        if px == 256:
            out = io.BytesIO()
            image.save(out, "PNG", optimize=True)
            frames.append((px, out.getvalue()))
        else:
            frames.append((px, dib(image)))
    head = struct.pack("<HHH", 0, 1, len(frames))
    offset = 6 + 16 * len(frames)
    entries, data = b"", b""
    for px, blob in frames:
        side = 0 if px == 256 else px
        entries += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    path.write_bytes(head + entries + data)


def main() -> None:
    notes = {
        False: "MouseFlick program and tray icon: on a graphite tile, a pointer at the\n"
        "     end of a neon gesture trail. Drawn by make_icons.py, which also builds\n"
        "     mouseflick.ico.",
        True: "Tray icon while gestures are paused: the tile and pointer of icon.svg,\n"
        "     greyed, without the trail. Drawn by make_icons.py.",
    }
    for paused, name in [(False, "icon"), (True, "icon-paused")]:
        text = svg(paused, small=False)
        (HERE / f"{name}.svg").write_text(f"<!-- {notes[paused]} -->\n{text}", encoding="utf-8", newline="\n")
    ico(False, HERE / "mouseflick.ico")
    ico(True, HERE / "mouseflick-paused.ico")


if __name__ == "__main__":
    main()
