#!/usr/bin/env python3
"""Generate the README header banners (header.svg, header-mobile.svg).

Text is set with Typst (Lato) and embedded as outlined glyphs, so the SVGs
render identically on GitHub without web fonts. Requires `typst` on PATH and
the Lato font (pass its directory via LATO_DIR, default ~/.local/share/fonts).

    python3 assets/readme/make_header.py
"""
import math
import os
import random
import re
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
FONT_DIR = os.environ.get("LATO_DIR", os.path.expanduser("~/.local/share/fonts"))

NAVY = "#14293A"
WHITE = "#F4F7F8"
TEAL = "#4FB8A3"
ORANGE = "#E8874A"
GREY = "#A9B6BF"
PANEL = "#1C3549"

TITLE = "ggplot-rs · the Grammar of Graphics in Rust"
DESC = (
    "The ggplot-rs wordmark on navy with the line 'ggplot2's Grammar of "
    "Graphics, in Rust.' Beside it, a facet grid of eight small panels, one "
    "geom each: bars, scatter with smooth and ribbon, boxplots, densities, "
    "a tile heatmap, violins, lines and a stacked area."
)


# ---------------------------------------------------------------- text ----
def typst_svg(markup, size, color, weight="regular"):
    """Render one line of text with Typst; return (inner_svg, width, height) in pt."""
    src = (
        '#set page(width: auto, height: auto, margin: 0pt, fill: none)\n'
        f'#set text(font: "Lato", size: {size}pt, fill: rgb("{color}"), '
        f'weight: "{weight}", top-edge: "cap-height", bottom-edge: "descender")\n'
        f"{markup}\n"
    )
    with tempfile.TemporaryDirectory() as d:
        typ, out = os.path.join(d, "t.typ"), os.path.join(d, "t.svg")
        open(typ, "w").write(src)
        subprocess.run(
            ["typst", "compile", "--font-path", FONT_DIR, typ, out], check=True
        )
        svg = open(out).read()
    m = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg)
    w, h = float(m.group(1)), float(m.group(2))
    svg = re.sub(r"<\?xml[^>]*\?>", "", svg).strip()
    return svg, w, h


def place(svg, w, h, x, y):
    """Position a Typst SVG with its top-left corner at (x, y)."""
    return re.sub(
        r"<svg ",
        f'<svg x="{x:.1f}" y="{y:.1f}" ',
        re.sub(r' (width|height)="[^"]*pt"', "", svg, count=2),
        count=1,
    ).replace("<svg ", f'<svg width="{w:.1f}" height="{h:.1f}" ', 1)


def text_block(x, y, mobile):
    s = 0.82 if mobile else 1.0
    word, ww, wh = typst_svg(
        f'ggplot-rs#text(fill: rgb("{ORANGE}"))[.]', 64 * s, WHITE, "bold"
    )
    tag, tw, th = typst_svg(
        "ggplot2’s Grammar of Graphics, in Rust.", 23 * s, TEAL
    )
    parts = [place(word, ww, wh, x, y), place(tag, tw, th, x, y + wh + 12 * s)]
    if not mobile:
        sub, sw, sh = typst_svg(
            "Validated against R · SVG · PNG · CLI · WASM · npm", 16, GREY
        )
        parts.append(place(sub, sw, sh, x, y + wh + 12 + th + 12))
    return "".join(parts)


# ------------------------------------------------------------- graphic ----
def smooth_path(pts):
    """Catmull-Rom through pts as cubic Béziers."""
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f}"
    for i in range(len(pts) - 1):
        p0 = pts[max(i - 1, 0)]
        p1, p2 = pts[i], pts[i + 1]
        p3 = pts[min(i + 2, len(pts) - 1)]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C{c1[0]:.1f},{c1[1]:.1f} {c2[0]:.1f},{c2[1]:.1f} {p2[0]:.1f},{p2[1]:.1f}"
    return d


def ribbon(upper, lower):
    d = smooth_path(upper)
    d += f" L{lower[-1][0]:.1f},{lower[-1][1]:.1f}"
    d += smooth_path(lower[::-1])[len(f"M{lower[-1][0]:.1f},{lower[-1][1]:.1f}"):]
    return d + " Z"


