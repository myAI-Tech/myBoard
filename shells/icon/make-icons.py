#!/usr/bin/env python3
"""make-icons.py: draws the app icons from one drawing, the smiling "my" keyboard.

    pip install cairosvg && python3 shells/icon/make-icons.py      (from the repo root)

Writes the PNGs into the iPhone and Mac apps' asset catalogs, and `preview.png` here with
every colour pairing from the design sheet side by side. The drawing is the original's
outline (mark.svg), with the cursor nose redrawn as a rounded pointer to match the strokes.

    light:  orange on the light grey
    dark:   orange on the dark keycap grey
    tinted: white on black; iOS tints it the person's chosen colour
    Mac:    the dark one, on Apple's Mac icon grid (a rounded square, inset)
    alternates (iPhone, picked in the app's menu): the other four pairings
"""

import pathlib
import re

import cairosvg

DARK, NAVY, ORANGE, LIGHT, WHITE = "#23282E", "#303440", "#E9452A", "#EDEEF2", "#FFFFFF"

# The drawing: the outline traced from the original (mark.svg, 2900 units square), placed
# in a 586-unit square from (222, 234); and the nose, a rounded pointer, drawn here.
MARK = re.search(r' d="([^"]+)"', (pathlib.Path(__file__).parent / "mark.svg").read_text()).group(1)
NOSE = "M531,592 L528,611 L522,605 L512,601 Z"
LINES = (
    f'<path fill="{{ink}}" fill-rule="evenodd" transform="translate(222,234) scale({586 / 2900})" d="{MARK}"/>'
    f'<path fill="{{ink}}" stroke="{{ink}}" stroke-width="9" stroke-linejoin="round" d="{NOSE}"/>'
)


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
        f"{shape}<g {scale}>{LINES.format(ink=ink)}</g>"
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

# The other pairings, as alternate iPhone icons (App/AppIcons.swift names them).
ALTERNATES = {"AppIcon-Night": (DARK, WHITE), "AppIcon-Ember": (ORANGE, NAVY), "AppIcon-Navy": (NAVY, ORANGE), "AppIcon-Bright": (ORANGE, WHITE)}
catalog = root / "shells/ios/App/Assets.xcassets"
for name, (back, ink) in ALTERNATES.items():
    folder = catalog / f"{name}.appiconset"
    folder.mkdir(exist_ok=True)
    png(folder / "icon.png", 1024, back, ink)
    (folder / "Contents.json").write_text(
        '{\n  "images" : [ { "filename" : "icon.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" } ],\n'
        '  "info" : { "author" : "xcode", "version" : 1 }\n}\n'
    )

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
