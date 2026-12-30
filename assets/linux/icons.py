"""Makes glint-icons.ttf. Windows has the icons in its own font, which Linux may not use.

Takes fonts/FluentSystemIcons-Regular.ttf and .json of github.com/microsoft/fluentui-system-icons:
uv run --with fonttools icons.py FluentSystemIcons-Regular.ttf FluentSystemIcons-Regular.json glint-icons.ttf
"""
import json, sys
from fontTools import subset
from fontTools.ttLib import TTFont

# What ui/ asks of Segoe MDL2 Assets, and the icon of Fluent UI System Icons for it.
ICONS = {
    0xE70F: "edit", 0xE710: "add", 0xE711: "dismiss", 0xE712: "more_horizontal", 0xE713: "settings",
    0xE72B: "arrow_left", 0xE73E: "checkmark", 0xE740: "full_screen_maximize", 0xE749: "print",
    0xE74A: "arrow_up", 0xE74B: "arrow_down", 0xE74D: "delete", 0xE74E: "save",
    0xE76B: "chevron_left", 0xE76C: "chevron_right", 0xE771: "desktop", 0xE777: "arrow_reset",
    0xE786: "slide_play", 0xE7A6: "arrow_redo", 0xE7A7: "arrow_undo", 0xE7AC: "open",
    0xE7AD: "arrow_clockwise", 0xE89A: "layout_column_two", 0xE8AC: "rename", 0xE8B7: "folder",
    0xE8BB: "dismiss", 0xE8C8: "copy", 0xE8DE: "folder_arrow_right", 0xE946: "info",
    0xEB9F: "image", 0xEF3C: "eyedropper",
}
source, names, target = sys.argv[1:]
codes = json.load(open(names))
font = TTFont(source)
glyphs = font.getBestCmap()
cmap = {code: glyphs[codes[f"ic_fluent_{name}_20_regular"]] for code, name in ICONS.items()}
options = subset.Options(layout_features=[], name_IDs=[0, 13, 14], notdef_outline=False, hinting=False)
cut = subset.Subsetter(options)
cut.populate(glyphs=set(cmap.values()))
cut.subset(font)
for table in font["cmap"].tables:
    table.cmap = dict(cmap) if table.isUnicode() else {}
# The source says that every icon starts at 0, which would move it to the left end of its square.
for glyph, (advance, _) in font["hmtx"].metrics.items():
    outline = font["glyf"][glyph]
    outline.expand(font["glyf"])
    outline.recalcBounds(font["glyf"])
    font["hmtx"][glyph] = (advance, outline.xMin)
name = font["name"]
for number, text in ((1, "Glint Icons"), (2, "Regular"), (4, "Glint Icons"), (6, "GlintIcons")):
    name.setName(text, number, 3, 1, 0x409)
font.save(target)
