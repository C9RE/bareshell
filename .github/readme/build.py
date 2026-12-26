"""Draws the README artwork: .github/readme/{hero,admin}-{light,dark}.svg

Text is Inter (SIL OFL) turned into outlines, so it looks the same on every machine. Get the font first:
  https://github.com/google/fonts/raw/main/ofl/inter/Inter%5Bopsz%2Cwght%5D.ttf
  uv run --with fonttools --with uharfbuzz python .github/readme/build.py Inter.ttf
"""
import io, math, pathlib, sys
import uharfbuzz as hb
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

OUT = pathlib.Path(__file__).parent
FONTS = {}


def font(weight, opsz):
    if (weight, opsz) not in FONTS:
        f = instantiateVariableFont(TTFont(sys.argv[1]), {"wght": weight, "opsz": opsz})
        buf = io.BytesIO()
        f.save(buf)
        FONTS[weight, opsz] = f.getGlyphSet(), f.getGlyphOrder(), hb.Font(hb.Face(buf.getvalue())), f["head"].unitsPerEm
    return FONTS[weight, opsz]


def text(s, x, y, size, fill, weight=400, opsz=14, track=0.0, anchor="start", extra=""):
    glyphs, order, shaper, upm = font(weight, opsz)
    b = hb.Buffer()
    b.add_str(s)
    b.guess_segment_properties()
    hb.shape(shaper, b, {"kern": True, "liga": False})
    k = size / upm
    width = sum(p.x_advance for p in b.glyph_positions) * k + track * size * (len(s) - 1)
    x -= {"start": 0, "middle": width / 2, "end": width}[anchor]
    pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.1f}".rstrip("0").rstrip("."))
    for info, pos in zip(b.glyph_infos, b.glyph_positions):
        glyphs[order[info.codepoint]].draw(TransformPen(pen, (k, 0, 0, -k, x + pos.x_offset * k, y - pos.y_offset * k)))
        x += pos.x_advance * k + track * size
    return f'<path d="{pen.getCommands()}" fill="{fill}"{extra}/>'


# line icons on a 24 px grid
ICONS = {
    "view": '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="3"/>',
    "refresh": '<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20.5 3.5v4.6h-4.6"/>',
    "disk": '<path d="M12 3.5a8.5 8.5 0 1 0 8.5 8.5H12Z"/><path d="M15.5 3.6a8.5 8.5 0 0 1 4.9 4.9h-4.9Z"/>',
    "info": '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.6v.2"/>',
    "display": '<rect x="3" y="4.5" width="18" height="12" rx="1.5"/><path d="M8.5 20h7M12 16.5V20"/>',
    "brush": '<path d="M20.5 3.5 11 13M8.6 13.2c-2.6 0-3 2-3.2 3.9-.1 1.100-.9 1.900-1.900 2.400 3.500 1.200 8.300.700 8.300-3.200a3.100 3.100 0 0 0-3.200-3.100Z"/>',
    "open": '<path d="M13.500 4.500h6v6M19.500 4.500l-8 8M10 5.500H6A1.500 1.500 0 0 0 4.500 7v11A1.500 1.500 0 0 0 6 19.500h11a1.500 1.500 0 0 0 1.500-1.500v-4"/>',
    "shield": '<path d="M12 3.200 19.500 6v5.500c0 4.600-3 7.700-7.500 9.300-4.500-1.600-7.500-4.700-7.500-9.300V6Z"/><path d="M12 3.200v17.600M4.500 11.800h15"/>',
    "with": '<rect x="4" y="4" width="6.500" height="6.500" rx="1"/><rect x="4" y="13.500" width="6.500" height="6.500" rx="1"/><rect x="13.500" y="13.500" width="6.500" height="6.500" rx="1"/><path d="M16.750 4v6.500M13.500 7.250H20"/>',
    "folder": '<path d="M3 7a1.500 1.500 0 0 1 1.500-1.500h4.700l2.300 2.500h8A1.500 1.500 0 0 1 21 9.500v8a1.500 1.500 0 0 1-1.500 1.500h-15A1.500 1.500 0 0 1 3 17.500Z"/>',
}

