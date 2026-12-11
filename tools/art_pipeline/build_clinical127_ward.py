"""Build original upper-ward hardware with metre-scale, local -Z working faces."""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_focal_furniture import shell, slab
from build_gallery_fittings import rod
from build_parlor_seating import circle_part, rounded


def finish_maps(folder):
    for name, base, seed in [
        ("ivory", (208, 198, 174), 251),
        ("green", (85, 121, 111), 427),
        ("graphite", (57, 67, 66), 319),
        ("brushed", (168, 177, 171), 513),
        ("linen", (167, 188, 177), 743),
    ]:
        rng = Random(seed)
        image = Image.new("RGB", (256, 128))
        pixels = []
        for y in range(image.height):
            for x in range(image.width):
                tooth = rng.randrange(-4, 5) + 2 * sin(x / 17 + y / 21)
                if name == "brushed":
                    tooth += 5 * cos(y * 2.31 + 0.34 * sin(x / 39))
                elif name == "linen":
                    tooth += 4 * cos(x * 2.07) + 4 * sin(y * 2.41)
                pixels.append(tuple(round(level + tooth) for level in base))
        image.putdata(pixels)
        image.save(folder / f"{name}.jpg", quality=92, subsampling=0)

    image = Image.new("RGB", (400, 268), (24, 41, 39))
    draw = ImageDraw.Draw(image)
    draw.rectangle((10, 9, 389, 37), fill=(67, 97, 83))
    draw.text((21, 17), "WARD OBSERVATION", fill=(235, 239, 204))
    draw.text((276, 17), "STANDBY", fill=(238, 209, 133))
    for y in range(52, 241, 18):
        draw.line((15, y, 385, y), fill=(43, 64, 55))
    for x in range(19, 387, 18):
        draw.line((x, 48, x, 224), fill=(43, 64, 55))
    # Idle rows and a single dash indicate a resting screen with no patient data.
    for y, tone in [(89, (122, 194, 156)), (150, (116, 162, 182)), (211, (202, 174, 110))]:
        draw.line((27, y, 311, y), fill=tone, width=3)
        draw.line((340, y, 361, y), fill=tone, width=4)
    draw.text((23, 239), "READY FOR LEADS", fill=(172, 190, 175))
    image.save(folder / "standby.png")


def painted(model, name, roughness, metal=0.0):
    return model.material(name, (1, 1, 1), roughness, metal, base=f"{name}.jpg")


def panel(model, material, x, y, front, back, width, height, radius):
    """Recessed fasteners and softened corners read clearly on exposed wall hardware."""
    inset = 0.006
    shell(model, material, x, y, [
        (front, width - 2 * inset, height - 2 * inset, max(radius - inset, .002)),
        (front + inset, width, height, radius),
        (back, width, height, radius),
    ])


def outlet(model, plate, recess, insert, x, y, z):
    panel(model, plate, x, y, z, z + .012, .082, .079, .013)
    model.box(recess, (x, y - .001, z - .001), (.048, .050, .004))
    for offset in (-.012, .012):
        model.box(insert, (x + offset, y + .005, z - .004), (.006, .020, .003))
    model.box(insert, (x, y - .013, z - .004), (.009, .007, .003))


def headwall(folder, private):
    name = "private" if private else "open"
    model = Model(f"clinical127-headwall-{name}", folder)
    enamel = painted(model, "ivory" if private else "green", .61, .13)
    rail = painted(model, "graphite", .67, .22)
    steel = painted(model, "brushed", .44, .51)
    socket = model.material("Warm cream medical polymer", (.72, .71, .61), .47)
    dark = model.material("Recessed contacts", (.048, .059, .054), .75)
    accent = model.material("Patient call ochre", (.91, .48, .12), .54)
    lamp = model.material("Opal reading lens", (.93, .96, .76), .40)
    model.materials[lamp]["emissiveFactor"] = [0.20, 0.17, 0.09]
    tab = model.material("Cool teal medical terminal", (.15, .39, .36), .58)
    if private:
        # Split assembly on a slim vertical mounting strip.
        panel(model, steel, 0, .012, -.020, 0, .220, .552, .047)
        panel(model, enamel, 0, .181, -.084, -.011, .570, .155, .042)
        panel(model, enamel, 0, -.169, -.074, -.011, .542, .138, .039)
        panel(model, steel, 0, .134, -.095, -.056, .419, .057, .018)
        model.box(lamp, (0, .127, -.098), (.352, .024, .015))
        outlet(model, socket, rail, dark, -.145, -.167, -.083)
        outlet(model, socket, rail, dark, -.047, -.167, -.083)
    else:
        # Continuous extrusion for the repeatable open-ward head positions.
        panel(model, rail, 0, .015, -.046, 0, .720, .505, .027)
        panel(model, enamel, 0, .019, -.065, -.036, .678, .446, .025)
        panel(model, rail, 0, .144, -.091, -.056, .654, .118, .020)
        model.box(lamp, (0, .125, -.095), (.540, .037, .014))
        model.box(steel, (0, .090, -.071), (.641, .013, .032))
        model.box(rail, (0, -.124, -.067), (.605, .139, .017))
        outlet(model, socket, rail, dark, -.224, -.129, -.092)
        outlet(model, socket, rail, dark, -.126, -.129, -.092)
        panel(model, steel, -.006, -.129, -.087, -.068, .087, .078, .017)
        panel(model, tab, -.006, -.129, -.094, -.084, .049, .047, .012)
        model.box(dark, (-.006, -.129, -.097), (.017, .016, .005))
        for x in (-.318, .318):
            for y in (.224, -.183):
                model.box(steel, (x, y, -.068), (.017, .014, .006))

    y = -.169 if private else -.124
    panel(model, rail, .196 if private else .200, y, -.101, -.068, .120, .106, .023)
    call_x = .196 if private else .200
    panel(model, accent, call_x, y, -.109, -.093, .071, .059, .016)
    # Small inset icon remains legible as a warm spot at room-scale zoom.
    model.box(socket, (call_x, y, -.109), (.025, .009, .002))
    model.box(socket, (call_x, y, -.109), (.009, .025, .002))
    return model


