"""Sanitary ware, a washstand and kitchen equipment.

The room planner owns size and access. These drawings describe the
manufactured object inside its envelope, local +Z toward its user.
"""

from math import cos, sin, tau

from joinery import Drawing


def ceramic(m, label, finish, centre, sections, *, loop=False, squared=False):
    """Sweep oval bowls, returning inward from the rolled rim."""
    x, z = centre
    count = 48 if squared else 20
    angles = [tau * i / count for i in range(count)]

    def profile(v):
        # A fourth-order superellipse keeps the broad end of a bath open
        # for a turn. Small basins retain their circular profile.
        if squared:
            return (1 if v > 0 else -1) * abs(v) ** 0.5
        return v

    m.loft(
        label,
        finish,
        [
            [(x + w * profile(sin(a)), y, z - d * profile(cos(a))) for a in angles]
            for y, w, d in sections
        ],
        wrap=loop,
    )


def bottle(m, x, y, z, finish):
    m.turned(
        "flacon", finish, (x, y, z), [(0, 26), (6, 32), (105, 32), (123, 18), (135, 18)]
    )
    m.turned("band", "ivory", (x, y + 29, z), [(0, 33), (49, 33)])
    m.turned("cap", "iron", (x, y + 132, z), [(0, 20), (22, 20), (22, 10), (44, 10)])
    m.box("pump", "chrome", (x, y + 178, z + 12), (20, 12, 52), 3)


def closet():
    m = Drawing("closet", 580, 690)
    ceramic(
        m,
        "skirt",
        "bone",
        (0, 6),
        [
            (0, 148, 202),
            (18, 154, 210),
            (38, 139, 196),
            (119, 111, 169),
            (269, 144, 183),
            (321, 171, 200),
        ],
    )
    # A hollow inner bowl rather than a dark decal filling the seat.
    ceramic(
        m,
        "bowl",
        "porcelain",
        (0, 80),
        [
            (206, 88, 112),
            (270, 144, 185),
            (361, 198, 245),
            (396, 198, 245),
            (407, 188, 237),
            (407, 160, 206),
            (377, 149, 195),
            (344, 147, 190),
            (247, 65, 84),
        ],
    )
    ceramic(m, "trap", "teal", (0, 80), [(247, 64, 84), (265, 74, 94)])
    ceramic(
        m,
        "seat",
        "ivory",
        (0, 80),
        [
            (413, 182, 228),
            (420, 192, 238),
            (444, 189, 235),
            (450, 180, 226),
            (450, 124, 153),
            (444, 116, 145),
            (416, 116, 145),
        ],
        loop=True,
    )
    m.contact = ("sit", 0, 450, -108, 0)
    for x in (-106, 106):
        m.box("hinge", "steel", (x, 410, -101), (29, 30, 48), 6)
        m.turned("fixing", "chrome", (x, 417, -107), [(0, 12), (23, 12)], 8)
    m.box("waste", "bone", (0, 242, -204), (214, 370, 157), 36)
    m.box("cistern", "porcelain", (0, 597, -246), (418, 402, 176), 36)
    m.box("seal", "steel", (0, 787, -246), (410, 18, 170), 6)
    m.box("cover", "porcelain", (0, 810, -246), (434, 44, 188), 15)
    m.turned(
        "button", "chrome", (0, 831, -246), [(0, 36), (7, 36), (11, 29), (13, 29)], 16
    )
    m.turned("split", "steel", (9, 843, -246), [(0, 16), (3, 16)], 12)
    m.tube("angle_valve", "steel", (151, 128, -240), (151, 471, -240), 12)
    m.turned(
        "stopcock",
        "brass",
        (151, 225, -268),
        [(0, 26), (32, 26), (34, 17), (96, 17)],
        8,
        (0, 0, 1),
    )
    return m


