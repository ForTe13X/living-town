"""Joinery families for the town storey fitter.

The nominal widths and depths follow FixturePlacement. The workshops
receive no parcel, world coordinate, building id, showcase or save data.
"""

from bedroll import bedroll
from breakfast import kitchen
from cookware import cookware
from handling import intake, packing
from household import equipment as household
from joinery import Drawing
from machines import equipment
from trundle import trundle


def shelf(mode):
    """Six columns per row, with space for three packs deep in stores."""
    bulk = mode == "pallet"
    pharmacy = mode == "dispensary"
    m = Drawing(mode, 1140, 470)
    finish = "iron" if bulk else "bone" if pharmacy else "timber"
    trim = "signal" if bulk else "teal" if pharmacy else "coat"
    row_heights = [100, 520, 940, 1360] if bulk else [160, 460, 760, 1060, 1360]
    if not bulk:
        m.box("recessed plinth", "dark", (0, 57, 0), (1060, 114, 360))
        m.box(
            "backboard",
            "mint" if pharmacy else "stain",
            (0, 847, -210),
            (1070, 1470, 28),
        )
    for s in (-1, 1):
        x = 539 * s
        if bulk:
            for z in (-204, 204):
                m.box("upright", finish, (x, 850, z), (43, 1700, 39), 4)
                m.box("foot", "dark", (x, 15, z), (60, 30, 58))
            for i in range(3):
                z = (-1) ** i * 195
                m.tube(
                    "racking brace",
                    "steel",
                    (x, 96 + i * 505, z),
                    (x, 600 + i * 505, -z),
                    12,
                    6,
                )
        else:
            m.box("end cheek", finish, (x, 850, 0), (48, 1540, 448), 8)
            m.box("edge band", trim, (x, 843, 221), (42, 1510, 16))
            m.box("toe", "dark", (x, 40, 0), (44, 80, 380))
    for h in row_heights:
        m.box("shelf", finish, (0, h - 18, 0), (1040, 36, 420), 4)
        m.box("label strip", trim, (0, h - 21, 216), (1034, 32, 18))
        for x in (-412, -239, -66, 107, 280, 453):
            m.box("price insert", "ivory", (x, h - 21, 227), (77, 19, 5))
        clearance = 378 if bulk else (240 if h == row_heights[-1] else 251)
        m.tray(h, 996, 184, 360, clearance)
    if not bulk:
        m.box("fascia", trim, (0, 1659, 0), (1120, 112, 446), 12)
        m.box("inlay", "ivory", (0, 1626, 223), (1094, 9, 5))
        if pharmacy:
            for w, h in ((66, 20), (20, 66)):
                m.box("dispensary cross", "porcelain", (0, 1667, 226), (w, h, 7))
        else:
            for x in (-54, 0, 54):
                m.box("lozenge", "honey", (x, 1665, 226), (32, 32, 6), roll=45)
    return m


def drawers(m, x, y, z, width, rows, finish, height=153):
    for i in range(rows):
        h = y + i * height
        m.box("drawer front", finish, (x, h, z), (width, height - 8, 26), 5)
        m.box(
            "pull",
            "chrome",
            (x, h + height * 0.12, z + 29),
            (min(width * 0.6, 180), 16, 35),
            4,
        )


def display(m, x, y, z, medical=False):
    m.box("screen shoe", "iron", (x, y + 14, z), (260, 28, 153), 6)
    m.tube("monitor stand", "steel", (x, y + 20, z), (x, y + 211, z), 28)
    m.box(
        "monitor",
        "bone" if medical else "dark",
        (x, y + 251, z),
        (395, 248, 49),
        12,
        pitch=-9,
    )
    m.box("panel", "screen", (x, y + 252, z + 25), (358, 209, 7), pitch=-9)
    for i, length in enumerate((198, 122, 156)):
        m.box(
            "readout",
            "glow" if medical else "honey",
            (x - 144 + length / 2, y + 295 - i * 38, z + 25 + i * 6),
            (length, 11, 6),
            pitch=-9,
        )
    m.box(
        "keyboard",
        "steel" if medical else "iron",
        (x, y + 18, z + 221),
        (339, 30, 127),
        5,
    )


