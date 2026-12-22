import sys
from fontTools.ttLib import TTFont
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
src, out, name, sx = sys.argv[1], sys.argv[2], sys.argv[3], float(sys.argv[4])
f = TTFont(src)
glyf, hmtx, gs = f["glyf"], f["hmtx"], f.getGlyphSet()
glyf["zero"] = glyf["O"]
hmtx["zero"] = hmtx["O"]
new = {}
for g in f.getGlyphOrder():
    rec = DecomposingRecordingPen(gs)
    gs[g].draw(rec)
    pen = TTGlyphPen(None)
    rec.replay(TransformPen(pen, (sx, 0, 0, 1, 0, 0)))
    new[g] = pen.glyph()
for g, glyph in new.items():
    glyf[g] = glyph
    w, lsb = hmtx[g]
    hmtx[g] = (round(w * sx), round(lsb * sx))
for r in f["name"].names:
    if r.nameID in (1, 4, 16, 21):
        r.string = name
    elif r.nameID == 6:
        r.string = name.replace(" ", "")
for t in ("gvar", "HVAR", "fvar", "STAT", "avar"):
    if t in f:
        del f[t]
f.save(out)
