"""Counter stock for a narrow room. The two loads share a level stone slab.

The cold drawer, drinks station and two-ring hob can be ordered separately.
Only the appliances in the floor plan are installed on the finished counter.
"""

from joinery import Drawing

MODULE = (410, 620)


def chiller(m):
    # Leave a real cavity above the freezer. Guides and liner stay
    # attached to the case while the insulated bin and its deck move.
    m.box("freezer", "steel", (0, 336, -44), (909, 484, 620), 14)
    m.box("seal", "dark", (0, 351, 259), (887, 465, 42), 7)
    m.box("back", "steel", (0, 704, -324), (909, 284, 60), 11)
    for side in (-1, 1):
        m.box("side", "steel", (side * 435, 700, -55), (39, 288, 538), 9)
        m.box("rail", "iron", (side * 425, 677, -9), (26, 43, 464), 7)
    basket = m.runner((-128, 781), extension=286)
    basket.box("shelf", "bone", (0, 647, 31), (740, 24, 474), 6)
    for side in (-1, 1):
        basket.box("insulation", "ivory", (side * 370, 702, 30), (28, 148, 468), 10)
        basket.box("glide", "chrome", (side * 393, 677, 30), (32, 25, 468), 4)
    basket.box("rear", "ivory", (0, 716, -193), (734, 158, 26), 9)
    # Closed position, in the drawer's frame. Only the front portion
    # clears the worktop at full extension and admits a hand from above.
    m.tray(659, 420, 230, 80, 150)
    for piece, y, h, level in [(m, 351, 443, 510), (basket, 712, 232, 781)]:
        piece.box("insulation", "coat", (0, y, 293), (820, h, 58), 21)
        for x in (-303, 303):
            piece.tube("lug", "steel", (x, level, 313), (x, level, 350), 15)
        piece.tube("bale", "chrome", (-319, level, 348), (319, level, 348), 16, 10)
        piece.tube("pull", "ivory", (-214, level, 348), (214, level, 348), 20, 10)
    for a in (0, 60, 120):
        basket.box("frost", "mint", (-340, 665, 322), (14, 87, 8), 3, roll=a)
    basket.box("thermostat", "screen", (302, 662, 323), (151, 55, 12), 5)
    for x in (264, 296, 328):
        basket.box("cold", "glow", (x, 662, 330), (19, 24, 5))
    for y in (34, 59, 84):
        m.box("kick_vent", "dark", (0, y, 231), (740, 16, 11))


def cabinet(cold):
    m = Drawing("cold_drawer" if cold else "cupboard", 940, 740)
    m.box("plinth", "iron" if cold else "stain", (0, 58, -50), (845, 116, 560), 11)
    if cold:
        chiller(m)
    else:
        m.box("case", "timber", (0, 480, -44), (909, 772, 620), 15)
        m.box("shadow", "dark", (0, 479, 259), (887, 735, 42), 7)
        for sign in (-1, 1):
            x = 220 * sign
            m.box("panel", "timber", (x, 478, 286), (432, 716, 41), 10)
            m.box("field", "stain", (x, 473, 306), (340, 593, 16), 7)
            m.box("inlay", "veneer", (x, 473, 315), (312, 568, 18), 6)
            for side in (-1, 1):
                m.box("stile", "timber", (x + side * 181, 478, 313), (57, 681, 33), 7)
            m.tube("stud", "brass", (50 * sign, 703, 321), (50 * sign, 703, 350), 12)
            m.tube(
                "knob", "brass", (50 * sign, 703, 342), (50 * sign, 703, 367), 32, 12
            )
    m.box("lip", "band", (0, 852, 0), (927, 26, 713), 7)
    m.box("stone", "bone", (0, 883, 0), (940, 48, 740), 12)
    m.pads.extend([("cooktop", -222, 0, 140), ("refreshments", 222, 0, 140)])
    return m