def counter(mode):
    medical = mode == "nurse"
    checkout = mode == "checkout"
    concierge = mode == "reception"
    m = Drawing(mode, 1270, 700)
    cabinet = "bone" if medical else "coat" if checkout else "stain"
    top = "porcelain" if medical else "steel" if checkout else "veneer"
    m.box("kickboard", "dark", (0, 43, 0), (1146, 86, 492))
    m.box("case", cabinet, (0, 458, 0), (1192, 750, 555), 12)
    m.box("worktop", top, (0, 866, 0), (1250, 72, 655), 12)
    for s in (-1, 1):
        m.box(
            "stile",
            "teal" if medical else "brass",
            (s * 554, 465, 283),
            (27, 716, 28),
            4,
        )
    if concierge:
        for x in range(-480, 481, 80):
            m.box("flute", "timber", (x, 460, 283), (53, 655, 32), 6)
        m.box("hotel brass", "brass", (0, 465, 309), (330, 169, 25), 8)
        m.box("enamel field", "coat", (0, 465, 324), (303, 146, 10))
        for x in (-70, 0, 70):
            m.box("lozenge", "ivory", (x, 466, 332), (49, 49, 8), roll=45)
        m.turned("bell foot", "dark", (374, 902, 119), [(0, 79), (18, 78), (28, 55)])
        m.turned(
            "brass bell",
            "brass",
            (374, 930, 119),
            [
                (0, 66),
                (20, 65),
                (49, 53),
                (67, 25),
                (68, 13),
                (99, 12),
                (103, 25),
                (111, 25),
            ],
        )
        m.box("register cover", "leather", (-63, 915, 123), (362, 26, 242), 6)
        for s in (-1, 1):
            m.box(
                "register",
                "paper",
                (-63 + s * 84, 938, 123),
                (162, 24, 223),
                4,
                roll=s * 4,
            )
        m.turned(
            "lamp foot",
            "brass",
            (-445, 902, -68),
            [(0, 88), (20, 78), (32, 28), (55, 14), (364, 14)],
        )
        m.turned(
            "lampshade",
            "frost",
            (-445, 1181, -68),
            [(0, 143), (8, 143), (188, 92), (200, 90)],
            16,
        )
    elif checkout:
        m.box("ribbed fascia", "dark", (0, 477, 280), (920, 442, 14))
        for y in (320, 390, 460, 530, 600):
            m.box("rib", "iron", (0, y, 294), (856, 19, 14))
        m.box("weighing pad", "dark", (244, 918, 31), (492, 30, 422), 6)
        m.box("scanner", "screen", (244, 937, 31), (308, 12, 316))
        m.box("scan line", "signal", (244, 944, 31), (264, 4, 11))
        display(m, -295, 902, -104)
    else:
        drawers(m, -265, 213, 283, 456, 4, cabinet, 166)
        m.box("door", cabinet, (263, 462, 283), (488, 667, 22), 5)
        m.box("handle", "steel", (103, 544, 312), (28, 174, 31), 5)
        display(m, -225, 902, -100, medical)
        if medical:
            for i in range(4):
                x = 135 + i * 98
                m.turned(
                    "supply pot",
                    "teal" if i % 2 else "mint",
                    (x, 902, -119),
                    [(0, 42), (125, 42), (136, 34)],
                )
                m.turned("lid", "porcelain", (x, 1038, -119), [(0, 37), (18, 38)])
            m.box("instrument tray", "steel", (319, 919, 127), (361, 34, 198), 8)
            for x in (205, 288, 371, 454):
                m.tube("instrument", "chrome", (x, 944, 62), (x - 25, 944, 198), 9)
        else:
            m.box("in tray", "timber", (330, 938, 0), (292, 72, 384), 5)
            m.box("papers", "paper", (326, 985, 18), (253, 26, 328), 4, yaw=4)
    return m


