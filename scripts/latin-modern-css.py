#!/usr/bin/env python3
"""Write the stylesheet of the Latin Modern fonts that the compose template `article` of the
HTML output embeds in its page:

    flm-host/src/stdpkg/compose_standard/templates/html/article/latin-modern/latin-modern.css

The fonts are the OpenType files of the package `lm` of CTAN, downloaded from CTAN at each
run. Each one is changed in two ways: its no-break space is given the glyph of its space,
because the fonts' own no-break space is half as wide again, which shows in every ‘Fig. 1’;
and it is renamed, as the fonts' license asks of a changed font. It is then compressed to
the format WOFF2 and written into the stylesheet as a `data:` address.

Run it from the top folder of the repository, with the packages fonttools and brotli:

    uv run --with fonttools --with brotli scripts/latin-modern-css.py
"""

import base64
import io
import pathlib
import urllib.request

from fontTools.ttLib import TTFont

SOURCE = "https://mirrors.ctan.org/fonts/lm/fonts/opentype/public/lm/"
TARGET = "flm-host/src/stdpkg/compose_standard/templates/html/article/latin-modern/latin-modern.css"

# The family in the stylesheet, the weight, the style, and the file of CTAN.
FACES = [
    ("FLM Latin Modern Roman", 400, "normal", "lmroman10-regular.otf"),
    ("FLM Latin Modern Roman", 400, "italic", "lmroman10-italic.otf"),
    ("FLM Latin Modern Roman", 700, "normal", "lmroman10-bold.otf"),
    ("FLM Latin Modern Roman", 700, "italic", "lmroman10-bolditalic.otf"),
    ("FLM Latin Modern Mono", 400, "normal", "lmmono10-regular.otf"),
]

# The notice is part of the page, so that a page carries the notice of the fonts it holds.
NOTICE = """\
/* Fonts derived from Latin Modern: Latin Modern Roman 10 (regular, italic, bold,
   bold italic) and Latin Modern Mono 10, version 2.004.
   Copyright 2003, 2009 B. Jackowski and J. M. Nowacki (on behalf of TeX users
   groups).  Released under the GUST Font License,
   https://tug.org/fonts/licenses/GUST-FONT-LICENSE.txt.
   Changes: the no-break space has the glyph of the space, the fonts are
   renamed, and the files are compressed to the format WOFF2.  The original
   fonts are the package lm of CTAN, https://ctan.org/pkg/lm; their authors do
   not maintain these changed fonts. */
"""


def changed(font):
    """Give the no-break space of `font` the glyph of the space, and rename the font."""
    for table in font["cmap"].tables:
        if table.isUnicode() and 0xA0 in table.cmap:
            table.cmap[0xA0] = table.cmap[0x20]
    # The names: family (1), identifier (3), full name (4), PostScript name (6),
    # typographic family (16), and the names of the CFF table.
    for record in font["name"].names:
        if record.nameID in (1, 3, 4, 6, 16):
            record.string = renamed(record.toUnicode())
    cff = font["CFF "].cff
    cff.fontNames = [renamed(name) for name in cff.fontNames]
    for top in cff.topDictIndex:
        top.FamilyName = renamed(top.FamilyName)
        top.FullName = renamed(top.FullName)


def renamed(name):
    """The name `name` of a font, changed."""
    return "FLM-" + name


def main():
    parts = [NOTICE]
    for family, weight, style, file in FACES:
        with urllib.request.urlopen(SOURCE + file) as response:
            font = TTFont(io.BytesIO(response.read()), recalcTimestamp=False)
        changed(font)
        font.flavor = "woff2"
        written = io.BytesIO()
        font.save(written)
        data = base64.b64encode(written.getvalue()).decode("ascii")
        parts.append(
            "@font-face {\n"
            f'  font-family: "{family}";\n'
            f"  font-weight: {weight};\n"
            f"  font-style: {style};\n"
            f'  src: url("data:font/woff2;base64,{data}") format("woff2");\n'
            "}\n"
        )
        print(f"{file}: {len(written.getvalue())} bytes in WOFF2")
    pathlib.Path(TARGET).write_text("".join(parts), encoding="utf-8")


if __name__ == "__main__":
    main()
