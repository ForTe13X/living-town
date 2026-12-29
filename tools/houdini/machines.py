"""Small batch equipment. The spindle in each drawing is a separate rigid
assembly. Local +Z is the operator side and the floor is Y=0.
"""

from itertools import pairwise
from math import cos, sin, tau

from joinery import Drawing

X = (1, 0, 0)
Z = (0, 0, 1)


def cabinet(m, x, top, width, depth, paint="coat"):
    for u in (-1, 1):
        for v in (-1, 1):
            m.box(
                "foot",
                "rubber",
                (x + u * (width / 2 - 63), 42, v * (depth / 2 - 65)),
                (83, 84, 97),
                6,
            )
    m.box("plinth", "iron", (x, 107, 0), (width - 52, 62, depth - 32), 6)
    m.box(
        "carcass",
        paint,
        (x, (top + 84) / 2, 0),
        (width - 20, top - 168, depth - 34),
        11,
    )
    m.box("deck", "steel", (x, top - 25, 0), (width, 50, depth), 6)
    doors = 2 if width > 700 else 1
    for i in range(doors):
        cx = x + width * ((i + 0.5) / doors - 0.5)
        m.box(
            "reveal",
            "dark",
            (cx, (top + 90) / 2, depth / 2 - 13),
            (width / doors - 44, top - 222, 18),
            5,
        )
        m.box(
            "door",
            paint,
            (cx, (top + 90) / 2, depth / 2 - 2),
            (width / doors - 56, top - 237, 19),
            6,
        )
        m.box("pull", "chrome", (cx, top - 159, depth / 2 + 16), (137, 25, 36), 5)
        for k in range(4):
            m.box(
                "louvre",
                "dark",
                (cx, 220 + k * 28, depth / 2 + 11),
                (width / doors * 0.52, 10, 10),
                2,
            )


def gauge(m, x, y, z):
    m.turned("bezel", "iron", (x, y, z), [(0, 58), (22, 58), (30, 52)], 16, Z)
    m.turned("dial", "bone", (x, y, z + 29), [(0, 46), (5, 46)], 16, Z)
    for t in (-1.08, -0.54, 0, 0.54, 1.08):
        m.tube(
            "tick",
            "ink",
            (x + sin(t) * 31, y + cos(t) * 31, z + 35),
            (x + sin(t) * 39, y + cos(t) * 39, z + 35),
            2.5,
            6,
        )
    m.tube("needle", "oxide", (x + 6, y - 9, z + 37), (x - 18, y + 22, z + 37), 3, 6)


def switch(m, x, y, z, finish="signal"):
    m.turned("shroud", "dark", (x, y, z), [(0, 29), (13, 29)], 10, Z)
    m.turned("button", finish, (x, y, z + 12), [(0, 22), (13, 22), (17, 19)], 10, Z)