def bench(mode):
    prep = mode == "prep"
    m = Drawing(mode, 1270, 700)
    for x in (-532, 532):
        for z in (-259, 259):
            m.box("pad", "rubber", (x, 13, z), (94, 26, 91), 4)
            m.box("post", "steel" if prep else "iron", (x, 421, z), (64, 817, 64), 4)
    m.box("shelf", "steel" if prep else "iron", (0, 171, 0), (1082, 44, 512), 4)
    m.box("top", "steel" if prep else "timber", (0, 854, 0), (1254, 78, 680), 8)
    if prep:
        m.box("upstand", "steel", (0, 997, -308), (1248, 227, 49), 6)
        m.box("maple board", "veneer", (-270, 916, 37), (493, 46, 399), 10)
        m.box("blade", "chrome", (-279, 948, 64), (234, 14, 77), 4, yaw=16)
        m.box("handle", "dark", (-94, 951, 11), (161, 30, 42), 7, yaw=16)
        for x in (87, 273, 459):
            m.turned(
                "crock", "porcelain", (x, 893, -163), [(0, 63), (128, 80), (140, 79)]
            )
            m.turned("cork", "stain", (x, 1033, -163), [(0, 82), (20, 81)])
        m.turned(
            "bowl",
            "bone",
            (258, 893, 118),
            [(0, 86), (37, 144), (112, 180), (118, 172), (45, 135), (18, 80)],
        )
        for i in range(4):
            m.turned(
                "platter",
                "porcelain",
                (147, 193 + i * 23, 10),
                [(0, 119), (17, 159), (25, 160)],
            )
    else:
        m.box("tool chest", "oxide", (-279, 503, 0), (464, 616, 455), 8)
        drawers(m, -279, 280, 230, 433, 4, "signal", 142)
        m.box("vice bed", "dark", (-358, 920, 190), (270, 53, 232), 7)
        m.box("vice", "coat", (-357, 998, 157), (212, 119, 165), 9)
        for z in (52, 258):
            m.box("vice jaw", "steel", (-357, 1054, z), (217, 72, 54), 6)
        m.tube("spindle", "chrome", (-357, 989, 103), (-357, 989, 318), 18, 10)
        m.tube("tommy bar", "iron", (-421, 904, 318), (-275, 1094, 318), 11)
        m.box("machine base", "teal", (270, 936, -6), (389, 86, 487), 12)
        m.tube("column", "steel", (285, 975, -158), (285, 1515, -158), 43, 12)
        m.box("press head", "teal", (281, 1476, 9), (268, 231, 442), 24)
        m.box("belt housing", "iron", (281, 1607, 9), (266, 56, 451), 12)
        m.turned(
            "chuck",
            "dark",
            (294, 1170, 145),
            [(0, 19), (55, 23), (69, 56), (177, 69), (203, 49)],
        )
        m.tube("lever", "steel", (411, 1457, 66), (537, 1312, 241), 13)
        m.turned(
            "grip", "signal", (537, 1274, 241), [(0, 16), (8, 32), (54, 32), (65, 18)]
        )
        m.tube("drill", "chrome", (294, 1026, 145), (294, 1178, 145), 11)
    return m