def tap_set(m, cx=0):
    m.turned("strainer", "iron", (cx, 721, 53), [(0, 38), (6, 38), (9, 29)], 14)
    m.turned("plughole", "chrome", (cx, 730, 53), [(0, 18), (4, 18)], 10)
    for s in (-1, 1):
        x = cx + s * 121
        m.turned(
            "tap", "steel", (x, 702, -169), [(0, 37), (16, 37), (29, 19), (76, 19)]
        )
        m.box("key", "chrome", (x, 787, -169), (73, 19, 27), 7)
        m.turned(
            "index", "oxide" if s < 0 else "teal", (x, 795, -169), [(0, 12), (6, 12)]
        )
    m.turned("foot", "steel", (cx, 702, -169), [(0, 35), (17, 35), (21, 24), (56, 24)])
    m.tube("neck", "chrome", (cx, 736, -169), (cx, 1022, -169), 19, 12)
    m.tube("gooseneck", "chrome", (cx, 1002, -169), (cx, 1076, -113), 19, 12)
    m.tube("spout", "chrome", (cx, 1070, -126), (cx, 1070, 57), 19, 12)
    m.turned(
        "aerator", "steel", (cx, 1009, 48), [(0, 25), (21, 25), (21, 19), (70, 19)], 12
    )
    m.jets.append((cx, 920, 48, 6))


def basin():
    m = Drawing("basin", 850, 550)
    m.box("toe", "stain", (0, 57, -24), (680, 114, 370), 12)
    m.box("carcase", "timber", (0, 370, -24), (798, 556, 430), 13)
    for side in (-1, 1):
        m.box("door", "coat", (side * 190, 367, 199), (370, 517, 27), 9)
        m.box("field", "timber", (side * 190, 367, 214), (309, 455, 10), 4)
        m.turned(
            "pull",
            "brass",
            (side * 45, 504, 217),
            [(0, 10), (23, 10), (23, 21), (45, 21)],
            10,
            (0, 0, 1),
        )
    m.box("stone", "bone", (0, 672, -7), (844, 64, 518), 14)
    m.box("splash", "mint", (0, 768, -246), (845, 256, 42), 8)
    ceramic(
        m,
        "lavatory",
        "porcelain",
        (0, 53),
        [
            (697, 201, 125),
            (736, 261, 161),
            (835, 303, 185),
            (856, 302, 185),
            (861, 295, 179),
            (861, 277, 162),
            (826, 267, 155),
            (763, 228, 125),
            (726, 125, 69),
            (721, 66, 47),
        ],
    )
    tap_set(m)
    bottle(m, -352, 704, 89, "honey")
    m.box("dish", "teal", (354, 719, 112), (103, 30, 153), 12)
    m.box("soap", "ivory", (354, 743, 112), (76, 32, 104), 12)
    m.wall_mount()
    m.box("liner", "mint", (0, 1176, -246), (845, 560, 42), 8)
    m.box("frame", "stain", (0, 1476, -224), (731, 736, 65), 21)
    m.box("inlay", "brass", (0, 1476, -189), (692, 695, 12), 4)
    m.box("silver", "steel", (0, 1476, -180), (669, 671, 11), 4)
    m.box("diffuser", "frost", (0, 1851, -178), (581, 49, 135), 18)
    m.box("lamp", "chrome", (0, 1880, -178), (602, 26, 141), 8)
    return m


def rose(m, cx, mark, height, feed):
    m.contact = ("stand", cx, height, mark, 0)
    # Centre the rose above a person facing the open side of the tray.
    # A standing rinse puts the crown just forward of the ankle line.
    rose_z = mark + 89
    m.tube("elbow", "chrome", (cx, 2057, feed), (cx, 2057, rose_z + 13), 22, 12)
    m.turned(
        "head",
        "steel",
        (cx, 1980, rose_z),
        [(0, 136), (29, 136), (47, 84), (54, 32), (92, 25)],
        16,
    )
    m.turned("rose", "iron", (cx, 1975, rose_z), [(0, 122), (8, 122)], 16)
    for i in range(9):
        x = cx + round(88 * sin(i * tau / 9))
        z = rose_z + round(88 * cos(i * tau / 9))
        m.turned("nozzle", "chrome", (x, 1967, z), [(0, 9), (10, 9)], 6)
        m.jets.append((x, 1760, z, 3))