def baker():
    m = Drawing("baker", 1270, 700)
    # Double deck oven, stone hearths, enamel fascia, insulated handles.
    cabinet(m, -306, 498, 637, 595, "oxide")
    m.box("oven", "ivory", (-306, 853, -11), (624, 716, 563), 16)
    for y in (512, 816):
        m.box("fascia", "oxide", (-306, y + 129, 274), (597, 248, 46), 7)
        m.box("frame", "iron", (-348, y + 111, 298), (457, 147, 20), 6)
        m.box("window", "ink", (-348, y + 111, 311), (422, 114, 12), 5)
        for j in range(3):
            m.turned(
                "loaf",
                "honey",
                (-482 + j * 134, y + 71, 313),
                [(0, 22), (32, 32), (87, 28), (104, 12)],
                10,
                X,
            )
        m.box("lip", "brass", (-348, y + 67, 318), (420, 12, 12), 3)
        m.box("bar", "chrome", (-348, y + 212, 317), (464, 26, 48), 7)
        switch(m, -86, y + 97, 293)
        switch(m, -86, y + 176, 293, "honey")
    m.box("crown", "steel", (-306, 1204, -8), (631, 38, 574), 6)
    for i in range(9):
        m.box("vent", "iron", (-501 + i * 48, 1137, 273), (28, 48, 10), 3)
    # Planetary dough mixer. A helical hook sweeps inside a spun bowl.
    cabinet(m, 321, 820, 585, 581, "teal")
    m.box("cradle", "teal", (315, 867, 48), (513, 94, 514), 13)
    m.box("standard", "teal", (315, 1154, -214), (246, 665, 163), 20)
    m.box("head", "teal", (315, 1520, -14), (351, 144, 578), 27)
    m.box("lid", "ivory", (315, 1616, -23), (326, 64, 547), 18)
    m.box("belt", "brass", (315, 1579, -14), (356, 16, 574), 6)
    switch(m, 315, 1516, 274)
    m.turned(
        "bowl",
        "chrome",
        (315, 914, 64),
        [
            (0, 139),
            (33, 148),
            (113, 207),
            (266, 226),
            (277, 231),
            (287, 225),
            (280, 210),
            (132, 191),
            (51, 130),
        ],
        20,
    )
    m.turned("dough", "ivory", (315, 981, 64), [(0, 131), (73, 182), (103, 166)], 16)
    hub = (315, 1448, 64)
    r = m.spindle(hub, 1, 68)
    r.turned("gearbox", "iron", hub, [(0, 87), (57, 85), (83, 62)], 16, (0, -1, 0))
    r.tube("shaft", "chrome", (315, 1368, 64), (315, 1306, 64), 23)
    path = [(315, 1308, 64)]
    for j in range(15):
        t = j * 0.43
        path.append((315 + 68 * cos(t), 1292 - 13 * j, 64 + 68 * sin(t)))
    for a, b in pairwise(path):
        r.tube("hook", "chrome", a, b, 19, 10)
    r.box("index", "honey", (315, 1408, 149), (41, 29, 10), 3)
    switch(m, -90, 1192, 276, "oxide")
    m.controls = ((-90, 1192), (315, 1516))
    return m


def mill():
    m = Drawing("mill", 1270, 700)
    cabinet(m, 0, 743, 1228, 582, "spruce")
    # Box passes into a tapered feed hopper and guarded fluted roller.
    m.box("throat", "dark", (0, 982, -86), (934, 476, 370), 7)
    for sign in [-1, 1]:
        x = sign * 475
        m.box("cheek", "teal", (x, 982, 12), (185, 504, 590), 13)
        m.box("boss", "iron", (sign * 390, 972, 191), (28, 211, 228), 5)
        gauge(m, x, 1092, 309)
        switch(m, x, 834, 303, "mint")
    m.box("chute", "steel", (0, 799, 214), (735, 33, 204), 4, pitch=17)
    m.box("bridge", "teal", (0, 1189, 39), (1074, 109, 534), 11)

    def ring(y, w, d):
        return [(x * w, y, z * d) for x, z in [(-1, -1), (1, -1), (1, 1), (-1, 1)]]

    m.loft("hopper", "spruce", [ring(1228, 293, 133), ring(1661, 575, 291)], 9)
    m.box("fold", "brass", (0, 1656, 0), (1165, 29, 596), 6)
    m.box("meal", "honey", (0, 1673, 0), (1114, 10, 543), 3)
    for i in range(-5, 6):
        m.box("grate", "steel", (i * 95, 1686, 0), (13, 17, 598), 3)
    m.box("plate", "ivory", (0, 1190, 312), (481, 67, 19), 6)
    for k in (-1, 0, 1):
        m.box("brand", "oxide", (k * 56, 1190, 323), (30, 30, 8), roll=45)
    hub = (-376, 984, 216)
    r = m.spindle(hub, 0, -41)
    r.tube("shaft", "chrome", hub, (376, 984, 216), 26, 12)
    r.turned("roller", "iron", (-357, 984, 216), [(0, 88), (707, 88)], 20, X)
    for j in range(10):
        t = j * tau / 10
        r.box(
            "flute",
            "steel" if j % 3 else "brass",
            (0, 984 + 92 * cos(t), 216 + 92 * sin(t)),
            (688, 17, 39),
            4,
            pitch=j * 36,
        )
    for x in [-188, 188]:
        m.turned(
            "feed regulator",
            "brass",
            (x, 1189, 304),
            [(0, 41), (12, 43), (14, 27), (32, 26)],
            12,
            Z,
        )
        m.box("mark", "ink", (x, 1200, 336), (5, 21, 4))
    m.controls = ((-188, 1189), (188, 1189))
    return m