def hospital():
    m = Drawing("trolley", 1060, 1940)
    for x in (-374, 374):
        for z in (-730, 730):
            m.tube("tyre", "rubber", (x - 42, 68, z), (x + 42, 68, z), 68, 12)
            m.tube("hub", "steel", (x - 47, 68, z), (x + 47, 68, z), 39)
            m.tube("kingpin", "chrome", (x, 110, z), (x, 195, z), 27)
    m.box("undercarriage", "teal", (0, 197, 0), (853, 74, 1586), 15)
    for x in (-316, 316):
        for k in (-1, 1):
            m.tube("scissor lift", "steel", (x, 222, 409 * k), (x, 442, -409 * k), 27)
    m.box("frame", "steel", (0, 446, 0), (970, 72, 1786), 15)
    m.box("cushion", "porcelain", (0, 566, 0), (897, 180, 1764), 38)
    m.box("coverlet", "mint", (0, 663, 246), (921, 81, 1237), 32)
    m.box("fold", "teal", (0, 703, -257), (924, 62, 182), 18)
    m.sleep_surface(0, 704, 24, -599)
    m.box("pillow", "linen", (0, 731, -599), (623, 174, 361), 59, pitch=8)
    for s in (-1, 1):
        x = 479 * s
        for z in (-595, 148):
            m.tube("stanchion", "chrome", (x, 447, z), (x, 820, z), 15)
        for y in (731, 824):
            m.tube(
                "safety rail",
                "teal" if y == 824 else "chrome",
                (x, y, -614),
                (x, y, 170),
                21,
            )
        z = 916 * s
        m.box("end", "bone", (0, 680, z), (963, 470, 62), 24)
        m.box("grab rail", "teal", (0, 897, z), (941, 67, 86), 18)
    m.box("patient file", "navy", (41, 688, 954), (304, 257, 19), 6)
    m.box("chart", "paper", (41, 688, 965), (252, 228, 3))
    m.tube("stand", "chrome", (-477, 416, -804), (-477, 2076, -804), 15)
    m.tube("hook", "chrome", (-477, 2055, -804), (-264, 2055, -804), 13)
    m.box("drip", "mint", (-301, 1913, -804), (120, 287, 66), 26)
    m.box("dose", "bone", (-301, 1949, -765), (112, 109, 17), 5)
    m.tube("line", "steel", (-301, 1791, -804), (-426, 863, -691), 5)
    return m


def sleeping(single):
    width = 938 if single else 1218
    x = 0 if single else -200
    m = Drawing("single" if single else "double", 990 if single else 1700, 1900)
    for side in (-1, 1):
        for z in (-722, 722):
            m.box(
                "foot", "stain", (x + side * (width / 2 - 83), 86, z), (95, 172, 95), 6
            )
    m.box("rail", "timber", (x, 230, 0), (width + 38, 188, 1825), 12)
    m.box("headboard", "stain", (x, 578, -890), (width + 36, 883, 83), 18)
    m.box("padded panel", "wool", (x, 722, -827), (width - 60, 486, 87), 27)
    for i in range(7):
        m.turned(
            "tuft",
            "brass",
            (x + (i - 3) * (width - 195) / 6, 839, -784),
            [(0, 13), (12, 11)],
            8,
            (0, 0, 1),
        )
    m.box("mattress", "linen", (x, 417, 32), (width - 28, 207, 1700), 38)
    m.box("duvet", "wool", (x, 539, 297), (width, 138, 1224), 39)
    m.sleep_surface(x if single else x + 235, 608, 76, -547)
    m.box("turnback", "linen", (x, 594, -201), (width + 8, 91, 205), 31)
    m.box("runner", "band", (x, 606, 570), (width + 17, 49, 261), 14)
    for z in (465, 672):
        m.box("piping", "ivory", (x, 632, z), (width - 20, 7, 18))
    for px in [0] if single else [-281, 281]:
        m.box("pillow", "linen", (x + px, 625, -547), (534, 188, 391), 58, pitch=10)
    if single:
        m.reading_light(387, 909, -781)
    else:
        m.box("bedside", "timber", (629, 293, -600), (377, 586, 449), 13)
        drawers(m, 629, 178, -364, 328, 2, "stain", 210)
        m.turned(
            "reading lamp",
            "brass",
            (629, 586, -624),
            [(0, 94), (20, 94), (55, 25), (262, 15)],
        )
        m.turned(
            "shade",
            "opal",
            (629, 814, -624),
            [(0, 148), (11, 148), (188, 102), (196, 99)],
            16,
        )
    return m


