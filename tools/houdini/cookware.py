"""Small tools measured in the same millimetre frame as the furniture.

The base of a vessel is the contact point on a hob. The turner stands on
its blade, with its handle raised clear of the side of either vessel.
"""

from joinery import Drawing


def vessel(deep):
    m = Drawing("saucepan" if deep else "skillet", 264, 628)
    m.turned("sandwich_base", "steel", (0, 0, 0), [(0, 71), (4, 75), (10, 75)], 24)
    outline = (
        [
            (6, 74),
            (14, 94),
            (117, 94),
            (121, 97),
            (125, 97),
            (125, 89),
            (27, 89),
            (13, 75),
        ]
        if deep
        else [
            (6, 74),
            (9, 98),
            (23, 107),
            (47, 122),
            (53, 122),
            (53, 116),
            (25, 100),
            (13, 94),
        ]
    )
    m.turned("bowl", "steel" if deep else "ink", (0, 0, 0), outline, 24)
    m.pads.append(("food", 0, 0, 68))
    h = 91 if deep else 38
    start = 89 if deep else 107
    m.tube("neck", "steel", (0, h, start), (0, h + 22, 170), 14, 10)
    m.turned("ferrule", "brass", (0, h + 20, 159), [(0, 16), (26, 17)], 12, (0, 0, 1))
    m.box("grip", "stain", (0, h + 24, 241), (39, 34, 138), 9)
    for z in [189, 289]:
        m.turned("pin", "brass", (0, h + 40, z), [(0, 4), (3, 4)], 10)
    m.pads.append(("grip", 0, 237, 8))
    return m


def turner():
    m = Drawing("turner", 86, 376)
    for x in (-24, 0, 24):
        m.box("tine", "steel", (x, 3, 0), (14, 6, 75), 2)
    m.box("blade", "steel", (0, 3, 30), (68, 6, 20), 2)
    m.box("bead", "steel", (0, 3, -34), (63, 6, 10), 2)
    m.tube("stem", "steel", (0, 4, 30), (0, 183, 91), 7)
    m.tube("collar", "brass", (0, 168, 86), (0, 194, 96), 10)
    m.tube("stem", "stain", (0, 188, 92), (0, 224, 125), 12)
    m.box("grip", "stain", (0, 227, 143), (33, 30, 77), 7)
    m.pads.append(("grip", 0, 143, 7))
    return m


def spoon():
    """A shallow eating spoon. The bite and finger contacts are measured separately."""
    m = Drawing("spoon", 50, 352)
    m.turned(
        "bowl",
        "chrome",
        (0, 0, 0),
        [(0, 11), (4, 18), (10, 22), (11, 20), (6, 16), (4, 11)],
        16,
    )
    m.tube("neck", "chrome", (0, 7, 17), (0, 14, 46), 4)
    m.tube("stem", "chrome", (0, 14, 43), (0, 17, 91), 4)
    m.tube("ferrule", "brass", (0, 17, 84), (0, 17, 96), 7, 12)
    m.box("grip", "teal", (0, 17, 130), (22, 14, 83), 3)
    m.box("band", "brass", (0, 17, 151), (23, 15, 6), 2)
    m.pads.append(("bite", 0, 0, 9))
    m.pads.append(("grip", 0, 116, 6))
    return m


def cookware():
    return vessel(False), vessel(True), turner(), spoon()