def shower_set(m, cx=0, mark=55):
    m.tube("feed", "chrome", (cx, 1060, -366), (cx, 2076, -366), 21, 12)
    rose(m, cx, mark, 94, -367)
    m.tube("mixer", "steel", (cx - 211, 1108, -335), (cx + 211, 1108, -335), 41, 12)
    for x in (-182, 182):
        m.turned(
            "hotcold",
            "chrome",
            (cx + x, 1108, -417),
            [(0, 41), (93, 41)],
            12,
            (0, 0, 1),
        )
        m.box(
            "lever",
            "teal" if x > 0 else "signal",
            (cx + x, 1136, -285),
            (23, 112, 41),
            8,
        )


def rain():
    m = Drawing("rain", 950, 950)
    m.box("pan", "porcelain", (0, 47, 0), (942, 94, 940), 21)
    for side in (-1, 1):
        m.box("kerb", "porcelain", (side * 445, 104, 0), (49, 39, 927), 11)
        m.box("jamb", "coat", (side * 431, 1120, -428), (51, 2092, 54), 10)
        m.box("return", "mint", (side * 439, 1096, -280), (31, 2010, 259), 12)
    m.box("liner", "porcelain", (0, 1110, -444), (927, 2100, 56), 18)
    # Long glazed courses, including a dark dado behind the mixer.
    for i in range(11):
        m.box(
            "tile",
            "teal" if i in (5, 6) else "mint",
            (0, 194 + i * 183, -412),
            (819, 177, 20),
            5,
        )
    m.box("drain", "steel", (0, 95, -263), (644, 7, 83), 2)
    for x in range(-273, 274, 39):
        m.box("slot", "iron", (x, 99, -263), (20, 5, 59), 1)
    m.box("header", "coat", (0, 2141, -423), (927, 63, 92), 12)
    shower_set(m)
    m.box("caddy", "chrome", (-318, 1302, -323), (181, 24, 176), 9)
    bottle(m, -350, 1314, -319, "teal")
    bottle(m, -279, 1314, -274, "honey")
    m.tube("rail", "brass", (303, 1046, -346), (303, 1649, -346), 18, 10)
    for y in (1080, 1620):
        m.tube("mount", "steel", (303, y, -404), (303, y, -337), 23)
    return m


def rinse_rail():
    """A wet floor and a braced shower arm over a two-cell service bay."""
    m = Drawing("rinse_rail", 920, 1992)
    # Front cell is the existing clear approach. The top of the inlaid
    # shower panel is just above the surrounding floor finish.
    m.box("panel", "mint", (0, 4, 500), (892, 8, 882), 3)
    for x in (-417, 417):
        m.box("border", "teal", (x, 8, 500), (22, 2, 836))
    m.box("grate", "steel", (0, 8, 138), (690, 2, 69))
    for x in range(-312, 313, 26):
        m.box("waste", "iron", (x, 9, 138), (12, 2, 47))
    # Keep the entire cantilever above the cabinet, mirror and light.
    m.box("chase", "coat", (0, 985, -973), (156, 1970, 40), 6)
    m.box("plate", "coat", (0, 2110, -959), (440, 310, 58), 12)
    m.box("inset", "teal", (0, 2110, -925), (409, 270, 21), 7)
    for x in (-159, 159):
        for y in (2010, 2210):
            m.turned("stud", "brass", (x, y, -920), [(0, 16), (19, 16)], 8, (0, 0, 1))
        m.tube("brace", "steel", (x, 2208, -916), (0, 2057, 190), 14)
    m.tube("collar", "brass", (0, 2057, 132), (0, 2057, 223), 34, 12)
    rose(m, 0, 500, 8, -931)
    return m