def chair(mode):
    lounge = mode == "club"
    cinema = mode == "cinema"
    m = Drawing(mode, 1030 if lounge else 660, 1230 if lounge else 600)
    cloth = "wool" if lounge or cinema else "mint"
    if lounge:
        m.turned(
            "base", "stain", (0, 0, -91), [(0, 358), (61, 355), (101, 143), (242, 117)]
        )
        m.box("club seat", "wool", (0, 291, -93), (940, 213, 843), 76)
        m.box("cushion", "wool", (0, 423, -52), (701, 183, 661), 63)
        m.contact = ("sit", 0, 515, 76, 0)
        m.box("welt", "band", (0, 441, -48), (706, 24, 662), 9)
        m.box("club back", "wool", (0, 684, -410), (900, 728, 214), 82, pitch=-9)
        m.box("head rest", "wool", (0, 843, -316), (660, 317, 139), 57, pitch=-9)
        for x in (-411, 411):
            m.box("wing", "wool", (x, 501, -87), (173, 391, 781), 67)
            m.box("arm cap", "stain", (x, 695, -104), (164, 64, 657), 22)
        m.box(
            "back pillow",
            "band",
            (93, 633, -168),
            (348, 306, 131),
            43,
            roll=-12,
            pitch=-9,
        )
        return m
    for side in (-1, 1):
        x = 272 * side
        m.box("shoe", "dark", (x, 23, 0), (92, 46, 454), 8)
        m.box("cheek", "iron", (x, 270, -37), (67, 509, 151), 9)
        m.box("arm", "stain" if cinema else "chrome", (x, 600, -10), (93, 71, 466), 19)
        m.box("support", "dark", (x, 413, -170), (55, 445, 67), 8)
        if cinema:
            m.turned(
                "holder", "dark", (x, 641, 149), [(0, 44), (21, 46), (21, 37), (8, 34)]
            )
    m.box("chair", "dark", (0, 393, 26), (505, 79, 483), 18)
    m.box("upholstery", cloth, (0, 459, 37), (478, 105, 453), 31)
    m.contact = ("sit", 0, 512, 8, 0)
    m.box("back", cloth, (0, 741, -201), (506, 601, 99), 34, pitch=-7)
    if cinema:
        m.box("headrest", "oxide", (0, 933, -160), (488, 182, 85), 30, pitch=-7)
        m.box("number", "brass", (0, 902, -283), (105, 61, 12), 4, pitch=-7)
    return m


def bookcase():
    m = Drawing("archive", 1160, 410)
    m.box("base", "stain", (0, 62, 0), (1142, 124, 390), 12)
    m.box("cornice", "timber", (0, 1861, 0), (1156, 69, 404), 12)
    m.box("fillet", "brass", (0, 1819, 0), (1121, 19, 379), 4)
    m.box("back", "stain", (0, 957, -168), (1112, 1712, 28))
    for x in (-531, 531):
        m.box("stile", "timber", (x, 975, 0), (54, 1725, 362), 7)
    for i, y in enumerate((128, 465, 802, 1139, 1476)):
        m.box("shelf", "timber", (0, y, 4), (1043, 31, 341), 4)
        # Bound volumes are permanent library furniture. They never
        # advertise a sale or represent a trader's inventory.
        x = -469
        for j in range(13):
            index = (i * 13 + j) * 17 + i
            height = 175 + index * 13 % 121
            width = 44 + index * 9 % 42
            cover = ("spruce", "oxide", "band", "navy", "stain", "coat", "leather")[
                index % 7
            ]
            x += width * 0.5
            if x + width * 0.5 > 486:
                break
            m.box(
                "binding",
                cover,
                (x, y + 16 + height * 0.5, -8),
                (width - 4, height, 230),
            )
            m.box("pages", "paper", (x, y + 16 + height, -8), (width - 15, 4, 199))
            m.box("gilt", "brass", (x, y + height - 35, 108), (width - 12, 12, 4))
            x += width * 0.5
    return m


