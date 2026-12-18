"""Regenerate the Windows and egui artwork from the approved master only.

Run with Python 3.11+, Pillow 10.4.0 and fontTools 4.52.1. Neither package
is required by Cargo or by the application. This is specific to Takeoff C.
"""
import argparse
import hashlib
import io
import struct
import xml.etree.ElementTree as ET
from pathlib import Path
from fontTools.pens.recordingPen import RecordingPen
from fontTools.svgLib.path import parse_path
from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parents[1] / "app" / "assets"
MASTER = ASSETS / "Tracknest-Takeoff-C.svg"
ICON = ASSETS / "Tracknest.ico"
MARK = ASSETS / "Tracknest-header.png"
EXPECTED = "08ae72eba2e886e9d3387de70f89151b4d2bcf03710e61b01e8870c3d8f5813e"
SIZES = (16, 20, 24, 28, 32, 36, 40, 48, 56, 60, 64, 72, 80, 96, 128, 192, 256)


def commands(element):
    pen = RecordingPen()
    parse_path(element.attrib["d"], pen)
    return pen.value


def artwork(*, tile=True):
    raw = MASTER.read_bytes()
    if hashlib.sha256(raw).hexdigest() != EXPECTED:
        raise ValueError("Expected the approved, byte-identical Takeoff C SVG")
    rect, group = ET.fromstring(raw)
    bird, trails = group
    ink = group.attrib["color"]
    # Work in SVG units at 32 samples per unit. Flatten the cubic curves
    # before the area filter so small icons keep the original proportions.
    scale = 32
    canvas = Image.new("RGBA", (128 * scale,) * 2)
    draw = ImageDraw.Draw(canvas)
    x, y, w, h, radius = [int(rect.attrib[k]) * scale for k in ("x","y","width","height","rx")]
    if tile:
        draw.rounded_rectangle((x, y, x+w-1, y+h-1), radius, fill=rect.attrib["fill"])

    outline = []
    for op, points in commands(bird):
        if op in ("moveTo", "lineTo"):
            outline.append(points[0])
        elif op == "curveTo":
            p0, p1, p2, p3 = outline[-1], *points
            for i in range(1, 129):
                t = i / 128
                u = 1 - t
                outline.append(tuple(u**3*a + 3*u*u*t*b + 3*u*t*t*c + t**3*d
                                     for a,b,c,d in zip(p0,p1,p2,p3)))
        elif op != "closePath":
            raise ValueError(op)
    draw.polygon([(round(a*scale),round(b*scale)) for a,b in outline],fill=ink)

    radius = int(trails.attrib["stroke-width"]) * scale // 2
    for op, points in commands(trails):
        if op == "endPath":
            continue
        x, y = (int(n)*scale for n in points[0])
        if op == "moveTo":
            left = x
        elif op == "lineTo":
            draw.rounded_rectangle((left-radius,y-radius,x+radius-1,y+radius-1),radius,fill=ink)
        else:
            raise ValueError(op)
    return canvas.convert("RGBa")


def windows_icon(canvas):
    table = bytearray(struct.pack("<HHH", 0, 1, len(SIZES)))
    images = bytearray()
    for side in SIZES:
        image = canvas.resize((side,side),Image.Resampling.BOX).convert("RGBA")
        buf = io.BytesIO()
        image.save(buf,format="PNG",compress_level=9)
        data = buf.getvalue()
        offset = 6 + 16*len(SIZES) + len(images)
        table.extend(struct.pack("<BBBBHHII",side % 256,side % 256,0,0,1,32,len(data),offset))
        images.extend(data)
    return table + images


def header_coverage():
    """A single coverage channel per vector size. The app supplies the tint."""
    canvas = artwork(tile=False).getchannel("a")
    strip = Image.new("L", (max(SIZES), sum(SIZES)))
    y = 0
    for side in SIZES:
        view = canvas
        if side == 16:
            # Frame the unchanged paths more tightly at 16 px. Otherwise the
            # second and third 0.75 px strokes land on adjacent rows.
            unit = canvas.width // 128
            view = canvas.crop(tuple(v * unit for v in (9, 6, 121, 118)))
        strip.paste(view.resize((side, side), Image.Resampling.BOX), (0, y))
        y += side
    data = io.BytesIO()
    strip.save(data, format="PNG", compress_level=9)
    return data.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true", help="Regenerate app/assets/Tracknest.ico")
    parser.add_argument("--write-header", action="store_true", help="Regenerate only the transparent header coverage")
    args = parser.parse_args()
    encoded = windows_icon(artwork())
    if args.write:
        ICON.write_bytes(encoded)
    if ICON.read_bytes() != encoded:
        raise ValueError("The Windows icon differs from the approved source rendering")
    header = header_coverage()
    if args.write_header:
        MARK.write_bytes(header)
    if MARK.read_bytes() != header:
        raise ValueError("The toolbar mark differs from the approved vector paths")
    print("Verified header", hashlib.sha256(header).hexdigest())
    print("Verified master", EXPECTED)
    print("Verified ICO", hashlib.sha256(encoded).hexdigest(), "sizes", SIZES)