def compact_suite():
    """Two independent contacts on a shared 960 mm service wall."""
    m = closet()
    m.name = "compact_suite"
    m.width = 960
    for part in m.parts:
        part.points = [(x - 225, y, z) for x, y, z in part.points]
    use, x, y, z, facing = m.contact
    m.contact = (use, x - 225, y, z, facing)
    cx = 247
    m.box("toe", "stain", (cx, 58, -72), (337, 116, 446), 11)
    m.box("vanity", "timber", (cx, 370, -41), (417, 560, 556), 10)
    m.box("door", "coat", (cx, 370, 241), (397, 527, 29), 8)
    m.box("field", "timber", (cx, 370, 257), (330, 461, 13), 4)
    m.box("pull", "brass", (cx, 559, 273), (192, 21, 38), 6)
    m.box("stone", "bone", (cx, 672, -24), (452, 64, 614), 11)
    m.box("splash", "mint", (cx, 768, -311), (450, 256, 42), 9)
    ceramic(
        m,
        "bowl",
        "porcelain",
        (cx, 53),
        [
            (698, 122, 130),
            (824, 184, 185),
            (856, 187, 188),
            (863, 180, 181),
            (863, 162, 162),
            (836, 155, 155),
            (747, 112, 113),
            (721, 66, 66),
        ],
    )
    tap_set(m, cx)
    bottle(m, cx - 166, 704, -239, "honey")
    m.wall_mount()
    m.box("liner", "mint", (cx, 1168, -311), (450, 544, 42), 9)
    m.box("mirror", "stain", (cx, 1461, -282), (424, 724, 48), 19)
    m.box("inlay", "brass", (cx, 1461, -255), (392, 692, 14), 4)
    m.box("silver", "steel", (cx, 1461, -245), (378, 678, 11), 4)
    m.box("lamp", "chrome", (cx, 1846, -242), (422, 53, 147), 11)
    m.box("diffuser", "frost", (cx, 1816, -213), (392, 23, 86), 8)
    return m


def bath(hand):
    """A deep enamel bath. The fittings stand over the accessible end."""
    m = Drawing("bath_left" if hand == -1 else "bath_right", 1930, 950)
    m.box("foot", "stain", (0, 39, 28), (1390, 78, 489), 17)
    ceramic(
        m,
        "enamel",
        "porcelain",
        (0, 30),
        [
            (45, 858, 378),
            (93, 870, 389),
            (410, 936, 414),
            (431, 949, 429),
            (452, 949, 429),
            (463, 937, 417),
            (463, 906, 394),
            (438, 899, 391),
            (131, 857, 377),
            (94, 835, 365),
        ],
        squared=True,
    )
    # Keep the stopper clear of the whole pivot, including both heels.
    m.turned("drain", "steel", (-hand * 685, 93, 25), [(0, 35), (8, 35), (10, 24)], 12)
    m.turned("stopper", "iron", (-hand * 685, 103, 25), [(0, 16), (7, 16)], 10)
    m.box("liner", "bone", (0, 1084, -445), (1910, 2168, 54), 10)
    for i in range(10):
        for j in range(-2, 3):
            color = "teal" if i in (3, 4) else "mint"
            m.box("glaze", color, (j * 380, 551 + i * 165, -411), (374, 159, 20), 4)
    m.box("header", "coat", (0, 2147, -422), (1910, 61, 83), 11)
    shower_set(m, hand * 500, mark=30)
    m.tube("grab_rail", "brass", (-290, 832, -315), (290, 832, -315), 21, 12)
    for x in (-262, 262):
        m.tube("mount", "steel", (x, 832, -418), (x, 832, -314), 25)
    m.box("shelf", "coat", (-hand * 683, 1011, -322), (422, 33, 156), 8)
    for i, finish in enumerate(["teal", "ivory", "honey"]):
        bottle(m, -hand * 766 + hand * i * 97, 1027, -307, finish)
    return m