LIGHT = dict(ink="#1d1d1f", menu="#fbfbfd", line="#dcdce1", icon="#515154", stage="#f5f5f7", hover="#0071e3", edge="#000", edge_o=".08")
DARK = dict(ink="#f5f5f7", menu="#252528", line="#414146", icon="#b4b4ba", stage="#1c1c1f", hover="#0a6fdb", edge="#fff", edge_o=".14")
ROW, SEP, PAD = 72, 25, 14


def row(t, x, y, w, icon, label, sub=False, on=False):
    ink, ic = ("#fff", "#fff") if on else (t["ink"], t["icon"])
    out = f'<rect x="{x + PAD}" y="{y}" width="{w - 2 * PAD}" height="{ROW}" rx="14" fill="{t["hover"]}"/>' if on else ""
    out += f'<g transform="translate({x + 38} {y + 19}) scale(1.42)" fill="none" stroke="{ic}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{ICONS[icon]}</g>'
    out += text(label, x + 98, y + 47, 32, ink, 450, 20, -0.012)
    if sub:
        out += f'<path d="m{x + w - 52} {y + 27} 9 9-9 9" fill="none" stroke="{ic}" stroke-width="2.600" stroke-linecap="round" stroke-linejoin="round"/>'
    return out


def sep(t, x, y, w):
    return f'<path d="M{x + 30} {y + SEP / 2}H{x + w - 30}" stroke="{t["line"]}" stroke-width="1.500"/>'


def bloom(cx, cy):
    """Folded petals fanning out from one point: the Windows 11 wallpaper, gone rusty."""
    out = ""
    for ring, (n, length, wide, spread) in enumerate([(11, 760, 250, 196), (9, 590, 205, 170), (7, 420, 150, 140)]):
        for i in sorted(range(n), key=lambda i: -abs(i - (n - 1) / 2)):
            a = -spread / 2 + spread * i / (n - 1)
            l = length * (1 - 0.10 * abs(math.sin(math.radians(a))))
            side = "a" if i % 2 else "b"
            out += (f'<path transform="translate({cx} {cy}) rotate({a:.1f})" fill="url(#{side}{ring})" stroke="#ffd9bd" stroke-opacity=".28" stroke-width="1.500" '
                    f'd="M0 0C{-wide * .55:.0f} {-l * .28:.0f} {-wide:.0f} {-l * .74:.0f} {-wide * .1:.0f} {-l:.0f}C{wide * .72:.0f} {-l * .93:.0f} {wide * .66:.0f} {-l * .34:.0f} 0 0Z"/>')
    return out


def petals():
    stops = [("#5a1a07", "#c2480f", "#ff9a56"), ("#421003", "#9c330b", "#f0722c"),
             ("#7a2408", "#dc5a18", "#ffb279"), ("#5a1605", "#b7410e", "#fb8b45"),
             ("#8f2d0a", "#ee7430", "#ffd0a4"), ("#6c1e07", "#cf5216", "#ffa668")]
    out = ""
    for i, (a, b, c) in enumerate(stops):
        out += (f'<linearGradient id="{"ab"[i % 2]}{i // 2}" x1=".3" y1="1" x2=".7" y2="0"><stop stop-color="{a}"/>'
                f'<stop offset=".58" stop-color="{b}"/><stop offset="1" stop-color="{c}"/></linearGradient>')
    return out


def svg(w, h, title, desc, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-labelledby="t d">'
            f'<title id="t">{title}</title><desc id="d">{desc}</desc>{body}</svg>\n')