def cabinet():
    m = Drawing("arcade", 700, 810)
    m.box("kick", "rubber", (0, 48, -36), (626, 96, 584))
    m.box("pedestal", "navy", (0, 432, -36), (657, 715, 604), 15)
    m.box("coin slot", "dark", (0, 503, 279), (154, 201, 28), 7)
    m.box("return", "signal", (0, 525, 299), (69, 29, 19))
    m.box("back", "navy", (0, 1202, -139), (625, 987, 431), 21)
    for x in (-308, 308):
        m.box("wing", "coat", (x, 1215, -75), (55, 1044, 604), 19)
        m.box("piping", "band", (x, 1207, 230), (36, 925, 23), 5)
    m.box("tube", "dark", (0, 1237, 115), (559, 535, 139), 39, pitch=-11)
    m.box("screen", "screen", (0, 1237, 194), (519, 478, 37), 17, pitch=-11)
    # Original abstract constellation on the phosphor screen.
    for i in range(11):
        h = (i * 73) % 320 - 160
        m.box(
            "phosphor",
            "glow" if i % 2 else "honey",
            (-200 + 40 * i, 1240 + h, 219 - 0.194 * h),
            (22, 20 + i % 3 * 8, 11),
            pitch=-11,
        )
    m.box("hood", "dark", (0, 1669, -38), (651, 154, 612), 18)
    for i in range(-4, 5):
        m.box(
            "star",
            "honey" if i % 2 else "band",
            (i * 62, 1669, 275),
            (42, 42, 16),
            roll=45,
        )
    m.box("controls", "band", (0, 827, 132), (672, 122, 514), 20, pitch=7)
    m.tube("stick", "dark", (-159, 832, 260), (-159, 985, 260), 15)
    m.turned(
        "ball", "signal", (-159, 962, 260), [(0, 23), (15, 36), (46, 36), (60, 19)], 10
    )
    for i in range(3):
        m.turned(
            "button",
            ("teal", "honey", "oxide")[i],
            (51 + i * 82, 868, 259),
            [(0, 33), (32, 33), (42, 28)],
        )
    return m


def bar():
    m = Drawing("tap", 1270, 700)
    m.box("plinth", "dark", (0, 72, 0), (1194, 144, 542), 9)
    m.box("base", "stain", (0, 535, 0), (1190, 794, 553), 12)
    for x in range(-520, 521, 80):
        m.box("batten", "timber", (x, 533, 285), (50, 746, 36), 5)
    m.box("counter", "stain", (0, 966, 0), (1254, 89, 678), 22)
    m.tube("footrest", "brass", (-588, 204, 325), (588, 204, 325), 19, 10)
    for x in (-536, 536):
        m.tube("bracket", "brass", (x, 204, 216), (x, 204, 325), 17)
    for x in (-352, 352):
        m.turned(
            "standard",
            "brass",
            (x, 1010, -57),
            [(0, 74), (23, 76), (68, 37), (386, 39)],
        )
    m.tube("manifold", "brass", (-405, 1396, -57), (405, 1396, -57), 48, 12)
    for i, x in enumerate((-227, 0, 227)):
        m.tube("tap", "chrome", (x, 1396, -57), (x, 1396, 116), 29)
        m.tube("spout", "chrome", (x, 1299, 101), (x, 1403, 101), 15)
        m.turned(
            "handle",
            ("wool", "coat", "ivory")[i],
            (x, 1415, 75),
            [(0, 16), (131, 33), (161, 30)],
        )
    m.box("drip tray", "iron", (0, 1023, 83), (663, 29, 173), 6)
    for x in range(-300, 301, 45):
        m.box("grate", "steel", (x, 1038, 83), (11, 7, 155))
    return m


def place_chair(m, z, domestic):
    """The seat faces local -Z. Its contact travels with the actual cushion."""
    m.chair = (len(m.parts), 151, 820, 380)
    m.contact = ("sit", 0, 498, z - 26, 2)
    for x in (-193, 193):
        for t in (-132, 154):
            m.tube("foot", "rubber", (x, 0, z + t), (x, 17, z + t), 25)
            m.tube("leg", "stain", (x, 13, z + t), (x * 0.87, 432, z + t), 23)
        m.tube("rail", "stain", (x, 420, z + 137), (x, 869, z + 208), 26)
    m.box("cushion", "mint" if domestic else "wool", (0, 449, z), (449, 98, 425), 27)
    if domestic:
        m.box("apron", "stain", (0, 402, z), (442, 54, 397), 8)
        m.box("inlay", "band", (0, 405, z), (448, 10, 402), 3)
        for x in (-120, -60, 0, 60, 120):
            m.box("spindle", "timber", (x, 654, z + 171), (32, 350, 28), 7, pitch=8)
        m.box("crest", "stain", (0, 838, z + 203), (444, 97, 60), 17, pitch=8)
        m.box("lozenge", "brass", (0, 838, z + 171), (45, 45, 6), 2, pitch=8, roll=45)
    else:
        m.box("crest", "stain", (0, 786, z + 182), (442, 193, 55), 19, pitch=8)


