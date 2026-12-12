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

TITLE = "ggplot-rs · the Grammar of Graphics in Rust"
DESC = (
    "The ggplot-rs wordmark on navy with the line 'ggplot2's Grammar of "
    "Graphics, in Rust.' A plot builds up layer by layer from left to right: "
    "raw points, then a faint grid and histogram, then smoothed trends with "
    "confidence ribbons for two groups, ending in sideways marginal densities."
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


def graphic(x0, x1, y0, y1, seed=7):
    """A plot assembling itself: points → grid/bars → smooth + ribbon → density."""
    rnd = random.Random(seed)
    w, h = x1 - x0, y1 - y0
    out = []

    # faint grid (ggplot's panel), fades in with the mask
    for i in range(1, 6):
        gx = x0 + w * i / 6
        out.append(
            f'<line x1="{gx:.1f}" y1="{y0:.1f}" x2="{gx:.1f}" y2="{y1:.1f}" '
            f'stroke="{WHITE}" stroke-opacity="0.07" stroke-width="1"/>'
        )
    for i in range(1, 4):
        gy = y0 + h * i / 4
        out.append(
            f'<line x1="{x0:.1f}" y1="{gy:.1f}" x2="{x1:.1f}" y2="{gy:.1f}" '
            f'stroke="{WHITE}" stroke-opacity="0.07" stroke-width="1"/>'
        )

    # histogram along the bottom
    nb = 16
    bw = w / nb
    for i in range(nb):
        t = (i + 0.5) / nb
        hgt = h * 0.32 * (0.25 + math.exp(-((t - 0.62) ** 2) / 0.05)) / 1.25
        out.append(
            f'<rect x="{x0 + i * bw + 1:.1f}" y="{y1 - hgt:.1f}" '
            f'width="{bw - 2:.1f}" height="{hgt:.1f}" fill="{WHITE}" fill-opacity="0.045"/>'
        )

    groups = [
        (ORANGE, lambda t: 0.62 - 0.28 * t + 0.10 * math.sin(6.0 * t), 0.055),
        (TEAL, lambda t: 0.80 - 0.52 * t ** 1.4 + 0.05 * math.sin(4.0 * t + 1), 0.05),
    ]
    xs = [i / 40 for i in range(41)]
    for color, f, sd in groups:
        to_xy = lambda t, v: (x0 + t * w, y0 + v * h)
        # confidence ribbons (nested), widen to the right
        for k, op in ((2.2, 0.10), (1.2, 0.18)):
            up = [to_xy(t, f(t) - k * sd * (0.5 + t)) for t in xs]
            lo = [to_xy(t, f(t) + k * sd * (0.5 + t)) for t in xs]
            out.append(
                f'<path d="{ribbon(up, lo)}" fill="{color}" fill-opacity="{op}" stroke="none"/>'
            )
        out.append(
            f'<path d="{smooth_path([to_xy(t, f(t)) for t in xs])}" fill="none" '
            f'stroke="{color}" stroke-width="2.6" stroke-linecap="round"/>'
        )
        # observations
        for i in range(18):
            t = (i + rnd.random() * 0.8) / 18
            v = f(t) + rnd.gauss(0, sd * 1.1)
            px, py = to_xy(t, v)
            out.append(
                f'<circle cx="{px:.1f}" cy="{py:.1f}" r="3.6" fill="{color}" '
                f'fill-opacity="0.9" stroke="{NAVY}" stroke-width="1"/>'
            )
        # sideways marginal density at the right edge
        mu = f(1.0)
        dens = []
        for j in range(41):
            v = mu + (j / 40 - 0.5) * 8 * sd
            dens.append((v, math.exp(-((v - mu) ** 2) / (2 * (1.5 * sd) ** 2))))
        top = [(x1 + 6 + 26 * dv, y0 + v * h) for v, dv in dens]
        out.append(
            f'<path d="M{x1 + 6:.1f},{top[0][1]:.1f} L{smooth_path(top)[1:]} '
            f'L{x1 + 6:.1f},{top[-1][1]:.1f} Z" fill="{color}" fill-opacity="0.35" '
            f'stroke="{color}" stroke-width="1.6"/>'
        )
        out.append(
            f'<line x1="{x1 + 6:.1f}" y1="{top[0][1]:.1f}" x2="{x1 + 6:.1f}" '
            f'y2="{top[-1][1]:.1f}" stroke="{color}" stroke-width="2"/>'
        )
    return "".join(out)


# ---------------------------------------------------------------- page ----
def banner(width, height, mobile):
    if mobile:
        gx0, gx1, gy0, gy1 = 16, 520, 140, 300
        grad = f'x1="0" y1="0" x2="260" y2="0"'
        text = text_block(34, 34, True)
    else:
        gx0, gx1, gy0, gy1 = 600, 1110, 30, 226
        grad = f'x1="600" y1="0" x2="840" y2="0"'
        text = text_block(66, 66, False)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
        f'width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" '
        f'aria-labelledby="title description"><title id="title">{TITLE}</title>'
        f'<desc id="description">{DESC}</desc><defs>'
        f'<linearGradient id="fd-g" gradientUnits="userSpaceOnUse" {grad}>'
        f'<stop offset="0" stop-color="#fff" stop-opacity="0.15"/>'
        f'<stop offset="0.4" stop-color="#fff" stop-opacity="0.5"/>'
        f'<stop offset="1" stop-color="#fff" stop-opacity="1"/></linearGradient>'
        f'<mask id="fd" maskUnits="userSpaceOnUse" x="0" y="0" width="{width}" height="{height}">'
        f'<rect width="{width}" height="{height}" fill="url(#fd-g)"/></mask></defs>'
        f'<rect width="{width}" height="{height}" fill="{NAVY}"/>'
        f'<g mask="url(#fd)">{graphic(gx0, gx1, gy0, gy1)}</g>{text}</svg>\n'
    )


if __name__ == "__main__":
    for name, (w, h, mobile) in {
        "header.svg": (1200, 256, False),
        "header-mobile.svg": (600, 318, True),
    }.items():
        with open(os.path.join(HERE, name), "w") as fh:
            fh.write(banner(w, h, mobile))
        print("wrote", name)