def hero(t):
    W, H, top = 1280, 1130, 372
    mw, x, y = 640, 320, top + 104
    # above the row that goes: View, Refresh. Below it: Properties, Display settings, Personalize
    upper = row(t, x, y + PAD, mw, "view", "View", True) + sep(t, x, y + PAD + ROW, mw) + row(t, x, y + PAD + ROW + SEP, mw, "refresh", "Refresh")
    cut = y + PAD + 2 * ROW + SEP
    lower_h = 3 * ROW + SEP + PAD
    lower = (row(t, x, cut, mw, "info", "Properties") + sep(t, x, cut + ROW, mw)
             + row(t, x, cut + ROW + SEP, mw, "display", "Display settings") + row(t, x, cut + 2 * ROW + SEP, mw, "brush", "Personalize"))
    r = 24
    style = f"""<style>
@media (prefers-reduced-motion:no-preference){{
.low{{animation:up .7s cubic-bezier(.32,.72,0,1) 2.700s backwards}}
.gone{{animation:out 3s linear backwards}}
}}
.gone{{opacity:0}}
@keyframes up{{from{{transform:translateY({ROW}px)}}}}
@keyframes out{{0%,84%{{opacity:1}}94%,to{{opacity:0}}}}
</style>"""
    body = f"""<defs>{petals()}
<radialGradient id="sky" cx=".5" cy="1" r="1"><stop stop-color="#8a2c0b"/><stop offset=".55" stop-color="#330d03"/><stop offset="1" stop-color="#140502"/></radialGradient>
<clipPath id="stage"><rect y="{top}" width="{W}" height="{H - top}" rx="44"/></clipPath>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dy="22" stdDeviation="30" flood-color="#1a0400" flood-opacity=".5"/></filter></defs>{style}
{text("WinRust", W / 2, 132, 136, t["ink"], 650, 32, -0.04, "middle")}
{text("without the shit.", W / 2, 278, 136, t["ink"], 650, 32, -0.04, "middle")}
<g clip-path="url(#stage)"><rect y="{top}" width="{W}" height="{H - top}" fill="url(#sky)"/>{bloom(W / 2, H + 60)}</g>
<g filter="url(#sh)">
<path d="M{x} {cut + ROW}V{y + r}a{r} {r} 0 0 1 {r} {-r}H{x + mw - r}a{r} {r} 0 0 1 {r} {r}V{cut + ROW}Z" fill="{t["menu"]}"/>
<g class="gone">{row(t, x, cut, mw, "disk", "Disk usage (WinRust Disk)")}</g>
<g class="low"><path d="M{x} {cut}H{x + mw}V{cut + lower_h - r}a{r} {r} 0 0 1 {-r} {r}H{x + r}a{r} {r} 0 0 1 {-r} {-r}Z" fill="{t["menu"]}"/>{lower}</g>
{upper}</g>"""
    return svg(W, H, "WinRust without the shit", "The desktop right-click menu closes up as its Disk usage entry disappears. An illustration, not a screenshot.", body)


def admin(t):
    W, H = 1280, 700
    mw, x = 640, 520
    items = [("open", "Open"), ("shield", "Run as administrator"), ("with", "Open with…"), ("folder", "Open file location")]
    mh = 2 * PAD + ROW * len(items)
    y = (H - mh) / 2
    rows = "".join(row(t, x, y + PAD + i * ROW, mw, ic, lb, on=(i == 1)) for i, (ic, lb) in enumerate(items))
    ix, iy = 170, H / 2 - 135
    body = f"""<defs><linearGradient id="app" x2="0" y2="1"><stop stop-color="#f58a48"/><stop offset="1" stop-color="#b7410e"/></linearGradient>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dy="18" stdDeviation="26" flood-opacity=".2"/></filter></defs>
<rect width="{W}" height="{H}" rx="44" fill="{t["stage"]}"/>
<rect x="{ix}" y="{iy}" width="220" height="220" rx="52" fill="url(#app)"/>
<path d="m{ix + 62} {iy + 72} 42 38-42 38M{ix + 118} {iy + 152}h42" fill="none" stroke="#fff" stroke-width="17" stroke-linecap="round" stroke-linejoin="round"/>
<rect x="{ix - 8}" y="{iy + 156}" width="72" height="72" rx="16" fill="{t["menu"]}" stroke="{t["edge"]}" stroke-opacity="{t["edge_o"]}" stroke-width="2"/>
<path d="M{ix + 14} {iy + 206}c0-18 8-25 25-25M{ix + 29} {iy + 169}l12 12-12 12" fill="none" stroke="{t["hover"]}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/>
{text("Any program", ix + 110, iy + 282, 34, t["ink"], 500, 20, -0.015, "middle")}
<g filter="url(#sh)"><rect x="{x}" y="{y}" width="{mw}" height="{mh}" rx="24" fill="{t["menu"]}" stroke="{t["edge"]}" stroke-opacity="{t["edge_o"]}"/></g>{rows}"""
    return svg(W, H, "Run as administrator on shortcuts", "The right-click menu of a program shortcut with Run as administrator selected. An illustration, not a screenshot.", body)


for name, t in (("light", LIGHT), ("dark", DARK)):
    (OUT / f"hero-{name}.svg").write_text(hero(t), encoding="utf-8")
    (OUT / f"admin-{name}.svg").write_text(admin(t), encoding="utf-8")