def side_chair():
    m = Drawing("side_chair", 480, 500)
    place_chair(m, 0, True)
    return m


def setting():
    """One place on a round or trestle table, including the full utensil envelope."""
    m = Drawing("place_setting", 318, 262)
    m.pads.append(("food", 0, 0, 72))
    m.turned(
        "plate",
        "porcelain",
        (0, 6, 0),
        [(0, 84), (12, 119), (22, 124), (24, 116), (15, 88)],
        24,
    )
    m.turned(
        "stripe",
        "teal",
        (0, 6, 0),
        [(17, 122), (21, 124), (21, 120), (17, 118)],
        24,
        wrap=True,
    )
    m.box("linen", "linen", (0, 3, 0), (304, 6, 235), 2)
    m.box("fold", "band", (0, 6, 107), (304, 2, 7))
    for side in (-1, 1):
        x = side * 140
        m.box("handle", "stain", (x, 10, 44), (16, 8, 113), 3)
        m.box("tang", "chrome", (x, 11, -33), (10, 6, 68), 2)
    for x in (-147, -140, -133):
        m.box("tine", "chrome", (x, 12, -78), (4, 4, 42), 1)
    m.box("neck", "chrome", (-140, 12, -57), (20, 6, 16), 2)
    m.box("blade", "chrome", (138, 11, -60), (18, 6, 88), 2)
    return m


def lap_tray():
    """A padded lap board for a seated diner. The china lifts off as one place."""
    m = Drawing("lap_tray", 478, 338)
    # Two upholstered bolsters put the load over the thighs, clear of the arms.
    for side in (-1, 1):
        x = side * 96
        m.box("bolster", "teal", (x, 18, 0), (142, 36, 216), 15)
        m.box("welt", "mint", (x, 19, 0), (144, 4, 218), 1)
    m.box("board", "timber", (0, 44, 0), (472, 16, 332), 7)
    m.box("inset", "veneer", (0, 53, 0), (392, 2, 290))
    for side in (-1, 1):
        x = side * 224
        m.box("lip", "stain", (0, 60, side * 157), (433, 19, 16), 5)
        m.box("end", "stain", (x, 61, 0), (19, 24, 322), 6)
        for z in (-67, 67):
            m.tube("post", "brass", (x, 72, z), (x, 99, z), 7)
        m.tube("pull", "leather", (x, 98, -76), (x, 98, 76), 10)
        for z in (-79, 79):
            m.tube("button", "brass", (x, 98, z - 3), (x, 98, z + 3), 11)
    m.pads.append(("place_setting", 0, 0, 130))
    return m


def table(domestic=False):
    m = Drawing("breakfast_table" if domestic else "dining", 870, 1110)
    m.pads.append(("food", 33, -109, 72))
    m.turned(
        "pedestal",
        "iron",
        (0, 0, -202),
        [(0, 247), (28, 238), (74, 94), (103, 42), (659, 42), (691, 140)],
        12,
    )
    m.box("tabletop", "timber", (0, 731, -202), (842, 81, 655), 24)
    m.turned(
        "plate",
        "porcelain",
        (33, 772, -109),
        [(0, 91), (15, 145), (24, 146), (25, 117), (17, 93)],
        16,
    )
    m.turned(
        "cup",
        "ivory",
        (-266, 778 if domestic else 772, -284),
        [(0, 44), (111, 53), (111, 43), (22, 34)],
    )
    m.box("napkin", "linen", (254, 781, -113), (114, 18, 219), 5, yaw=-12)
    m.box("cutlery", "chrome", (268, 796, -113), (22, 12, 184), 3, yaw=-12)
    if domestic:
        for i, x in enumerate((-57, 45)):
            m.turned(
                "shaker",
                ("teal", "ivory")[i],
                (x, 772, -411),
                [(0, 33), (18, 39), (81, 29), (88, 23)],
                12,
            )
            m.turned("cap", "chrome", (x, 860, -411), [(0, 23), (11, 25), (18, 19)], 12)
        m.box("runner", "linen", (-267, 775, -271), (181, 6, 408), 2)
    else:
        m.turned("holder", "coat", (138, 772, -403), [(0, 63), (160, 41)], 8)
        m.box("menu", "paper", (138, 993, -403), (163, 194, 21), 6)
        m.box("motif", "band", (138, 1024, -390), (58, 58, 6), roll=45)
    place_chair(m, 310, domestic)
    return m


