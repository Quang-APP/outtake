"""Makes the font files in assets/fonts from Google Fonts' repository.  python3 tools/fonts.py <google/fonts checkout>
Each is cut down to Latin with Vietnamese and the signs that titles need, and carries one plain family name."""
import sys, os, glob
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset
gf = sys.argv[1]
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "fonts")
os.makedirs(out, exist_ok=True)
LATIN = list(range(0x20, 0x7f)) + list(range(0xa0, 0x250)) + list(range(0x300, 0x330)) + list(range(0x1ea0, 0x1efa)) + [0x2013, 0x2014, 0x2018, 0x2019, 0x201c, 0x201d, 0x2026, 0x20ab, 0x20ac, 0x2022, 0x2122, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212, 0x2318, 0x21e7]
def make(folder, pattern, name, file, axes=None, digits=False):
    src = sorted(glob.glob(f"{gf}/ofl/{folder}/{pattern}"))[0]
    f = TTFont(src)
    if 'fvar' in f:
        have = {a.axisTag for a in f['fvar'].axes}
        f = instancer.instantiateVariableFont(f, {k: v for k, v in {**{a.axisTag: a.defaultValue for a in f['fvar'].axes}, **(axes or {})}.items() if k in have})
    if digits:
        # Numbers of equal width everywhere: times and values must not dance while they change.
        g = f['GSUB'].table
        for r in g.FeatureList.FeatureRecord:
            if r.FeatureTag == 'tnum':
                for li in r.Feature.LookupListIndex:
                    for st in g.LookupList.Lookup[li].SubTable:
                        st = getattr(st, 'ExtSubTable', st)
                        for a, b in getattr(st, 'mapping', {}).items():
                            for t in f['cmap'].tables:
                                for c, n in list(t.cmap.items()):
                                    if n == a: t.cmap[c] = b
    for n in f['name'].names:
        if n.nameID in (1, 16): n.string = name
        if n.nameID in (2, 17): n.string = "Regular"
        if n.nameID == 4: n.string = name
        if n.nameID == 6: n.string = name.replace(' ', '')
    f['OS/2'].usWeightClass = 400
    f['OS/2'].fsSelection = 0x40
    f['head'].macStyle = 0
    t = f"/tmp/{file}"; f.save(t)
    o = subset.Options(); o.layout_features = ["kern", "liga", "calt", "ccmp", "mark", "mkmk", "locl"]; o.hinting = False; o.name_IDs = [0, 1, 2, 4, 6, 13, 14]; o.name_languages = [0x409]; o.notdef_outline = True
    s = subset.Subsetter(o); f = subset.load_font(t, o); s.populate(unicodes=LATIN); s.subset(f); f.save(f"{out}/{file}")
    cm = TTFont(f"{out}/{file}").getBestCmap()
    miss = [chr(c) for c in list(range(0x1ea0, 0x1efa)) + [0x1a1, 0x1b0, 0x111, 0x103] if c not in cm]
    lic = glob.glob(f"{gf}/ofl/{folder}/OFL.txt")[0]
    open(f"{out}/OFL-{folder}.txt", "w").write(open(lic).read())
    print(f"{name:20} {os.path.getsize(f'{out}/{file}')//1024:4} KB", "missing " + "".join(miss) if miss else "")
W = "*.ttf"
make("monasans", "MonaSans[[]*", "Outtake", "ui-400.ttf", dict(wght=420, wdth=100), True)
make("monasans", "MonaSans[[]*", "Outtake Bold", "ui-600.ttf", dict(wght=640, wdth=100), True)
make("monasans", "MonaSans[[]*", "Mona Wide", "t-monawide.ttf", dict(wght=800, wdth=125))
make("archivo", "Archivo[[]*", "Archivo Black", "t-archivoblack.ttf", dict(wght=900, wdth=100))
make("archivo", "Archivo[[]*", "Archivo Narrow", "t-archivonarrow.ttf", dict(wght=700, wdth=70))
make("anton", W, "Anton", "t-anton.ttf")
make("bangers", W, "Bangers", "t-bangers.ttf")
make("baloo2", "Baloo2*", "Baloo", "t-baloo.ttf", dict(wght=800))
make("bungee", W, "Bungee", "t-bungee.ttf")
make("lobster", W, "Lobster", "t-lobster.ttf")
make("delagothicone", W, "Dela Gothic", "t-dela.ttf")
make("montserrat", "Montserrat[[]*", "Montserrat", "t-montserrat.ttf", dict(wght=800))
make("bevietnampro", "BeVietnamPro-Medium.ttf", "Be Vietnam", "t-bevietnam.ttf")
make("patrickhand", W, "Patrick Hand", "t-patrick.ttf")
make("vt323", W, "VT323", "t-vt323.ttf")
make("playfairdisplay", "PlayfairDisplay[[]*", "Playfair", "t-playfair.ttf", dict(wght=700))