def graphic(x0, x1, y0, y1, cols=4, rows=2, seed=7):
    """A facet grid of small panels, one geom per panel (a mini gallery)."""
    rnd = random.Random(seed)
    gap = 12
    pw = (x1 - x0 - gap * (cols - 1)) / cols
    ph = (y1 - y0 - gap * (rows - 1)) / rows
    panels = [p_bars, p_scatter, p_boxplot, p_density, p_tiles, p_violin, p_lines, p_stacked]
    out = []
    for k, draw in enumerate(panels[: cols * rows]):
        px = x0 + (k % cols) * (pw + gap)
        py = y0 + (k // cols) * (ph + gap)
        out.append(f'<rect x="{px:.1f}" y="{py:.1f}" width="{pw:.1f}" height="{ph:.1f}" rx="3" fill="{PANEL}"/>')
        for i in range(1, 4):
            gx = px + pw * i / 4
            gy = py + ph * i / 4
            out.append(f'<line x1="{gx:.1f}" y1="{py:.1f}" x2="{gx:.1f}" y2="{py + ph:.1f}" stroke="{WHITE}" stroke-opacity="0.06"/>')
            out.append(f'<line x1="{px:.1f}" y1="{gy:.1f}" x2="{px + pw:.1f}" y2="{gy:.1f}" stroke="{WHITE}" stroke-opacity="0.06"/>')
        m = 8  # inner margin
        X = lambda t, px=px: px + m + t * (pw - 2 * m)
        Y = lambda v, py=py: py + ph - m - v * (ph - 2 * m)
        out.append(draw(X, Y, rnd))
    return "".join(out)


def p_bars(X, Y, rnd):
    vals = [0.35, 0.62, 0.9, 0.55, 0.78, 0.3]
    n, o = len(vals), []
    for i, v in enumerate(vals):
        c = ORANGE if i == 2 else TEAL
        x, w = X(i / n + 0.12 / n), X(0.76 / n) - X(0)
        o.append(f'<rect x="{x:.1f}" y="{Y(v):.1f}" width="{w:.1f}" height="{Y(0) - Y(v):.1f}" fill="{c}"/>')
    return "".join(o)


def p_scatter(X, Y, rnd):
    f = lambda t: 0.15 + 0.7 * t ** 1.6
    o = [f'<path d="{ribbon([(X(t / 20), Y(f(t / 20) + 0.08 + 0.06 * t / 20)) for t in range(21)], [(X(t / 20), Y(f(t / 20) - 0.08 - 0.06 * t / 20)) for t in range(21)])}" fill="{ORANGE}" fill-opacity="0.22"/>']
    for _ in range(26):
        t = rnd.random()
        o.append(f'<circle cx="{X(t):.1f}" cy="{Y(min(1, max(0, f(t) + rnd.gauss(0, 0.09)))):.1f}" r="2.4" fill="{TEAL}"/>')
    o.append(f'<path d="{smooth_path([(X(t / 20), Y(f(t / 20))) for t in range(21)])}" fill="none" stroke="{ORANGE}" stroke-width="2"/>')
    return "".join(o)


def p_boxplot(X, Y, rnd):
    o = []
    for i, (lo, q1, md, q3, hi, c) in enumerate([(0.1, 0.3, 0.42, 0.55, 0.8, TEAL), (0.25, 0.45, 0.6, 0.72, 0.95, ORANGE), (0.05, 0.18, 0.28, 0.4, 0.6, WHITE)]):
        cx, w = X((i + 0.5) / 3), (X(1) - X(0)) / 3 * 0.5
        o.append(f'<line x1="{cx:.1f}" y1="{Y(lo):.1f}" x2="{cx:.1f}" y2="{Y(hi):.1f}" stroke="{c}" stroke-width="1.4"/>')
        o.append(f'<rect x="{cx - w / 2:.1f}" y="{Y(q3):.1f}" width="{w:.1f}" height="{Y(q1) - Y(q3):.1f}" fill="{c}" fill-opacity="0.3" stroke="{c}" stroke-width="1.4"/>')
        o.append(f'<line x1="{cx - w / 2:.1f}" y1="{Y(md):.1f}" x2="{cx + w / 2:.1f}" y2="{Y(md):.1f}" stroke="{c}" stroke-width="2.2"/>')
    return "".join(o)


def p_density(X, Y, rnd):
    o = []
    for mu, sd, a, c in ((0.35, 0.12, 0.9, TEAL), (0.65, 0.16, 0.65, ORANGE)):
        pts = [(X(t / 40), Y(a * math.exp(-((t / 40 - mu) ** 2) / (2 * sd * sd)))) for t in range(41)]
        o.append(f'<path d="{smooth_path(pts)} L{X(1):.1f},{Y(0):.1f} L{X(0):.1f},{Y(0):.1f} Z" fill="{c}" fill-opacity="0.35" stroke="{c}" stroke-width="1.6"/>')
    return "".join(o)


def p_tiles(X, Y, rnd):
    o, n, m = [], 7, 4
    for i in range(n):
        for j in range(m):
            v = math.exp(-(((i - 4.2) / 2.5) ** 2 + ((j - 1.8) / 1.6) ** 2))
            c = ORANGE if v > 0.55 else TEAL
            op = 0.15 + 0.85 * (v if v <= 0.55 else (v - 0.3) / 0.7)
            x, y = X(i / n), Y((j + 1) / m)
            o.append(f'<rect x="{x + 0.5:.1f}" y="{y + 0.5:.1f}" width="{X(1 / n) - X(0) - 1:.1f}" height="{Y(0) - Y(1 / m) - 1:.1f}" fill="{c}" fill-opacity="{op:.2f}"/>')
    return "".join(o)


def p_violin(X, Y, rnd):
    o = []
    shapes = [(TEAL, [(0.45, 0.13, 1.0)]), (ORANGE, [(0.3, 0.1, 1.0), (0.72, 0.1, 0.8)]), (WHITE, [(0.55, 0.18, 1.0)])]
    for i, (c, comps) in enumerate(shapes):
        cx, hw = X((i + 0.5) / 3), (X(1) - X(0)) / 3 * 0.42
        d = lambda v: sum(a * math.exp(-((v - mu) ** 2) / (2 * sd * sd)) for mu, sd, a in comps)
        vs = [0.04 + 0.92 * k / 30 for k in range(31)]
        right = [(cx + hw * d(v), Y(v)) for v in vs]
        left = [(cx - hw * d(v), Y(v)) for v in vs]
        o.append(f'<path d="{ribbon(right, left)}" fill="{c}" fill-opacity="0.3" stroke="{c}" stroke-width="1.4"/>')
    return "".join(o)


def p_lines(X, Y, rnd):
    o = []
    for c, base, amp, ph in ((TEAL, 0.3, 0.18, 0.0), (ORANGE, 0.6, 0.15, 1.8), (WHITE, 0.45, 0.1, 3.5)):
        v, pts = base, []
        for k in range(13):
            v = base + amp * math.sin(k * 0.7 + ph) + rnd.gauss(0, 0.03)
            pts.append((X(k / 12), Y(v)))
        o.append(f'<path d="M' + " L".join(f"{x:.1f},{y:.1f}" for x, y in pts) + f'" fill="none" stroke="{c}" stroke-width="1.8" stroke-linejoin="round"/>')
    return "".join(o)


def p_stacked(X, Y, rnd):
    o, ts = [], [k / 20 for k in range(21)]
    layers = [(TEAL, lambda t: 0.25 + 0.1 * math.sin(5 * t)), (ORANGE, lambda t: 0.15 + 0.15 * t), (WHITE, lambda t: 0.12 + 0.08 * math.cos(4 * t))]
    lower = [0.0] * len(ts)
    for c, f in layers:
        upper = [lo + f(t) for lo, t in zip(lower, ts)]
        o.append(f'<path d="{ribbon([(X(t), Y(u)) for t, u in zip(ts, upper)], [(X(t), Y(l)) for t, l in zip(ts, lower)])}" fill="{c}" fill-opacity="{0.25 if c == WHITE else 0.6}"/>')
        lower = upper
    return "".join(o)


# ---------------------------------------------------------------- page ----
def banner(width, height, mobile):
    if mobile:
        gx0, gx1, gy0, gy1 = 34, 566, 132, 298
        text = text_block(34, 34, True)
    else:
        gx0, gx1, gy0, gy1 = 570, 1166, 28, 228
        text = text_block(66, 66, False)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
        f'width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" '
        f'aria-labelledby="title description"><title id="title">{TITLE}</title>'
        f'<desc id="description">{DESC}</desc>'
        f'<rect width="{width}" height="{height}" fill="{NAVY}"/>'
        f'{graphic(gx0, gx1, gy0, gy1)}{text}</svg>\n'
    )


if __name__ == "__main__":
    for name, (w, h, mobile) in {
        "header.svg": (1200, 256, False),
        "header-mobile.svg": (600, 318, True),
    }.items():
        with open(os.path.join(HERE, name), "w") as fh:
            fh.write(banner(w, h, mobile))
        print("wrote", name)