def projection():
    """A shallow enamel cinema case with a recessed 2:1 luminous opening."""
    m = Drawing("projection", 2000, 64)
    m.picture = (870, 65, 935, 32)
    m.box("housing", "dark", (0, 500, -9), (2000, 1000, 46), 12)
    m.box("mask", "rubber", (0, 500, 16), (1798, 920, 12), 5)
    for side in (-1, 1):
        m.box("cornice", "coat", (0, 500 + side * 472, 19), (1956, 46, 20), 6)
        m.box("ribbon", "brass", (0, 500 + side * 444, 25), (1778, 9, 14), 2)
        m.box("keystone", "band", (0, 500 + side * 476, 25), (160, 22, 12), 4)
        for scale in (-1, 1):
            m.box("wing", "band", (scale * 171, 500 + side * 476, 26), (155, 10, 10), 2)
        x = side * 938
        m.box("cheek", "stain", (x, 500, 16), (106, 896, 22), 6)
        m.box("piping", "brass", (side * 879, 500, 23), (9, 894, 18), 2)
        m.box("grille", "rubber", (x, 500, 25), (75, 562, 6))
        for i in range(13):
            m.box("louvre", "iron", (x, 500 + (i - 6) * 42, 29), (81, 13, 6))
        for y in (137, 863):
            m.box("fan", "band", (x, y, 26), (48, 48, 10), 2, roll=45)
            m.box("diamond", "ink", (x, y, 30), (24, 24, 4), roll=45)
    return m


def stair_light():
    """A shallow guarded shade recessed against the inside of the shaft."""
    m = Drawing("stair_light", 248, 96)
    m.box("wall plate", "iron", (0, 154, -38), (234, 308, 20), 9)
    m.box("case", "coat", (0, 154, -19), (218, 296, 34), 16)
    m.box("reflector", "brass", (0, 154, -6), (194, 254, 26), 12)
    m.box("glass", "etched", (0, 154, 12), (174, 228, 48), 21)
    for sign in (-1, 1):
        y = 154 + sign * 126
        m.box("cap", "coat", (0, y, 5), (204, 33, 73), 13)
        m.box("line", "band", (0, y, 41), (155, 5, 4), 1)
        x = sign * 100
        m.box("stile", "dark", (x, 154, 6), (20, 237, 62), 9)
        m.box("bead", "brass", (x, 154, 34), (7, 232, 9), 3)
        for end in (28, 280):
            m.turned(
                "stud",
                "steel",
                (sign * 87, end, 35),
                [(0, 6), (5, 6), (9, 4)],
                8,
                (0, 0, 1),
            )
    for y in (87, 154, 221):
        m.box("guard", "iron", (0, y, 40), (204, 8, 12), 3)
        for x in (-96, 96):
            m.box("clip", "brass", (x, y, 39), (13, 16, 16), 3)
    return m


def catalogue():
    return [
        *(shelf(name) for name in ("market", "dispensary", "pallet")),
        *(counter(name) for name in ("reception", "checkout", "nurse", "office")),
        bench("press"),
        bench("prep"),
        hospital(),
        sleeping(False),
        sleeping(True),
        chair("club"),
        chair("cinema"),
        chair("waiting"),
        bookcase(),
        cabinet(),
        bar(),
        table(),
        projection(),
        *equipment(),
        intake(),
        *household(),
        packing(),
        *cookware(),
        *kitchen(),
        table(True),
        side_chair(),
        setting(),
        lap_tray(),
        *trundle(),
        bedroll(),
        stair_light(),
    ]
