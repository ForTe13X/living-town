"""Mid-century twin writing bays, a desktop CRT, articulated metal lamp and pinboards."""

from build_bank_fittings import handle
from build_court_props import Model
from build_focal_furniture import shell
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from build_upper_rooms import image_front


DESK_TOP = 0.785


def materials(m):
    return (
        m.material(
            "Oiled brown writing top", (0.66, 0.51, 0.39), 0.43, base="quarter-cut.jpg"
        ),
        m.material("Olive-grey enamel pedestal", (0.27, 0.30, 0.267), 0.49, 0.17),
        m.material("Oxidised nickel fittings", (0.49, 0.50, 0.44), 0.31, 0.67),
    )


def desk(folder, task):
    m = Model("home-activity-desk-" + ("computer" if task else "lamp"), folder)
    wood, enamel, steel = materials(m)
    shadow = m.material("Drawer recess", (0.091, 0.10, 0.081), 0.8)
    m.box(wood, (0, DESK_TOP - 0.022, 0.058), (0.997, 0.044, 0.722))
    for x in (-0.44, 0.44):
        m.box(enamel, (x, 0.378, 0.350), (0.041, 0.723, 0.045))
        m.box(enamel, (x, 0.375, -0.238), (0.041, 0.724, 0.045))
        for z in (-0.238, 0.350):
            m.box(shadow, (x, 0.026, z), (0.046, 0.028, 0.049))
    m.box(enamel, (0, 0.542, 0.339), (0.916, 0.374, 0.046))
    if task:
        m.box(wood, (0, DESK_TOP - 0.018, -0.338), (0.909, 0.036, 0.145))
        m.box(enamel, (0, 0.669, 0.042), (0.908, 0.127, 0.534))
        m.box(wood, (0, 0.663, -0.239), (0.875, 0.092, 0.028))
        handle(m, steel, 0, 0.67, -0.255, 0.170, -1)
    else:
        m.box(shadow, (-0.214, 0.398, 0.057), (0.43, 0.617, 0.592))
        for i in range(3):
            y = 0.191 + i * 0.199
            m.box(enamel, (-0.214, y, 0.047), (0.422, 0.183, 0.601))
            handle(m, steel, -0.214, y + 0.04, -0.261, 0.151, -1)
    return m


def file(folder):
    m = Model("home-activity-file", folder)
    enamel = m.material("Grey-green filing enamel", (0.77, 0.76, 0.63), 0.47, 0.14)
    inset = m.material("Shadow between drawers", (0.16, 0.18, 0.15), 0.69)
    metal = m.material("Dull chromium pulls", (0.53, 0.58, 0.56), 0.3, 0.77)
    label = m.material("Manila filing card", (0.85, 0.76, 0.56), 0.84)
    m.box(inset, (0, 0.059, 0.063), (0.568, 0.107, 0.596))
    m.box(enamel, (0, 0.535, 0.063), (0.635, 0.923, 0.637))
    for y in (0.31, 0.735):
        # The upper drawer remains just ajar. The exposed file slot follows this front.
        dz = -0.126 if y > 0.6 else 0.0
        m.box(inset, (0, y, -0.265), (0.584, 0.402, 0.012))
        m.box(enamel, (0, y, -0.277 + dz), (0.560, 0.374, 0.020))
        handle(m, metal, 0, y + 0.065, -0.290 + dz, 0.182, -1)
        m.box(metal, (0, y + 0.004, -0.296 + dz), (0.14, 0.049, 0.013))
        m.box(label, (0, y + 0.004, -0.305 + dz), (0.131, 0.046, 0.007))
        m.box(inset, (-0.01, y + 0.004, -0.310 + dz), (0.078, 0.008, 0.006))
    m.box(inset, (0, 0.905, -0.323), (0.539, 0.018, 0.153))
    for x in (-0.275, 0.275):
        m.box(enamel, (x, 0.739, -0.321), (0.013, 0.368, 0.139))
    return m


