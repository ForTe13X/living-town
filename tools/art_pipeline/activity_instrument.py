"""Walnut upright and its open shelves. Negative Z looks out toward the seated player."""

from build_court_props import Model
from build_parlor_seating import circle_part
from build_gallery_fittings import rod
from build_upper_rooms import image_front


def finishes(m):
    walnut = m.material(
        "Hand-polished, figured walnut",
        (0.56, 0.30, 0.20),
        0.37,
        base="quarter-cut.jpg",
    )
    case = m.material("Dark mahogany cabinet moulding", (0.24, 0.105, 0.067), 0.40)
    return walnut, case


def bordered(m, field, edge, x, y, z, width, height):
    m.box(field, (x, y, z), (width, height, 0.022))
    for side in (-1, 1):
        m.box(
            edge, (x + side * (width - 0.023) / 2, y, z - 0.01), (0.024, height, 0.032)
        )
        m.box(
            edge,
            (x, y + side * (height - 0.021) / 2, z - 0.01),
            (width - 0.02, 0.021, 0.032),
        )


def piano(folder):
    m = Model("home-activity-upright", folder)
    veneer, case = finishes(m)
    brass = m.material("Aged brass hinges and pedals", (0.61, 0.42, 0.16), 0.27, 0.68)
    felt = m.material("Ox-blood key felt", (0.35, 0.046, 0.041), 0.9)
    ebony = m.material("Ebony keytops", (0.027, 0.025, 0.023), 0.35)
    ivory = m.material("Warm key faces", (0.93, 0.87, 0.71), 0.32)
    paper = m.material(
        "Open practice score", (0.99, 0.97, 0.89), 0.82, base="practice.jpg"
    )
    # The bass lies on the pianist's left, local +X. Two real supporting squares
    # meet under the middle octave, but the keybed, fallboard and mouldings are continuous.
    m.box(case, (0, 0.095, 0.16), (1.77, 0.14, 0.46))
    m.box(veneer, (0, 0.603, 0.191), (1.76, 1.02, 0.425))
    for x in (-0.421, 0.421):
        bordered(m, veneer, case, x, 0.372, -0.030, 0.800, 0.422)
    m.box(veneer, (0, 1.107, 0.197), (1.80, 0.361, 0.424))
    for x in (-0.46, 0, 0.46):
        bordered(m, veneer, case, x, 1.121, -0.034, 0.415, 0.191)
    m.box(case, (0, 0.644, -0.122), (1.84, 0.119, 0.63))
    m.box(veneer, (0, 0.686, -0.158), (1.83, 0.042, 0.565))
    m.box(case, (0, 0.724, -0.149), (1.677, 0.052, 0.54))
    for side in (-1, 1):
        x = side * 0.854
        m.box(veneer, (x, 0.779, -0.104), (0.102, 0.175, 0.668))
        m.box(case, (x, 0.869, -0.096), (0.122, 0.024, 0.682))
        m.box(veneer, (x, 0.121, -0.132), (0.145, 0.109, 0.594))
        circle_part(
            m, brass, (x, 0.012, -0.355), [(0, 0.045, 0.042), (0.058, 0.045, 0.042)], 12
        )
        circle_part(
            m,
            case,
            (x, 0, -0.34),
            [
                (0.157, 0.071, 0.068),
                (0.193, 0.076, 0.071),
                (0.224, 0.042, 0.039),
                (0.295, 0.056, 0.053),
                (0.455, 0.035, 0.035),
                (0.529, 0.056, 0.055),
                (0.549, 0.065, 0.066),
                (0.597, 0.05, 0.05),
                (0.643, 0.058, 0.055),
            ],
            16,
        )
    m.box(case, (0, 1.287, 0.168), (1.85, 0.07, 0.510))
    m.box(veneer, (0, 1.330, 0.156), (1.90, 0.031, 0.547))
    m.box(brass, (0, 0.848, -0.110), (1.67, 0.014, 0.016))
    m.box(felt, (0, 0.758, -0.156), (1.648, 0.014, 0.068))
    gap = 1.588 / 52
    for k in range(52):
        x = 0.794 - gap * (k + 0.5)
        if not 23 <= k <= 30:
            m.box(ivory, (x, 0.743, -0.285), (gap - 0.0019, 0.025, 0.209))
        # A0 B0 C1 ... G7 A7 B7 C8. No black key after B or E.
        if k < 51 and k % 7 in (0, 2, 3, 5, 6):
            m.box(ebony, (x - gap * 0.5, 0.765, -0.237), (gap * 0.60, 0.038, 0.131))
    m.box(veneer, (0, 0.830, -0.103), (1.67, 0.114, 0.121))
    m.box(case, (0, 0.899, -0.137), (1.17, 0.044, 0.124))
    for u in (-0.192, 0.192):
        left, right = u - 0.192, u + 0.192
        # The binding sits a little forward of the outer corners.
        z0 = -0.170 if u < 0 else -0.138
        z1 = -0.138 if u < 0 else -0.170
        uv = (0, 0, 0.5, 1) if u > 0 else (0.5, 0, 1, 1)
        m.quad(
            paper,
            [
                (right, 0.924, z1 - 0.086),
                (left, 0.924, z0 - 0.086),
                (left, 1.192, z0),
                (right, 1.192, z1),
            ],
            uv,
        )
    # Uprights have an unfinished structural back. The radial board grain and rear
    # posts make this a recognizable instrument even when its keys face away.
    soundboard = m.material(
        "Honey spruce soundboard", (0.77, 0.55, 0.33), 0.68, base="quarter-cut.jpg"
    )
    m.box(soundboard, (0, 0.721, 0.424), (1.668, 1.001, 0.031))
    for x in (-0.783, -0.395, 0.0, 0.395, 0.783):
        m.box(veneer, (x, 0.733, 0.442), (0.081, 1.081, 0.071))
        for y in (0.246, 1.176):
            m.box(brass, (x, y, 0.480), (0.028, 0.022, 0.005))
    for y in (0.216, 1.218):
        m.box(case, (0, y, 0.451), (1.693, 0.073, 0.054))
    m.box(brass, (0, 0.876, -0.168), (0.182, 0.025, 0.007))
    for x in (-0.883, 0.883):
        m.box(case, (x, 0.549, 0.120), (0.027, 0.865, 0.372))
        m.box(veneer, (x * 1.009, 0.542, 0.121), (0.019, 0.782, 0.308))
    for x in (-0.097, -0.001, 0.095):
        m.box(brass, (x, 0.110, -0.122), (0.027, 0.041, 0.204))
        circle_part(
            m, brass, (x, 0.101, -0.216), [(0, 0.026, 0.046), (0.017, 0.026, 0.039)], 12
        )
    return m


