#!/usr/bin/env python3
"""make-icons.py: draws the app icons from one drawing, the smiling "my" keyboard.

    pip install cairosvg && python3 shells/icon/make-icons.py      (from the repo root)

Writes the PNGs into the iPhone and Mac apps' asset catalogs, and `preview.png` here with
every colour pairing from the design sheet side by side. The drawing is plain SVG below:
strokes with round ends and joins, so every corner (the cursor nose's too) is as soft as
the letters.

    light:  orange on the light grey
    dark:   orange on the dark keycap grey
    tinted: white on black; iOS tints it the person's chosen colour
    Mac:    the dark one, on Apple's Mac icon grid (a rounded square, inset)
"""

import pathlib

import cairosvg

DARK, NAVY, ORANGE, LIGHT, WHITE = "#23282E", "#303440", "#E9452A", "#EDEEF2", "#FFFFFF"

# The drawing, in a 586-unit square from (222, 234): "my" in one hand-drawn line, the y's
# tail running on round a key cap with a face (eyes, a pointer for a nose, a smile).
LINES = """
<path d="M336,420 C355,385 373,362 390,364 C406,366 410,392 408,418 L405,472"/>
<path d="M408,445 C418,400 440,366 461,366 C479,366 485,392 483,418 L481,472"/>
<path d="M483,445 C490,392 506,360 524,360 C542,360 552,384 550,410 L548,445
         C547,470 558,483 573,483 C595,483 612,450 617,365"/>
<path d="M617,365 L615,405 C613,445 626,457 645,457 C668,457 685,430 695,365"/>
<path d="M695,365 L695,640 C695,665 675,686 650,686 L385,686 C358,686 338,665 338,640
         L338,567 C338,542 358,522 385,522 L645,522"/>
<g stroke-width="18"><path d="M487,560 L487,574"/><path d="M557,560 L557,574"/></g>
<path stroke-width="11" d="M484,631 C505,650 540,650 561,631"/>
<path fill="{ink}" stroke-width="9" d="M531,592 L528,611 L522,605 L512,601 Z"/>
"""


def drawing(back: str, ink: str, mac: bool = False) -> str:
    """The icon's shapes, without the outer <svg>."""
    if mac:
        # Apple's Mac icon grid: 824 of 1024 wide, corners 185; the drawing a little smaller.
        s = 586 / 1024
        inset, r = 100 * s, 185 * s
        size = 586 - 2 * inset
        shape = f'<rect x="{222 + inset}" y="{234 + inset}" width="{size}" height="{size}" rx="{r}" fill="{back}"/>'
        scale = 'transform="translate(515,527) scale(0.8) translate(-515,-527)"'
    else:
        # iOS rounds the corners itself.
        shape, scale = f'<rect x="222" y="234" width="586" height="586" fill="{back}"/>', ""
    return (
        f'{shape}<g {scale} fill="none" stroke="{ink}" stroke-width="27" stroke-linecap="round" '
        f'stroke-linejoin="round">{LINES.format(ink=ink)}</g>'
    )


def svg(back: str, ink: str, mac: bool = False) -> str:
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="222 234 586 586">{drawing(back, ink, mac)}</svg>'


def png(path: pathlib.Path, size: int, back: str, ink: str, mac: bool = False) -> None:
    cairosvg.svg2png(bytestring=svg(back, ink, mac).encode(), write_to=str(path), output_width=size, output_height=size)
    print("wrote", path)


root = pathlib.Path(__file__).resolve().parents[2]
ios = root / "shells/ios/App/Assets.xcassets/AppIcon.appiconset"
png(ios / "icon-light.png", 1024, LIGHT, ORANGE)
png(ios / "icon-dark.png", 1024, DARK, ORANGE)
png(ios / "icon-tinted.png", 1024, "#000000", WHITE)
mac = root / "shells/macos/App/Assets.xcassets/AppIcon.appiconset"
for size in [16, 32, 64, 128, 256, 512, 1024]:
    png(mac / f"icon-{size}.png", size, DARK, ORANGE, mac=True)

# Every pairing from the design sheet, to compare: dark/white, orange/navy, dark/orange,
# navy/orange, light/orange, orange/white.
pairs = [(DARK, WHITE), (ORANGE, NAVY), (DARK, ORANGE), (NAVY, ORANGE), (LIGHT, ORANGE), (ORANGE, WHITE)]
tiles = "".join(
    f'<svg x="{(i % 3) * 600}" y="{(i // 3) * 600}" width="586" height="586" viewBox="222 234 586 586">'
    f"{drawing(back, ink, mac=True)}</svg>"
    for i, (back, ink) in enumerate(pairs)
)
sheet = f'<svg xmlns="http://www.w3.org/2000/svg" width="1786" height="1186">{tiles}</svg>'
cairosvg.svg2png(bytestring=sheet.encode(), write_to=str(pathlib.Path(__file__).parent / "preview.png"))
print("wrote preview.png")