def computer(folder):
    m = Model("home-activity-computer", folder)
    ivory = m.material("Warm ivory computer housing", (0.80, 0.78, 0.63), 0.51)
    light = m.material("Front moulding", (0.93, 0.88, 0.74), 0.48)
    dark = m.material("Rear vents and key bed", (0.16, 0.17, 0.145), 0.6)
    glass = m.material("Sleeping CRT glass", (0.044, 0.087, 0.081), 0.23, 0.18)
    grey = m.material("Keyboard caps", (0.58, 0.59, 0.52), 0.63)
    rubber = m.material("Graphite mouse lead", (0.08, 0.084, 0.076), 0.75)
    # Horizontal system case, floppy slot, recessed power switch and trapezoidal monitor bell.
    x = -0.085
    z = 0.091
    m.box(ivory, (x, 0.066, z), (0.525, 0.130, 0.406))
    m.box(light, (x, 0.070, -0.120), (0.511, 0.107, 0.027))
    m.box(dark, (x + 0.084, 0.079, -0.136), (0.179, 0.012, 0.006))
    m.box(grey, (x + 0.154, 0.059, -0.137), (0.033, 0.011, 0.008))
    m.box(dark, (x - 0.181, 0.072, -0.138), (0.042, 0.036, 0.009))
    m.box(ivory, (x, 0.155, z), (0.274, 0.057, 0.240))
    shell(
        m,
        ivory,
        x,
        0.378,
        [
            (-0.125, 0.484, 0.390, 0.029),
            (-0.110, 0.504, 0.406, 0.034),
            (0.027, 0.506, 0.407, 0.037),
            (0.163, 0.406, 0.334, 0.048),
            (0.290, 0.235, 0.197, 0.046),
        ],
    )
    shell(
        m,
        light,
        x,
        0.379,
        [(-0.142, 0.475, 0.370, 0.026), (-0.123, 0.488, 0.386, 0.031)],
    )
    shell(
        m,
        dark,
        x,
        0.392,
        [(-0.149, 0.384, 0.289, 0.022), (-0.141, 0.411, 0.310, 0.025)],
    )
    image_front(m, glass, x, 0.392, -0.151, 0.371, 0.272)
    for side in (-1, 1):
        for k in range(9):
            m.box(
                dark,
                (x + side * 0.254, 0.389, 0.024 - k * 0.014),
                (0.005, 0.083, 0.006),
            )
    for k in range(9):
        m.box(dark, (x - 0.072 + k * 0.020, 0.583, -0.015), (0.009, 0.005, 0.078))
    for n in range(3):
        m.box(grey, (x + 0.087 + n * 0.028, 0.217, -0.147), (0.016, 0.010, 0.009))
    m.box(dark, (-0.068, 0.021, -0.322), (0.55, 0.037, 0.125))
    m.box(ivory, (-0.068, 0.036, -0.325), (0.557, 0.022, 0.128))
    for row in range(4):
        for k in range(13 if row < 3 else 5):
            key_x = (
                -0.31 + k * 0.034 + (row % 2) * 0.010
                if row < 3
                else (-0.31, -0.265, -0.221, 0.061, 0.121)[k]
            )
            m.box(
                light,
                (key_x, 0.054 - row * 0.001, -0.282 - row * 0.025),
                (0.028, 0.015, 0.018),
            )
    m.box(light, (-0.084, 0.051, -0.356), (0.199, 0.015, 0.018))
    for i in range(3):
        for k in range(3):
            m.box(
                grey,
                (0.109 + i * 0.024, 0.054, -0.284 - k * 0.025),
                (0.018, 0.014, 0.018),
            )
    circle_part(
        m,
        ivory,
        (0.285, 0, -0.323),
        [(0, 0.034, 0.057), (0.021, 0.041, 0.059), (0.034, 0.028, 0.041)],
        14,
    )
    for a, b in [
        ((0.285, 0.014, -0.269), (0.315, 0.012, -0.181)),
        ((0.315, 0.012, -0.181), (0.289, 0.006, -0.038)),
        ((0.289, 0.006, -0.038), (0.149, 0.012, 0.029)),
    ]:
        rod(m, rubber, a, b, 0.003, 0.003, 6)
    return m


def screen(folder):
    m = Model("home-activity-screen", folder)
    mat = m.material(
        "Green phosphor document display",
        (0.83, 0.97, 0.89),
        0.37,
        base="word-processor.jpg",
    )
    m.materials[mat]["emissiveFactor"] = [0.048, 0.14, 0.102]
    image_front(m, mat, -0.085, 0.392, -0.152, 0.367, 0.268)
    return m


def lamp(folder):
    m = Model("home-activity-task-light", folder)
    coat = m.material("Blue enamel task-light", (0.14, 0.28, 0.36), 0.37, 0.36)
    arm = m.material("Chrome parallelogram", (0.42, 0.48, 0.48), 0.29, 0.73)
    glow = m.material("Warm shade liner", (0.98, 0.88, 0.64), 0.42)
    m.materials[glow]["emissiveFactor"] = [0.38, 0.24, 0.08]
    paper = m.material("Correspondence and notepad", (0.87, 0.84, 0.69), 0.84)
    rule = m.material("Pencil on paper", (0.34, 0.35, 0.32), 0.91)
    x = 0.221
    z = 0.219
    circle_part(
        m,
        coat,
        (x, 0, z),
        [(0, 0.112, 0.102), (0.015, 0.126, 0.109), (0.038, 0.091, 0.082)],
        18,
    )
    for lateral in (-0.013, 0.013):
        for a, b in [
            ((x + lateral, 0.03, z), (x + 0.046 + lateral, 0.241, z + 0.032)),
            (
                (x + 0.046 + lateral, 0.241, z + 0.032),
                (x - 0.086 + lateral, 0.409, z - 0.055),
            ),
        ]:
            rod(m, arm, a, b, 0.007, 0.009, 10)
    a = (x - 0.083, 0.410, z - 0.055)
    b = (x - 0.134, 0.294, z - 0.100)
    rod(m, coat, a, b, 0.034, 0.092, 20)
    rod(
        m,
        glow,
        (b[0], b[1] - 0.005, b[2]),
        (b[0] - 0.002, b[1] - 0.010, b[2] - 0.002),
        0.085,
        0.079,
        20,
    )
    # An exposed pad is kept away from the clear stocking strip along the front.
    for k in range(3):
        m.box(
            paper,
            (-0.190 + 0.011 * k, 0.006 + k * 0.007, 0.104 - 0.007 * k),
            (0.285, 0.007, 0.216),
        )
    for row in range(5):
        m.box(
            rule,
            (-0.191, 0.025, 0.061 + row * 0.024),
            (0.146 - (row % 3) * 0.027, 0.0018, 0.004),
        )
    rod(m, coat, (-0.052, 0.028, 0.021), (0.105, 0.030, 0.082), 0.008, 0.006, 9)
    return m


def pinboard(folder, side):
    m = Model("home-activity-board-" + str(side), folder)
    rail = m.material(
        "Oak bulletin frame", (0.52, 0.36, 0.21), 0.55, base="quarter-cut.jpg"
    )
    surface = m.material(
        "Pinned original desk notices",
        (0.95, 0.90, 0.77),
        0.86,
        base=f"pinboard-{side}.jpg",
    )
    m.box(rail, (0, 1.50, 0.427), (0.941, 0.613, 0.041))
    image_front(m, surface, 0, 1.50, 0.404, 0.902, 0.571)
    return m