def cooker():
    m = Drawing("cooker", 890, 790)
    m.box("plinth", "iron", (0, 76, -27), (776, 152, 608), 17)
    m.box("insulation", "coat", (0, 481, -28), (864, 785, 693), 21)
    m.box("drawer", "stain", (0, 185, 320), (844, 178, 44), 11)
    m.box("edge", "chrome", (0, 245, 341), (528, 22, 15), 6)
    m.box("seal", "rubber", (0, 491, 322), (840, 420, 42), 17)
    m.box("door", "iron", (0, 490, 342), (819, 402, 23), 10)
    m.box("window", "screen", (0, 469, 356), (676, 244, 14), 6)
    for y in (391, 436):
        m.box("rack", "steel", (0, y, 364), (607, 6, 4))
    for x in (-322, 322):
        m.box("post", "brass", (x, 644, 365), (41, 36, 52), 9)
    m.tube("pull", "chrome", (-339, 644, 378), (339, 644, 378), 15)
    m.box("controls", "steel", (0, 779, 323), (849, 148, 56), 10)
    m.box("dial", "dark", (0, 778, 351), (159, 89, 14), 5)
    for x in (-361, -246, -130, 130, 246, 361):
        m.turned(
            "knob", "iron", (x, 778, 344), [(0, 39), (27, 39), (39, 32)], 12, (0, 0, 1)
        )
        m.box("line", "bone", (x, 796, 384), (7, 21, 3))
    m.box("enamel", "bone", (0, 874, -13), (883, 45, 738), 12)
    m.box("splash", "coat", (0, 963, -345), (873, 170, 49), 16)
    for x in (-207, 207):
        for z in (-172, 155):
            r = 126 if x * z > 0 else 108
            m.pads.append(("hob", x, z, 76))
            m.turned(
                "hob", "iron", (x, 891, z), [(0, r + 13), (12, r + 13), (24, r + 5)], 16
            )
            m.turned("plate", "dark", (x, 914, z), [(0, r), (6, r)], 16)
            m.turned(
                "ring",
                "steel",
                (x, 920, z),
                [(0, r - 16), (3, r - 16), (3, r - 23), (0, r - 23)],
                16,
                wrap=True,
            )
    return m


def icebox():
    m = Drawing("icebox", 750, 790)
    m.box("feet", "iron", (0, 62, -27), (661, 124, 594), 12)
    m.box("case", "ivory", (0, 956, -70), (733, 1759, 640), 34)
    m.box("grille", "dark", (0, 97, 233), (608, 94, 55), 11)
    for y in (69, 95, 121):
        m.box("vent", "steel", (0, y, 263), (583, 13, 12), 4)
    for y, h in [(509, 740), (1501, 641)]:
        m.box("strip", "iron", (0, y, 261), (687, h - 24, 33), 11)
        m.box("door", "coat", (0, y, 286), (729, h, 98), 39)
        m.box("badge", "band", (0, y + h / 2 - 98, 337), (144, 39, 12), 5)
    for y in (670, 1401):
        m.tube("pull", "chrome", (-266, y - 153, 375), (-266, y + 153, 375), 18, 10)
        for h in (y - 138, y + 138):
            m.tube("anchor", "steel", (-266, h, 332), (-266, h, 380), 24)
    m.box("note", "paper", (288, 1308, 338), (92, 127, 6), roll=-8)
    m.turned("magnet", "signal", (289, 1352, 341), [(0, 22), (14, 22)], 12, (0, 0, 1))
    for y in (1539, 1562, 1585):
        m.box("badge", "chrome", (222, y, 338), (123, 11, 12), 4)

    # A recessed service bay keeps the motion inside the outer pulls.
    for sign in (-1, 1):
        m.box("jamb", "coat", (sign * 282, 1030, 286), (154, 315, 98), 20)
        m.box("guide", "steel", (sign * 220, 1176, 345), (16, 622, 33), 6)
        m.box("stop", "dark", (sign * 220, 1486, 346), (19, 22, 37), 4)
    m.box("lining", "steel", (0, 1030, 253), (416, 297, 14), 5)
    m.box("ceiling", "ivory", (0, 1169, 291), (414, 28, 91), 6)
    m.box("deck", "bone", (0, 895, 290), (415, 28, 96), 5)
    m.tray(909, 360, 331, 66, 196)
    panel = m.runner((-104, 982), rise=288)
    panel.box("hatch", "coat", (0, 1036, 354), (420, 302, 22), 8)
    panel.box("trim", "brass", (0, 1138, 367), (359, 9, 6))
    panel.box("inset", "band", (85, 982, 366), (124, 57, 6), 2)
    for x in (-165, -43):
        panel.box("support", "steel", (x, 982, 371), (21, 25, 26), 5)
    panel.tube("pull", "chrome", (-169, 982, 382), (-39, 982, 382), 12, 12)
    return m


def equipment():
    return (
        closet(),
        basin(),
        rain(),
        cooker(),
        icebox(),
        compact_suite(),
        bath(-1),
        bath(1),
        rinse_rail(),
    )