def loom():
    m = Drawing("loom", 1270, 700)
    # Trestles carry the warp beam, treadles, heddles and cloth take-up.
    for sign in (-1, 1):
        x = sign * 511
        for z, top in [(-229, 1604), (235, 1032)]:
            m.box("leg", "stain", (x, top / 2, z), (93, top, 88), 6)
            m.box("shoe", "iron", (x, 54, z), (103, 108, 98), 5)
        for y in [172, 837, 991]:
            m.box("stretcher", "timber", (x, y, 0), (115, 89, 612), 6)
        m.box("heddle support", "timber", (x, 1130, -53), (78, 482, 66), 6)
        m.tube(
            "bearing", "brass", (sign * 453, 897, 201), (sign * 605, 897, 201), 77, 14
        )
        m.tube("brace", "iron", (x, 1004, 201), (x, 1394, -237), 18)
    m.box("crosspiece", "stain", (0, 263, -201), (990, 134, 76), 6)
    m.box("comb", "stain", (0, 1342, -53), (1090, 75, 84), 6)
    m.box("reed", "timber", (0, 1056, -41), (1010, 56, 64), 4)
    m.box("lintel", "timber", (0, 1568, -230), (1101, 86, 107), 8)
    for k in range(-3, 4):
        m.box("pedal", "timber", (91 * k, 126, 44), (66, 36, 519), 4, pitch=9)
    for x in (-364, -183, 0, 183, 364):
        m.turned(
            "spool",
            "veneer",
            (x, 1610, -230),
            [(0, 68), (18, 68), (24, 41), (186, 41), (192, 68), (210, 68)],
            12,
        )
        m.tube(
            "silk",
            "band" if x == 0 else "wool",
            (x, 1634, -230),
            (x, 1790, -230),
            60,
            12,
        )
    for k in range(-18, 19):
        x = 22 * k
        dye = "honey" if k % 9 in (1, 2) else "wool"
        m.tube("warp", dye, (x, 1512, -232), (x, 1119, -45), 6, 5)
        m.tube("heddle", "steel", (x + 5, 1083, -22), (x + 5, 1314, -32), 4, 5)
        # Feed approaches the beam from behind its sweep.
        m.tube("weft", dye, (x, 1117, -37), (x, 915, 88), 8, 6)
    hub = (-453, 897, 201)
    r = m.spindle(hub, 0, 14)
    r.tube("beam", "stain", hub, (453, 897, 201), 70, 16)
    r.turned("cloth", "wool", (-416, 897, 201), [(0, 95), (832, 95)], 20, X)
    for x in (-394, -352, -41, 21, 333, 377):
        r.tube("stripe", "honey", (x, 897, 201), (x + 20, 897, 201), 97, 20)
    for j in range(3):
        a = j * tau / 3
        r.box(
            "selvedge",
            "band",
            (0, 897 + 92 * cos(a), 201 + 92 * sin(a)),
            (832, 12, 19),
            2,
            pitch=j * 120,
        )
    # Beater handle clears the full rotation of the take-up roller.
    for x in [-323, 323]:
        m.tube("beater arm", "iron", (x, 1056, -10), (x, 1133, 265), 16, 10)
    m.tube("hand rail", "veneer", (-367, 1133, 265), (367, 1133, 265), 29, 16)
    for x in [-193, 193]:
        m.tube("wrap", "band", (x - 66, 1133, 265), (x + 66, 1133, 265), 33, 12)
    m.controls = ((-193, 1133), (193, 1133))
    return m


