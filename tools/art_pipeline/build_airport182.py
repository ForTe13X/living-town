"""Paint the Prairie Transfer coach on the measured Prairie Air body.

The model faces -Z and stands at Y=0, on the same datum as the original
shuttle. Mount the sliding door at X=1.066, Z=-1.40 and move it 1 m toward +Z
to open. The roof remains a separate cutaway part.
"""

from argparse import ArgumentParser
from collections import Counter
from hashlib import sha256
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

import build_airport176 as shuttle_kit
from build_airport179 import brand
from build_court_props import ROOT
from build_retail154_sales import stream


GREEN = (36, 79, 76)
CREAM = (244, 235, 211)
OCHRE = (234, 177, 92)
PARTS = (
    (shuttle_kit.shuttle, ""),
    (shuttle_kit.roof, "-roof"),
    (shuttle_kit.door, "-door"),
)


def letter(draw, text, center, size, max_width, ink):
    while True:
        font = ImageFont.load_default(size=size)
        if font.getlength(text) <= max_width:
            break
        size -= 1
    draw.text(center, text, font=font, fill=ink, anchor="mm")


def paint(folder):
    shuttle_kit.write_art(folder)
    for name, base in [("enamel", (229, 219, 194)), ("slate", (68, 135, 125))]:
        surface = Image.new("RGB", (128, 128))
        pixels = surface.load()
        for y in range(surface.height):
            for x in range(surface.width):
                variation = 1.8 * sin(.21 * x + .39 * y) + 1.4 * cos(.71 * x - .13 * y)
                pixels[x, y] = tuple(round(channel + variation) for channel in base)
        surface.save(folder / f"{name}.png")

    side = Image.new("RGB", (1024, 192), GREEN)
    draw = ImageDraw.Draw(side)
    draw.rectangle((0, 0, 1023, 6), fill=OCHRE)
    brand(draw, (90, 97))
    letter(draw, "PRAIRIE TRANSFER", (577, 78), 104, 835, CREAM)
    letter(draw, "TOWN - AIRPORT", (578, 150), 39, 835, OCHRE)
    side.resize((1024, 256), Image.Resampling.LANCZOS).save(folder / "livery.png")

    roof = Image.new("RGB", (1024, 384), GREEN)
    draw = ImageDraw.Draw(roof)
    for y in (22, 362):
        draw.line((32, y, 991, y), fill=OCHRE, width=8)
    # Read from the boarding curb. Keep the wordmark ahead of the roof vents.
    letter(draw, "PRAIRIE TRANSFER", (652, 164), 118, 637, CREAM)
    letter(draw, "REGIONAL COACH", (652, 256), 54, 637, CREAM)
    roof.transpose(Image.Transpose.ROTATE_180).resize(
        (1024, 512), Image.Resampling.LANCZOS
    ).save(folder / "prairie-roof.png")

    display = Image.new("RGB", (512, 128), (20, 36, 35))
    letter(ImageDraw.Draw(display), "TOWN - AIRPORT", (256, 63), 63, 470, OCHRE)
    display.save(folder / "display.png")


def livery(model, suffix):
    model.name = f"airport182-regional-coach{suffix}"
    color_roles = {
        "Warm satin vehicle enamel": ("Ivory upper coach enamel", (.98, .97, .95)),
        "Desaturated steel-blue lower panels": ("Prairie teal side panels", (.79, .87, .78)),
        "Prairie Air ground transport identity": ("Prairie Transfer side lettering", (1., 1., 1.)),
        "Amber airport route display": ("Amber town-airport display", (1., 1., 1.)),
    }
    cream_material = None
    for index, material in enumerate(model.materials):
        appearance = color_roles.get(material["name"])
        if appearance is None:
            continue
        name, factor = appearance
        material["name"] = name
        material["pbrMetallicRoughness"]["baseColorFactor"] = [*factor, 1.]
        if name == "Ivory upper coach enamel":
            cream_material = index

    if suffix != "-roof":
        return
    assert cream_material is not None
    faces = model.faces[cream_material]
    crown = [index for index, face in enumerate(faces)
             if all(position[1] == 2.601 and normal[1] > .999 for position, normal, _, _ in face)]
    assert len(crown) == 1, "The original roof crown plane changed"
    roof_ink = model.material("Prairie Transfer roof paint", (1., 1., 1.), .57,
                              base="prairie-roof.png")
    model.faces[roof_ink].append(faces.pop(crown[0]))


def mesh(path):
    raw = path.read_bytes()
    length = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+length]), raw[28+length:]
    assert all("bufferView" in image and "uri" not in image for image in doc["images"])
    triangles = []
    for primitive in doc["meshes"][0]["primitives"]:
        attrs = primitive["attributes"]
        positions = stream(doc, payload, attrs["POSITION"], "<3f")
        normals = stream(doc, payload, attrs["NORMAL"], "<3f")
        indices = [index for (index,) in stream(doc, payload, primitive["indices"], "<H")]
        vertices = list(zip(positions, normals, strict=True))
        triangles.extend(tuple(vertices[i] for i in indices[k:k+3])
                         for k in range(0, len(indices), 3))
    return Counter(triangles), raw


def verify(path, source):
    original, source_raw = mesh(source)
    current, raw = mesh(path)
    assert current == original, f"Exported geometry moved in {path.name}"
    assert raw != source_raw, f"Missing livery in {path.name}"
    positions = [position for triangle in current for position, _ in triangle]
    axes = list(zip(*positions, strict=True))
    return {
        "bounds_min_m": [round(min(axis), 6) for axis in axes],
        "bounds_max_m": [round(max(axis), 6) for axis in axes],
        "position_normal_triangles_match": source.name,
        "triangles": sum(current.values()),
        "sha256": sha256(raw).hexdigest(),
    }


def configure_scene(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Transfer coach"
    doc["asset"]["extras"] = {"metersPerUnit": 1.}


def main():
    parser = ArgumentParser(description=__doc__)
    source_assets = ROOT / "assets/kits/models"
    parser.add_argument("--output", type=Path, default=source_assets)
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    receipt = {}
    with TemporaryDirectory(prefix="airport182-") as inputs:
        folder = Path(inputs)
        paint(folder)
        for build, suffix in PARTS:
            model = build(folder)
            source_path = source_assets / f"{model.name}.glb"
            livery(model, suffix)
            model.write(args.output, configure_scene=configure_scene)
            path = args.output / f"{model.name}.glb"
            receipt[path.name] = verify(path, source_path)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
