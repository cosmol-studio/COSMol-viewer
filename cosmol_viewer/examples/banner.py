"""Render the 4AKE / 1AKE banner as a self-contained SVG and a 3200 x 1040 PNG.

Run from a checkout with cosmolkit and cosmol-viewer installed.
Extra dependencies: pip install fonttools resvg-py

The molecular panel is an embedded PNG. The lettering and layout are SVG paths.
The wordmark and diagonal composition follow COSMol Studio's official banner.
"""

import os
from base64 import b64encode
from pathlib import Path
from statistics import mean

from cosmolkit import Protein
from cosmol_viewer import Antialiasing, Cartoon, ImageOptions, Scene
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
from resvg_py import svg_to_bytes

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "docs-web/data/showcase"
OUTPUT = ROOT / "target/banner"
NAVY = "#102547"
PAPER = "#fffdfa"
ORANGE = "#ff6419"


def render_protein():
    """Draw both conformations in the same coordinate frame."""
    scene = Scene()
    centers = []
    # 1AKE was aligned to 4AKE on the core C-alpha atoms in the showcase data.
    for filename, color in [("4ake-open.pdb", "#54cebf"), ("1ake-aligned.pdb", "#9e84f3")]:
        protein = Protein.read(str(DATA / filename))
        centers.append([mean(axis) for axis in zip(*(atom.position for atom in protein.atoms))])
        scene.add(protein, Cartoon().color(color).silhouettes("#243e65", 2.5))

    scene.recenter([mean(axis) for axis in zip(*centers)])
    scene.set_camera_view(azimuth=70, elevation=-20, roll=12, distance=120, ortho_height=42)
    scene.set_lighting(0.67, 0.42, 0.14, color="#ffffff")
    scene.set_background_color(PAPER)
    scene.set_depth_cue(True)
    scene.set_depth_cue_range(0.32, 0.96)
    scene.set_multishadow(directions=16)
    options = ImageOptions(width=1716, height=1248, antialiasing=Antialiasing.supersampling(2))
    return scene.to_png(options=options)


def font(*names):
    # Use the original typefaces where available, with macOS and Linux alternatives.
    folders = [
        Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts",
        Path("/System/Library/Fonts/Supplemental"),
        Path("/usr/share/fonts/truetype/dejavu"),
        Path("/usr/share/fonts/dejavu-sans-fonts"),
        Path("/usr/share/fonts/dejavu-sans-mono-fonts"),
        Path.home() / ".local/share/fonts",
    ]
    for name in names:
        for folder in folders:
            if (folder / name).is_file():
                return TTFont(folder / name)
    raise FileNotFoundError(f"Install one of these fonts: {', '.join(names)}")


def label(text, x, y, size, fill, font, tracking=0):
    """Outline each glyph so the finished SVG needs no installed fonts."""
    glyphs, cmap = font.getGlyphSet(), font.getBestCmap()
    factor = size / font["head"].unitsPerEm
    cursor = 0
    paths = []
    for char in text:
        name = cmap[ord(char)]
        if char != " ":
            pen = SVGPathPen(glyphs)
            glyphs[name].draw(pen)
            paths.append(f'<path transform="translate({cursor:.4f} 0)" d="{pen.getCommands()}"/>')
        cursor += font["hmtx"][name][0] + tracking / factor
    return (f'<g aria-label="{text}" fill="{fill}" transform="translate({x} {y}) '
            f'scale({factor} {-factor})">' + "".join(paths) + "</g>")