def bookcase(folder):
    m = Model("home-activity-bookcase", folder)
    oak = m.material(
        "Honed oak open uprights", (0.77, 0.59, 0.42), 0.47, base="quarter-cut.jpg"
    )
    lip = m.material("Honey-stained front edges", (0.35, 0.18, 0.093), 0.48)
    z = 0.19
    w = 0.84
    for x in (-0.392, 0.392):
        for depth in (0.035, 0.363):
            m.box(oak, (x, 0.795, depth), (0.039, 1.53, 0.036))
    for i, y in enumerate((0.126, 0.491, 0.868, 1.237, 1.593)):
        m.box(oak, (0, y - 0.02, z), (w, 0.040, 0.38))
        m.box(lip, (0, y - 0.024, -0.004), (w + 0.008, 0.044, 0.019))
        if i in (0, 4):
            m.box(lip, (0, y - 0.068, 0.371), (w, 0.06, 0.025))
    # Shallow brass-bound score pockets take one end of two decks. The other end
    # stays clear for the real, removable books in the stock display.
    linen = m.material("Oxblood and flax portfolio linen", (0.55, 0.24, 0.17), 0.82)
    green = m.material("Oilcloth score jackets", (0.24, 0.45, 0.41), 0.78)
    ochre = m.material("Mustard buckram", (0.68, 0.48, 0.26), 0.84)
    card = m.material("Cream score cards", (0.85, 0.77, 0.56), 0.79)
    for base, side in ((0.126, 1), (0.868, -1)):
        for k in range(5):
            x = side * (0.072 + k * 0.059)
            height = 0.233 + (k * 7 % 5) * 0.016
            tone = (linen, green, ochre, green, linen)[k]
            depth = 0.191 + k % 3 * 0.013
            front = 0.018 + (k % 2) * 0.013
            m.box(
                tone,
                (x, base + height * 0.5, front + depth * 0.5),
                (0.053, height, depth),
            )
            m.box(
                card,
                (x, base + height - 0.002, front + depth * 0.5 + 0.008),
                (0.042, 0.005, depth - 0.024),
            )
            for fraction, width in ((0.20, 0.009), (0.63, 0.035), (0.83, 0.009)):
                m.box(
                    card,
                    (x, base + height * fraction, front - 0.003),
                    (0.042, width, 0.004),
                )
        m.box(lip, (side * 0.206, base + 0.021, 0.009), (0.344, 0.042, 0.014))
        m.box(oak, (side * 0.372, base + 0.089, 0.116), (0.018, 0.178, 0.217))
    return m