def lathe():
    m = Drawing("lathe", 1270, 700)
    cabinet(m, 0, 780, 1254, 603, "teal")
    m.box("screen", "spruce", (0, 1063, -279), (1228, 602, 38), 6)
    for z in (-127, 117):
        m.box("guide", "iron", (0, 827, z), (1188, 83, 85), 6)
        m.box("way", "chrome", (0, 877, z), (1189, 24, 86), 4)
    m.box("headstock", "teal", (-455, 1086, -43), (280, 440, 436), 18)
    m.box("access panel", "spruce", (-455, 1128, 175), (241, 251, 42), 8)
    gauge(m, -454, 1173, 195)
    for k in (-1, 1):
        switch(m, -454 + 57 * k, 1054, 194, "signal" if k < 0 else "mint")
    m.tube("head bearing", "iron", (-318, 1104, 15), (-282, 1104, 15), 125, 16)
    m.box("tailstock", "teal", (440, 1009, -10), (239, 241, 331), 13)
    m.turned("quill", "steel", (283, 1104, 15), [(0, 32), (25, 57), (150, 57)], 16, X)
    m.turned("nose", "teal", (376, 1104, 15), [(0, 99), (200, 101)], 16, X)
    m.tube("handwheel", "iron", (578, 1104, 15), (615, 1104, 15), 119, 12)
    m.box("slide", "steel", (80, 912, 97), (357, 45, 414), 6)
    m.box("carriage", "teal", (80, 783, 204), (368, 230, 131), 9)
    m.turned(
        "feed", "iron", (82, 775, 269), [(0, 39), (34, 39), (37, 98), (56, 101)], 16, Z
    )
    m.tube("handle", "chrome", (146, 797, 322), (146, 797, 348), 15, 8)
    m.box("tool post", "dark", (83, 1022, 212), (149, 173, 106), 5)
    m.box("cutting tool", "brass", (48, 1102, 205), (53, 45, 125), 4)
    hub = (-282, 1104, 15)
    r = m.spindle(hub, 0, 117)
    r.tube("plate", "iron", hub, (-238, 1104, 15), 115, 20)
    r.tube("chuck", "chrome", (-251, 1104, 15), (-193, 1104, 15), 113, 20)
    for j in range(3):
        a = j * tau / 3
        r.box(
            "jaw",
            "dark",
            (-168, 1104 + 75 * cos(a), 15 + 75 * sin(a)),
            (64, 63, 43),
            5,
            pitch=j * 120,
        )
    r.turned(
        "stock",
        "steel",
        (-199, 1104, 15),
        [(0, 54), (223, 54), (243, 42), (382, 42), (395, 34), (482, 34)],
        18,
        X,
    )
    for x in (-94, -80, 188, 204):
        radius = 56 if x < 0 else 44
        r.tube("ring", "brass", (x, 1104, 15), (x + 7, 1104, 15), radius, 18)
    # Coolant and cross feed are operated from outside the chuck sweep.
    m.tube("lever", "steel", (105, 905, 282), (66, 1124, 317), 14, 10)
    m.tube("grip", "oxide", (66, 1101, 317), (66, 1204, 317), 28, 12)
    m.controls = ((-397, 1054), (66, 1158))
    return m


def dairy():
    m = Drawing("dairy", 1270, 700)
    # Cream separator in an open frame with a pair of churns.
    cabinet(m, 0, 588, 1212, 590, "mint")
    for sign in (-1, 1):
        x = sign * 395
        m.turned(
            "churn",
            "steel",
            (x, 588, 55),
            [
                (0, 156),
                (35, 161),
                (62, 152),
                (422, 152),
                (512, 101),
                (564, 101),
                (577, 119),
                (596, 119),
            ],
            16,
        )
        for y in (628, 969, 1167):
            a = 119 if y == 1167 else 159
            m.turned(
                "hoop",
                "chrome",
                (x, y, 55),
                [(0, a), (13, a + 3), (13, a - 8), (0, a - 8)],
                16,
                wrap=True,
            )
        for side in (-1, 1):
            m.tube(
                "lug",
                "iron",
                (x + side * 116, 1053, 55),
                (x + side * 167, 1128, 55),
                12,
            )
        m.box("frame", "teal", (sign * 260, 1075, -216), (91, 996, 99), 10)
        m.tube("branch", "chrome", (sign * 108, 1309, 0), (x, 1309, 55), 21)
        m.tube("spout", "steel", (x, 1327, 55), (x, 1209, 55), 19)
    m.box("body", "teal", (0, 696, 0), (383, 216, 369), 19)
    gauge(m, 0, 690, 182)
    m.tube("socket", "iron", (0, 802, 0), (0, 844, 0), 97, 16)
    hub = (0, 844, 0)
    r = m.spindle(hub, 1, 86)
    r.turned(
        "clarifier",
        "chrome",
        hub,
        [(0, 61), (55, 63), (116, 173), (255, 178), (341, 61), (400, 54)],
        20,
    )
    for y, rad in ((960, 176), (1092, 181), (1165, 100)):
        r.turned("band", "brass", (0, y, 0), [(0, rad), (16, rad)], 20)
    for i in range(5):
        t = i * tau / 5
        r.box(
            "rib",
            "steel",
            (174 * cos(t), 1035, 174 * sin(t)),
            (15, 117, 28),
            3,
            yaw=-72 * i,
        )
    m.box("spreader", "teal", (0, 1402, -202), (615, 95, 99), 10)
    m.box("yoke", "teal", (0, 1418, -69), (301, 128, 302), 7)
    m.turned(
        "valve", "iron", (0, 1245, 0), [(0, 62), (57, 63), (60, 143), (199, 143)], 16
    )
    m.turned(
        "hopper",
        "steel",
        (0, 1430, 0),
        [(0, 86), (229, 309), (255, 310), (268, 304), (238, 289), (33, 78)],
        20,
    )
    m.tube("milk", "ivory", (0, 1575, 0), (0, 1659, 0), 210, 20)
    for x in (-260, 260):
        m.tube("valve seat", "chrome", (x, 1309, 30), (x, 1309, 209), 24, 12)
        m.turned(
            "stopcock",
            "teal",
            (x, 1309, 201),
            [(0, 31), (22, 30), (26, 67), (44, 67)],
            16,
            Z,
        )
        m.box("handle", "brass", (x, 1309, 249), (106, 21, 17), 4)
    m.controls = ((-260, 1309), (260, 1309))
    return m


