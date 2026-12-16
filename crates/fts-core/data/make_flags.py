#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Draw flags.png, the pictures of the flags dxcc_flags.txt gives the entities (`fts_core::flags`).

    python3 make_flags.py /usr/share/fonts/truetype/noto/NotoColorEmoji.ttf

The flags are the emoji of the Noto Color Emoji font (https://github.com/googlefonts/noto-emoji),
drawn by Pillow with its Raqm layout. flags.png was drawn from the font of the Ubuntu package
fonts-noto-color-emoji 2.051, sha256 9fd0a3d0ce84d77e3185dfbae77bd1abf3926aa49a032e354d076c4f17151f10,
by Pillow 12.1.1; the picture names the font file and the Pillow in its `Source` text.

Each flag is cut to the box the font draws all its flags in (it draws them waving, and two of them
narrower than the rest: Switzerland, Nepal), and made WIDTH by HEIGHT pixels, twice what a line shows.
The flag `ab` goes in the row of `a` and the column of `b`, counted from `a` = 0, and England, Scotland
and Wales in a 27th row, in that order: what `fts_core::flags::cell` says. For a name it has no flag
of, the font draws a white flag with a question mark, or the black flag; the script stops at one.

The picture is kept in 256 colours, which Pillow's fast octree picks, undithered: at the size a line
shows the flags they look the same as in all their colours, and the file is a fifth of the size.
Dithering, and libimagequant, which dithers whatever it is told, spread faint pixels into what is
clear around the flags.
"""
import hashlib
import os
import sys

import PIL
from PIL import Image, ImageDraw, ImageFont
from PIL.PngImagePlugin import PngInfo

WIDTH, HEIGHT = 32, 24
SUBDIVISIONS = ["gb-eng", "gb-sct", "gb-wls"]
HERE = os.path.dirname(os.path.abspath(__file__))


def names() -> list:
    """The flags of dxcc_flags.txt, each once."""
    out = []
    for line in open(os.path.join(HERE, "dxcc_flags.txt"), encoding="utf-8"):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        flag = line.split(":", 1)[1].strip()
        if flag != "-" and flag not in out:
            out.append(flag)
    return out


def emoji(name: str) -> str:
    """The emoji of a flag: two regional indicators, or for a subdivision the black flag and tags."""
    if name in SUBDIVISIONS:
        tags = "".join(chr(0xE0000 + ord(c)) for c in name.replace("-", ""))
        return "\U0001F3F4" + tags + "\U000E007F"
    return "".join(chr(0x1F1E6 + ord(c) - ord("a")) for c in name)


def cell(name: str) -> tuple:
    """Column and row of a flag in the picture."""
    if name in SUBDIVISIONS:
        return SUBDIVISIONS.index(name), 26
    return ord(name[1]) - ord("a"), ord(name[0]) - ord("a")


def draw(font, text: str):
    picture = Image.new("RGBA", (160, 160), (0, 0, 0, 0))
    ImageDraw.Draw(picture).text((0, 0), text, font=font, embedded_color=True)
    return picture


def main() -> None:
    path = sys.argv[1]
    sha256 = hashlib.sha256(open(path, "rb").read()).hexdigest()
    # The size of the font's bitmaps: drawn as they are.
    font = ImageFont.truetype(path, 109, layout_engine=ImageFont.Layout.RAQM)
    none = {draw(font, emoji("zz")).tobytes(), draw(font, "\U0001F3F4").tobytes()}

    pictures = {}
    for name in names():
        picture = draw(font, emoji(name))
        if picture.tobytes() in none:
            sys.exit(f"{name}: the font has no such flag")
        pictures[name] = picture
    boxes = [p.getbbox() for p in pictures.values()]
    box = (
        min(b[0] for b in boxes),
        min(b[1] for b in boxes),
        max(b[2] for b in boxes),
        max(b[3] for b in boxes),
    )

    sheet = Image.new("RGBA", (26 * WIDTH, 27 * HEIGHT), (0, 0, 0, 0))
    for name, picture in pictures.items():
        # Scaled with the colours premultiplied, so that no colour of a clear pixel bleeds in.
        small = picture.crop(box).convert("RGBa").resize((WIDTH, HEIGHT), Image.LANCZOS).convert("RGBA")
        x, y = cell(name)
        sheet.paste(small, (x * WIDTH, y * HEIGHT))
    sheet = sheet.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
    info = PngInfo()
    source = f"the flags of Noto Color Emoji, {os.path.basename(path)} sha256 {sha256}, drawn by Pillow {PIL.__version__}"
    info.add_text("Source", source)
    sheet.save(os.path.join(HERE, "flags.png"), optimize=True, pnginfo=info)
    print(f"{len(pictures)} flags, cut to {box}, in {sheet.size[0]} by {sheet.size[1]} pixels", file=sys.stderr)


if __name__ == "__main__":
    main()
