"""Feint's macOS bundle and installer artwork, rendered at the destination size."""
from math import cos, sin, tau
from pathlib import Path

from resvg_py import svg_to_bytes


def png(path: Path, width: int, height: int, body: str, scale: int = 1, *, canvas=None):
    w, h = canvas or (width, height)
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
           f'viewBox="0 0 {w} {h}">{body}</svg>')
    path.write_bytes(svg_to_bytes(svg_string=svg, zoom=scale, skip_system_fonts=True))


def dot(x, y, radius):
    return f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{radius:.2f}"/>'


def icon(points, template=False):
    # Optical masters use logical points, so 16@2x and 32@1x need different art.
    if points == 16:
        # Preserve the hook and stem in the smallest Finder list view.
        mark = ('<path d="M68 20 Q51 18 48 32 L38 71 Q37 78 31 80 M34 41 H64" fill="none" '
                'stroke="currentColor" stroke-width="12" stroke-linecap="round"/>')
    else:
        radius = 5.3 if template else 4.55
        mark = "".join(dot(x, y, radius) for x, y in [
            (69, 20), (58, 20), (48, 30), (36, 40), (46, 40), (56, 40),
            (66, 40), (44, 50), (43, 60), (41, 70), (31, 80),
        ])
    if template:
        return f'<g color="black" transform="translate(-10 -10) scale(1.2)">{mark}</g>'
    return f"""
    <linearGradient id="glass" x2="0" y2="1">
      <stop stop-color="#303030"/><stop offset="1" stop-color="#070707"/>
    </linearGradient>
    <rect x="7" y="7" width="86" height="86" rx="20" fill="url(#glass)"/>
    <g fill="white" color="white">{mark}</g>"""


def ripple(x, y, ink, opacity):
    # Round droplets with a gentle wave instead of a uniform dot grid.
    drops = []
    for ring in range(9):
        count = 48 + ring * 7
        for i in range(count):
            angle = tau * (i + ring * .38) / count
            r = 62 + 11 * ring + 6 * sin(3 * angle + ring * .28)
            drops.append(dot(r * cos(angle), r * sin(angle), 2.45 - ring * .215))
    return (f'<g transform="translate({x} {y})" fill="{ink}" opacity="{opacity}">'
            + "".join(drops) + "</g>")


def finder_background():
    return ("""
    <radialGradient id="veil" r="80%">
      <stop stop-color="#fff"/><stop offset="1" stop-color="#e4e4e4"/>
    </radialGradient>
    <rect width="100%" height="100%" fill="url(#veil)"/>
    <path d="M261 155h38m-13-13 13 13-13 13" fill="none" stroke="#181818"
          stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
    """ + ripple(8, 330, "#111", .31) + ripple(552, -10, "#111", .31))


def render(work: Path, resources: Path):
    icons = work / "Feint.iconset"
    icons.mkdir(exist_ok=True)
    background = finder_background()
    for scale, suffix in [(1, ""), (2, "@2x")]:
        for n in (16, 32, 128, 256, 512):
            png(icons / f"icon_{n}x{n}{suffix}.png", n, n, icon(n), scale, canvas=(100, 100))
        png(resources / f"FeintStatusTemplate{suffix}.png", 20, 20, icon(20, True), scale, canvas=(100, 100))
        png(work / f"Finder{suffix}.png", 560, 320, background, scale)
    installer = work / "Resources"
    installer.mkdir(exist_ok=True)
    for theme, ink in [("Light", "#111"), ("Dark", "#fff")]:
        png(installer / f"Ripple{theme}.png", 168, 180, ripple(0, 180, ink, .18))