def soap():
    m = Drawing("soap", 1270, 700)
    # Open enamel kettle with paddle head, water inlet and a dosing pump.
    x = -216
    for s in (-1, 1):
        for t in (-1, 1):
            m.box("foot", "iron", (x + 181 * s, 135, 178 * t), (61, 270, 60), 6)
    m.turned(
        "kettle",
        "mint",
        (x, 175, 0),
        [
            (0, 223),
            (96, 292),
            (149, 307),
            (904, 307),
            (921, 314),
            (940, 310),
            (940, 284),
            (182, 280),
        ],
        24,
    )
    for y in (308, 741, 1073):
        m.turned(
            "hoop",
            "steel",
            (x, y, 0),
            [(0, 311), (26, 314), (36, 307), (35, 300), (0, 300)],
            24,
            wrap=True,
        )
    m.turned("soap", "honey", (x, 959, 0), [(0, 285), (45, 284)], 24)
    m.turned("drawoff", "brass", (x, 500, 278), [(0, 44), (59, 45)], 10, Z)
    m.box("handle", "oxide", (x, 561, 314), (177, 32, 24), 6)
    for u in (x - 348, x + 348):
        m.box("support", "spruce", (u, 753, 0), (60, 1506, 61), 5)
        m.box("foot", "dark", (u, 36, 0), (112, 72, 356), 7)
    m.box("bridge", "spruce", (x, 1522, 0), (799, 111, 127), 9)
    m.turned(
        "motor",
        "teal",
        (x, 1430, 0),
        [(0, 104), (67, 111), (100, 142), (279, 142), (301, 117)],
        16,
    )
    for k in range(5):
        m.turned("cooling", "iron", (x, 1577 + k * 28, 0), [(0, 146), (14, 146)], 16)
    hub = (x, 1430, 0)
    r = m.spindle(hub, 1, -28)
    r.tube("shaft", "steel", hub, (x, 1010, 0), 29, 12)
    for y in (1056, 1172):
        r.box(
            "agitator", "steel", (x, y, 0), (323, 88, 31), 5, yaw=0 if y == 1056 else 90
        )
        r.turned("collar", "brass", (x, y - 43, 0), [(0, 55), (86, 55)], 12)
    cabinet(m, 402, 955, 408, 533, "spruce")
    m.box("controls", "ivory", (402, 1114, -15), (391, 327, 391), 16)
    for s in (-1, 1):
        gauge(m, 401 + s * 91, 1169, 178)
        switch(m, 404 + s * 91, 1032, 178, "mint" if s > 0 else "signal")
    m.turned(
        "detergent",
        "honey",
        (401, 1277, -15),
        [(0, 128), (226, 128), (267, 82), (306, 82)],
        14,
    )
    m.turned("lid", "oxide", (401, 1570, -15), [(0, 89), (34, 89)], 14)
    m.tube("feed", "chrome", (406, 1484, 119), (406, 1484, 218), 22)
    m.tube("feed", "chrome", (406, 1484, 218), (x, 1484, 218), 22)
    m.tube("spout", "steel", (x, 1492, 218), (x, 1178, 218), 22)
    m.tube("inlet stem", "chrome", (132, 1294, 16), (132, 1294, 203), 28, 12)
    m.turned("inlet", "oxide", (132, 1294, 199), [(0, 24), (9, 48), (33, 48)], 12, Z)
    m.controls = ((132, 1294), (495, 1032))
    return m