def observation_stand(folder):
    model = Model("clinical127-observation-stand", folder)
    enamel = painted(model, "ivory", .53, .12)
    green = painted(model, "green", .61, .15)
    steel = painted(model, "brushed", .50, .59)
    graphite = painted(model, "graphite", .64, .13)
    rubber = model.material("Dark casters and bumper", (.041, .049, .044), .86)
    lever = model.material("Amber toe brakes", (.73, .42, .14), .58)
    key = model.material("White sealed membrane buttons", (.74, .80, .72), .48)
    screen = model.material("Idle observation display", (1, 1, 1), .45,
                            base="standby.png")
    model.materials[screen]["emissiveFactor"] = [.13, .13, .10]
    model.materials[screen]["emissiveTexture"] = (
        model.materials[screen]["pbrMetallicRoughness"]["baseColorTexture"]
    )
    slab(model, rubber, .094, .840, .614, .087, .044)
    slab(model, green, .155, .823, .600, .083, .069)
    for sx in (-1, 1):
        for sz in (-1, 1):
            x, z = sx * .315, sz * .218
            rod(model, rubber, (x - .022, .041, z), (x + .022, .041, z), .041, .041, 12)
            model.box(steel, (x, .058, z), (.068, .048, .041))
            model.box(lever, (x, .067, z - .041), (.051, .019, .047))
    model.box(graphite, (0, .438, .086), (.225, .610, .242))
    model.box(steel, (0, .438, .214), (.156, .576, .019))
    slab(model, graphite, .873, .816, .542, .056, .160)
    slab(model, green, .903, .819, .548, .060, .034)
    panel(model, enamel, 0, .792, -.285, -.251, .682, .113, .029)
    panel(model, graphite, 0, .794, -.296, -.280, .186, .031, .011)
    for x in (-.245, -.213, -.181):
        model.box(key, (x, .795, -.293), (.017, .018, .013))
    for x in (.175, .219, .263):
        model.box(graphite, (x, .796, -.294), (.022, .027, .015))
    # Monitor arm and separate lead dock leave a clear working edge at -Z.
    for a, b in [
        ((-.069, .889, .142), (-.069, 1.139, .142)),
        ((-.069, 1.139, .142), (-.069, 1.173, .030)),
    ]:
        rod(model, steel, a, b, .027, .027, 12)
    rounded(model, graphite, (-.069, 1.183, -.022), (.507, .340, .098), .024,
            tilt=.17)
    cx, y, z = -.069, 1.197, -.076
    w, h = .429, .265
    model.quad(screen, [
        (cx + w / 2, y - h / 2, z - .023),
        (cx - w / 2, y - h / 2, z - .023),
        (cx - w / 2, y + h / 2, z + .023),
        (cx + w / 2, y + h / 2, z + .023),
    ])
    model.box(graphite, (.300, .966, .064), (.136, .136, .155))
    model.box(enamel, (.300, 1.032, .064), (.137, .016, .156))
    for x in (.268, .301, .334):
        model.box(steel, (x, .974, -.016), (.024, .032, .021))
    for x, y in [(.255, .957), (.286, .931), (.334, .946)]:
        rod(model, graphite, (x, .973, -.022), (x + .015, y, -.080), .006, .006, 8)
    return model


def bedside_tray(folder):
    model = Model("clinical127-bedside-tray", folder)
    edge = model.material("Satin blue-green washable tray", (.105, .29, .28), .43)
    liner = model.material("Ivory tray recess", (.66, .72, .64), .57)
    ceramic = model.material("Milk-white water carafe", (.85, .88, .84), .25)
    lid = model.material("Muted blue lid and grip", (.20, .44, .51), .46)
    towel = painted(model, "linen", .87)
    slab(model, edge, .024, .354, .238, .033, .024)
    slab(model, liner, .030, .309, .193, .026, .009)
    for x in (-.164, .164):
        model.box(edge, (x, .031, 0), (.021, .020, .145))
    for z in (-.106, .106):
        model.box(edge, (0, .031, z), (.284, .020, .019))
    circle_part(model, ceramic, (-.092, .030, .012), [
        (0, .045, .045), (.014, .051, .051), (.090, .048, .048),
        (.126, .037, .037), (.135, .034, .034),
    ], 20)
    circle_part(model, lid, (-.092, .162, .012), [
        (0, .038, .038), (.009, .038, .038), (.012, .030, .030),
    ], 20)
    rounded(model, towel, (.065, .049, .020), (.147, .038, .144), .013)
    rounded(model, towel, (.064, .081, .027), (.142, .028, .127), .011)
    circle_part(model, liner, (-.018, .031, -.064), [
        (0, .023, .023), (.052, .029, .029), (.059, .027, .027),
    ], 16)
    circle_part(model, lid, (-.018, .089, -.064), [(0, .026, .026), (.004, .027, .027)], 16)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="ward-asset-maps-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        for model in (headwall(folder, True), headwall(folder, False),
                      observation_stand(folder), bedside_tray(folder)):
            model.write(output)


if __name__ == "__main__":
    main()