def cooktop():
    m = Drawing("cooktop", *MODULE)
    m.box("skirt", "steel", (0, 20, 0), (409, 40, 619), 12)
    m.box("glass", "screen", (0, 42, 0), (404, 18, 612), 7)
    for z, radius in ((-152, 126), (118, 112)):
        m.pads.append(("hob", 0, z, 76))
        m.turned(
            "hob",
            "iron",
            (0, 50, z),
            [(0, radius + 6), (9, radius + 6), (15, radius)],
            20,
        )
        m.turned("plate", "dark", (0, 64, z), [(0, radius - 5), (6, radius - 5)], 20)
        m.turned(
            "trim",
            "chrome",
            (0, 69, z),
            [(0, radius - 12), (3, radius - 12), (3, radius - 22), (0, radius - 22)],
            20,
            wrap=True,
        )
    for x in (-145, 145):
        m.turned("dial", "brass", (x, 51, 252), [(0, 36), (14, 36), (22, 31)], 16)
        m.box("mark", "dark", (x, 73, 236), (9, 5, 26))
    m.box("setting", "signal", (0, 52, 260), (59, 6, 14))
    return m


def refreshments():
    m = Drawing("refreshments", *MODULE)
    # Two-slice toaster with open throats and a side lever.
    m.box("feet", "rubber", (0, 17, 174), (292, 34, 174), 11)
    m.box("enamel", "band", (0, 106, 174), (328, 166, 220), 29)
    m.box("cavity", "dark", (0, 191, 174), (283, 20, 175), 7)
    for x in (-135, 135):
        m.box("end", "chrome", (x, 198, 174), (37, 31, 195), 8)
    for z in (96, 174, 252):
        m.box("slot", "chrome", (0, 198, z), (256, 31, 34), 7)
    m.box("rail", "dark", (165, 112, 174), (10, 111, 32))
    m.box("lever", "stain", (179, 134, 174), (50, 22, 61), 8)
    m.turned(
        "dial", "coat", (-89, 93, 281), [(0, 32), (19, 32), (25, 25)], 12, (0, 0, 1)
    )
    m.box("mark", "ivory", (-89, 94, 305), (8, 30, 4))
    m.box("light", "signal", (71, 91, 285), (44, 17, 6))
    # Drip tray, standing pot and raised brewer behind the toaster.
    m.box("base", "dark", (0, 24, -147), (372, 48, 307), 14)
    m.box("tower", "coat", (0, 259, -263), (342, 471, 91), 28)
    m.box("sump", "steel", (20, 54, -106), (250, 22, 198), 8)
    m.turned(
        "jug",
        "ivory",
        (20, 65, -113),
        [(0, 69), (20, 84), (131, 76), (156, 59), (175, 63)],
        16,
    )
    m.turned("lid", "iron", (20, 237, -113), [(0, 70), (17, 70), (29, 27)], 16)
    m.tube("grip", "stain", (-122, 110, -110), (-122, 212, -110), 16)
    for y in (110, 212):
        m.tube("loop", "stain", (-122, y, -110), (-25, y, -110), 13)
    m.box("brewer", "coat", (0, 409, -153), (372, 198, 303), 23)
    m.turned("spout", "chrome", (20, 278, -113), [(0, 18), (31, 25), (47, 66)], 12)
    # A clock radio occupies the dry fascia, behind a brass perforated grille.
    m.box("fascia", "dark", (0, 409, -4), (320, 139, 16), 6)
    m.box("scale", "mint", (45, 441, 4), (173, 33, 7))
    m.box("needle", "signal", (7, 441, 9), (8, 35, 4))
    for x in (-128, -107, -86, -65):
        m.box("grille", "brass", (x, 410, 6), (9, 101, 8))
    for x in (1, 98):
        m.turned("tuner", "ivory", (x, 382, 2), [(0, 28), (21, 28)], 12, (0, 0, 1))
    m.box("cap", "band", (0, 505, -155), (332, 27, 269), 11)
    return m


def kitchen():
    return cabinet(False), cabinet(True), cooktop(), refreshments()