def shelf_ornament(folder, edition):
    m = Model("home-activity-shelf-keepsake-" + str(edition), folder)
    walnut, moulding = finishes(m)
    cream = m.material("Natural paper edging", (0.83, 0.76, 0.60), 0.80)
    brass = m.material("Brushed picture easel brass", (0.64, 0.46, 0.23), 0.38, 0.48)
    jade = m.material("Celadon glazed earthenware", (0.44, 0.58, 0.51), 0.28)
    oxblood = m.material("Burnt umber iron glaze", (0.41, 0.20, 0.14), 0.32)
    if edition == 0:
        # One still-life on top of the rack: a pear vase and the glazed foot of a bowl.
        for x, z, height, width, mat in (
            (0.176, 0.19, 0.276, 0.103, jade),
            (-0.139, 0.177, 0.09, 0.116, oxblood),
        ):
            profile = (
                (
                    (0, 0.48),
                    (0.06, 0.54),
                    (0.15, 0.64),
                    (0.25, 0.88),
                    (0.41, 1.0),
                    (0.63, 0.90),
                    (0.78, 0.51),
                    (0.91, 0.36),
                    (0.96, 0.45),
                    (1, 0.46),
                )
                if height > 0.1
                else (
                    (0, 0.42),
                    (0.17, 0.44),
                    (0.28, 0.63),
                    (0.64, 0.88),
                    (0.94, 1),
                    (1, 0.95),
                )
            )
            circle_part(
                m,
                mat,
                (x, 0, z),
                [(v * height, r * width, r * width) for v, r in profile],
                22,
            )
            radius = width * (0.34 if height > 0.1 else 0.85)
            circle_part(
                m,
                moulding,
                (x, height, z),
                [(0, radius, radius), (0.002, radius, radius)],
                22,
            )
            if height > 0.1:
                for by in (0.083, 0.094):
                    circle_part(
                        m,
                        oxblood,
                        (x, by, z),
                        [(0, 0.097, 0.097), (0.003, 0.097, 0.097)],
                        22,
                    )
    else:
        # The frame has a visible foot, rear strut, glazing rebate and matted original print.
        photo = m.material(
            "Small estuary watercolour", (0.93, 0.92, 0.85), 0.67, base="estuary.jpg"
        )
        x = 0.126
        m.box(walnut, (x, 0.138, 0.176), (0.301, 0.269, 0.023))
        m.box(cream, (x, 0.138, 0.161), (0.264, 0.234, 0.011))
        image_front(m, photo, x, 0.142, 0.153, 0.233, 0.184)
        m.box(brass, (x, 0.015, 0.204), (0.229, 0.028, 0.138))
        rod(m, brass, (x, 0.173, 0.194), (x, 0.021, 0.298), 0.009, 0.011)
        for k in range(2):
            circle_part(
                m,
                jade,
                (-0.183, 0.023 * k, 0.178),
                [(0, 0.083, 0.061), (0.011, 0.091, 0.066), (0.023, 0.083, 0.061)],
                16,
            )
    return m


def key(folder):
    # The middle eight white keys are separate nodes so sounding a note depresses
    # its real wooden lever. Remaining keys stay in the fixed instrument shell.
    m = Model("home-activity-piano-key", folder)
    ivory = m.material("Warm key faces", (0.93, 0.87, 0.71), 0.32)
    m.box(ivory, (0, 0, -0.1045), (1.588 / 52 - 0.0019, 0.025, 0.209))
    return m
