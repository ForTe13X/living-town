"""A short daybed with a wheeled platform and a scissor lift.

One cell by day, two in use. All three parts share the same centreline.
The runner travels along local +Z before the leaf rises to quilt height.
"""

from joinery import Drawing


def head():
    m = Drawing("daybed", 970, 998)
    # Maintain a clear bay below the sprung head section.
    for side in (-1, 1):
        x = side * 450
        for z, h in ((-442, 950), (445, 433)):
            m.box("leg", "stain", (x, h / 2, z), (61, h, 71), 8)
            m.box("sock", "brass", (x, 41, z), (65, 27, 75), 5)
            m.box("cap", "veneer", (x, h + 5, z), (67, 22, 77), 8)
        m.box("apron", "timber", (x, 383, 0), (57, 105, 891), 8)
        m.box("inlay", "band", (side * 478, 365, 0), (6, 11, 834), 2)
    m.box("headboard", "timber", (0, 659, -454), (887, 605, 78), 26)
    m.box("padded", "wool", (0, 748, -410), (802, 359, 72), 30)
    for x in range(-312, 313, 104):
        for y in (709, 855):
            m.tube("tuft", "brass", (x, y, -378), (x, y, -365), 10)
    m.reading_light(387, 870, -375)
    m.box("slats", "stain", (0, 378, 12), (890, 56, 942), 11)
    m.box("mattress", "ivory", (0, 474, 36), (840, 136, 900), 29)
    m.box("sheet", "linen", (0, 542, 34), (846, 34, 903), 14)
    m.box("pillow", "linen", (0, 637, -218), (619, 174, 318), 62, pitch=9)
    m.box("quilt", "wool", (0, 571, 260), (858, 62, 464), 22)
    m.box("fold", "bone", (0, 594, 70), (862, 73, 176), 30)
    for x in (-423, 423):
        m.box("piping", "band", (x, 565, 249), (14, 9, 431), 4)
    # Project two supports onto the finished incline. The exported pair
    # locates the pillow and its slope independently of the mattress.
    m.sleep_surface(0, 602, 405, -218)
    return m


def chassis():
    m = Drawing("bed_sled", 814, 946)
    for x in (-335, 335):
        for z in (-340, 340):
            m.turned(
                "wheel", "rubber", (x - 18, 35, z), [(0, 35), (36, 35)], 12, (1, 0, 0)
            )
            m.tube("axle", "brass", (x - 24, 35, z), (x + 24, 35, z), 12)
            m.box("fork", "steel", (x, 59, z), (51, 31, 38), 5)
        m.box("rail", "iron", (x, 83, 0), (96, 30, 850), 7)
    for z in (-402, 0, 402):
        m.box("tie", "iron", (0, 81, z), (655, 34, 47), 5)
    m.box("fascia", "timber", (0, 69, 414), (801, 114, 42), 9)
    for x in (-188, 188):
        for dx in (-63, 63):
            m.tube("pull_pin", "brass", (x + dx, 81, 431), (x + dx, 81, 457), 7)
        m.tube("pull", "brass", (x - 68, 81, 457), (x + 68, 81, 457), 8)
    m.pads.append(("lift", 0, 0, 15))
    return m


def leaf():
    m = Drawing("bed_leaf", 818, 950)
    m.box("base", "stain", (0, 18, 0), (787, 36, 931), 7)
    m.box("mattress", "linen", (0, 94, 0), (798, 116, 928), 27)
    m.box("quilt", "wool", (0, 161, 0), (810, 62, 944), 21)
    for z in (-193, -106, 300):
        m.box("stitch", "teal", (0, 191, z), (769, 8, 8), 2)
    m.box("runner", "band", (0, 192, 134), (813, 28, 195), 12)
    for z in (66, 202):
        m.box("binding", "bone", (0, 206, z), (787, 6, 14), 2)
    m.contact = ("sleep", 0, 192, -276, 0)
    return m


def linen_bridge():
    """Raise the two wardrobe decks above a bed which can open sideways.

    As with the signed wardrobe, the user stands on -Z. The rear cleats
    reach the wall and the original reading set stays on the 2020 mm top.
    All dimensions below are relative to the bottom of the suspended unit.
    """
    m = Drawing("linen_bridge", 890, 996)
    for y in (20, 186):
        m.box("deck", "veneer", (0, y - 10, 20), (828, 20, 488), 4)
        m.box("edge", "stain", (0, y - 10, -228), (818, 19, 10), 2)
        m.box("bead", "brass", (0, y - 6, -235), (788, 6, 6), 2)
        m.tray(y, 730, 235, 420, 130)
    for sign in (-1, 1):
        m.box("cheek", "timber", (sign * 415, 164, 19), (34, 328, 504), 7)
        m.box("badge", "band", (sign * 416, 171, -235), (20, 62, 6), 2)
        m.box("carrier", "stain", (sign * 315, 164, 370), (58, 328, 230), 6)
    m.box("back", "teal", (0, 165, 258), (800, 326, 24), 4)
    for y in (34, 296):
        m.box("cleat", "timber", (0, y, 479), (805, 54, 34), 5)
    m.box("crown", "timber", (0, 339, 25), (880, 22, 558), 5)
    m.box("cornice", "band", (0, 323, -239), (857, 13, 16), 4)
    return m


def trundle():
    return [head(), chassis(), leaf(), linen_bridge()]