def relay():
    m = Drawing("relay", 1270, 700)
    cabinet(m, 0, 883, 1240, 590, "teal")
    m.box("board", "iron", (0, 1280, -195), (1230, 814, 248), 11)
    for k in range(3):
        x = (k - 1) * 384
        m.box("panel", "ivory", (x, 1314, -56), (364, 674, 48), 7)
        gauge(m, x, 1544, -28)
        for j in range(5):
            px = x + (j - 2) * 61
            m.box("fuse", "iron", (px, 1344, -17), (44, 163, 49), 4)
            m.box(
                "rocker",
                "rubber",
                (px, 1344 + (1 if j < 4 else -1) * 26, 19),
                (36, 92, 38),
                4,
                pitch=17,
            )
            m.box(
                "index",
                "signal" if j == 4 else "honey",
                (px, 1452, -23),
                (21, 15, 16),
                2,
            )
        for u in (-1, 0, 1):
            m.tube(
                "conduit",
                "brass",
                (x + u * 115, 889, -12),
                (x + u * 115, 1081, -12),
                16,
            )
            switch(m, x + u * 90, 1146, -32, "mint" if u else "signal")
    m.box("plan", "paper", (229, 892, 153), (470, 18, 239), yaw=5)
    for u in (-1, 1):
        m.box("insulator", "oxide", (-274 + u * 137, 937, 153), (86, 108, 215), 9)
    m.tube("armature", "brass", (-482, 944, 153), (-77, 944, 153), 23)
    for k in range(-3, 4):
        x = -274 + k * 28
        m.tube("coil", "oxide", (x - 10, 944, 153), (x + 10, 944, 153), 58, 12)
    for x in [-195, 195]:
        m.tube("isolator", "steel", (x, 1077, -97), (x, 1285, 203), 13, 10)
        m.tube("sleeve", "rubber", (x - 75, 1285, 203), (x + 75, 1285, 203), 34, 12)
    m.controls = ((-195, 1285), (195, 1285))
    return m


def wash():
    m = Drawing("wash", 1270, 700)
    cabinet(m, -201, 838, 809, 608, "mint")
    # Deep service basin with a swan-neck tap.
    for z in (-284, 270):
        m.box("enamel", "porcelain", (-201, 938, z), (807, 207, 56), 7)
    for x in (-573, 171):
        m.box("end", "porcelain", (x, 938, -7), (64, 208, 512), 6)
    m.turned("drain", "iron", (-201, 839, 0), [(0, 72), (6, 71)])
    m.tube("standpipe", "chrome", (-216, 1028, -273), (-216, 1408, -273), 24)
    m.tube("tap", "chrome", (-216, 1399, -276), (-216, 1399, 33), 21)
    m.tube("spout", "steel", (-216, 1418, 26), (-216, 1298, 26), 24)
    for x, finish in [(-384, "oxide"), (-34, "teal")]:
        m.turned(
            "valve",
            finish,
            (x, 1036, -267),
            [(0, 33), (86, 33), (103, 51), (113, 51)],
            10,
        )
    m.box("trolley", "teal", (431, 122, -31), (386, 68, 602), 7)
    for x in (292, 570):
        for z in (-212, 168):
            m.tube("wheel", "rubber", (x - 18, 58, z), (x + 18, 58, z), 58, 12)
    for z, paint in [(-180, "teal"), (93, "honey")]:
        m.turned(
            "pail",
            paint,
            (429, 153, z),
            [(0, 109), (306, 138), (320, 131), (51, 91)],
            14,
        )
        m.tube("handle", "timber", (411, 162, z), (534, 1510, z + 101), 18)
        m.tube("grip", "spruce", (517, 1353, z + 89), (535, 1518, z + 101), 25)
    m.controls = ((-336, 1019), (-12, 1019))
    return m


def equipment():
    return [baker(), mill(), lathe(), loom(), dairy(), soap(), relay(), wash()]
