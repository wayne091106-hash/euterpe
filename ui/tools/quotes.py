"""Cuts the curly quotes out of the Noto TC fonts and gives them the width they need in Latin text.

The Chinese fonts draw them a full square wide. Run from ui/: python tools/quotes.py
"""
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.pens.boundsPen import BoundsPen

QUOTES, SIDE = (0x2018, 0x2019, 0x201C, 0x201D), 55
for kind in ("sans", "serif"):
    fam = f"noto-{kind}-tc"
    font = TTFont(f"node_modules/@fontsource-variable/{fam}/files/{fam}-latin-wght-normal.woff2")
    opt = subset.Options(layout_features=[], name_IDs=[0, 13, 14], notdef_outline=True)
    cut = subset.Subsetter(opt)
    cut.populate(unicodes=QUOTES)
    cut.subset(font)
    for tag in ("HVAR", "VVAR", "GPOS", "GSUB", "GDEF", "vmtx", "vhea", "BASE"):
        if tag in font:
            del font[tag]
    glyphs, shapes, cmap = font.getGlyphSet(), font["glyf"], font.getBestCmap()
    for code in QUOTES:
        name = cmap[code]
        pen = BoundsPen(glyphs)
        glyphs[name].draw(pen)
        left, _, right, _ = pen.bounds
        shapes[name].coordinates.translate((SIDE - left, 0))
        shapes[name].recalcBounds(shapes)
        font["hmtx"][name] = (int(right - left + SIDE * 2), SIDE)
    font.flavor = "woff2"
    font.save(f"src/fonts/quotes-{kind}.woff2")