def cosmol_mark(x, y, width):
    # The parent project's outlined wordmark, including its molecular O.
    return f'''<g aria-label="COSMol" transform="translate({x} {y}) scale({width / 509})"
        fill="#fffdf6" fill-rule="evenodd">
      <path d="M94 35H69Q65 22 50 22C34 22 26 34 26 50S34 78 50 78Q65 78 70 64H95C91 87 74 100 50 100C20 100 0 79 0 50S20 0 50 0C74 0 91 14 94 35Z"/>
      <path d="M150 0a50 50 0 1 0 0 100a50 50 0 1 0 0 -100M150 22C134 22 125 34 125 50S134 78 150 78S175 66 175 50S166 22 150 22"/>
      <path d="M285 31H261Q260 20 245 20C236 20 232 23 232 28C232 34 238 36 255 40C278 45 287 54 287 69C287 89 270 100 247 100C220 100 205 87 204 67H229C230 76 236 80 248 80C257 80 262 77 262 72C262 66 257 64 241 60C219 55 207 48 207 30C207 11 223 0 246 0C269 0 284 12 285 31Z"/>
      <path d="M296 98V2H321L345 46L369 2H394V98H370V44L349 81H341L320 44V98Z"/>
      <path d="M486 2H509V98H486Z"/>
      <g transform="translate(440 63) scale(.556)">
        <path d="M0 -58L51 -29V29L0 58L-51 29V-29Z" fill="none" stroke="#fffdf6" stroke-width="19"/>
        <circle cy="-58" r="14"/><circle cx="51" cy="-29" r="14" fill="{ORANGE}"/>
        <circle cx="51" cy="29" r="14"/><circle cy="58" r="14"/>
        <circle cx="-51" cy="29" r="14"/><circle cx="-51" cy="-29" r="14"/>
      </g>
    </g>'''


def banner(png):
    mono = font("consolab.ttf", "Courier New Bold.ttf", "DejaVuSansMono-Bold.ttf")
    display = font("ariblk.ttf", "Arial Black.ttf", "DejaVuSans-Bold.ttf")
    sans = font("segoeui.ttf", "Arial.ttf", "DejaVuSans.ttf")
    encoded = b64encode(png).decode("ascii")
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="3200" height="1040" viewBox="0 0 1600 520">
      <title>COSMol Viewer — Molecular visualization across native, notebook and web</title>
      <desc>Open 4AKE in teal and aligned closed 1AKE in violet.
      The navy, warm white, orange and molecular wordmark follow COSMol Studio.</desc>
      <defs>
        <clipPath id="scene"><path d="M0 0H715L595 520H0Z"/></clipPath>
      </defs>
      <rect width="1600" height="520" fill="{NAVY}"/>
      <g clip-path="url(#scene)">
        <rect width="740" height="520" fill="{PAPER}"/>
        <image width="715" height="520" href="data:image/png;base64,{encoded}"/>
      </g>
      <path d="M723 0L603 520" stroke="{ORANGE}" stroke-width="5"/>
      {label('COSMOL STUDIO', 762, 68, 17, '#a3c4ea', mono, tracking=2.6)}
      {label('RUST / PYTHON / JS', 1351, 68, 17, '#89a8ce', mono, tracking=.9)}
      {cosmol_mark(758, 125, 776)}
      {label('VIEWER', 758, 355, 102, ORANGE, display, tracking=7.5)}
      {label('Molecular scenes. One Rust core.', 763, 398, 23, '#b8cde8', sans)}
      <path d="M762 435H1537" stroke="#4b6b94" stroke-width="1.4"/>
      <path d="M762 435H870" stroke="{ORANGE}" stroke-width="5"/>
      {label('NATIVE', 764, 480, 20, '#f0f6ff', mono, tracking=2.4)}
      <circle cx="985" cy="473" r="3.2" fill="{ORANGE}"/>
      {label('NOTEBOOK', 1109, 480, 20, '#f0f6ff', mono, tracking=2.4)}
      <circle cx="1342" cy="473" r="3.2" fill="{ORANGE}"/>
      {label('WEB', 1492, 480, 20, '#f0f6ff', mono, tracking=2.4)}
    </svg>'''


if __name__ == "__main__":
    OUTPUT.mkdir(parents=True, exist_ok=True)
    svg = banner(render_protein())
    (OUTPUT / "banner.svg").write_text(svg, encoding="utf-8")
    (OUTPUT / "banner.png").write_bytes(svg_to_bytes(svg_string=svg))
    print(f"Saved banner.svg and banner.png in {OUTPUT}")
