"""Makes the fonts in inter/ write digits of one width, so that a number keeps its room while it changes,
and every character as it is, because Inter would show the file name a->b with an arrow.

Takes extras/ttf of Inter-4.1.zip from github.com/rsms/inter/releases/tag/v4.1:
uv run --with fonttools==4.60.1 inter.py extras/ttf inter
"""
from pathlib import Path
import sys
from fontTools.ttLib import TTFont

source, target = map(Path, sys.argv[1:])
for weight in ("Regular", "SemiBold"):
    font = TTFont(source / f"Inter-{weight}.ttf", recalcTimestamp=False)
    table = font["GSUB"].table
    lookups = {i for f in table.FeatureList.FeatureRecord if f.FeatureTag == "tnum" for i in f.Feature.LookupListIndex}
    even = {}
    for number in sorted(lookups):
        for part in table.LookupList.Lookup[number].SubTable:
            even.update(getattr(part, "ExtSubTable", part).mapping)
    glyphs = font.getBestCmap()
    digits = {ord(digit): even[glyphs[ord(digit)]] for digit in "0123456789"}
    for cmap in font["cmap"].tables:
        cmap.cmap.update({digit: glyph for digit, glyph in digits.items() if digit in cmap.cmap})
    assert len({font["hmtx"][digits[ord(digit)]][0] for digit in "0123456789"}) == 1
    for feature in table.FeatureList.FeatureRecord:
        if feature.FeatureTag == "calt":
            feature.Feature.LookupListIndex = []
            feature.Feature.LookupCount = 0
    font.save(target / f"Inter-{weight}.ttf")
