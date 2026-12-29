"""Work surfaces for incoming feedstock and finished goods.

A single free tray in each drawing carries real stock. The scale, strap
reels, tools and order slips are permanent equipment outside its volume.
"""

from math import cos, sin

from joinery import Drawing

X = (1, 0, 0)
Z = (0, 0, 1)


def stand(name, finish):
    m = Drawing(name, 1270, 700)
    for x in (-555, 555):
        for z in (-255, 255):
            m.box("levelling shoe", "rubber", (x, 18, z), (92, 36, 92), 4)
            m.box("leg", finish, (x, 443, z), (68, 830, 68), 5)
        m.box("stretcher", finish, (x, 233, 0), (64, 88, 512), 4)
    m.box("cross tie", finish, (0, 219, -226), (1120, 62, 55), 4)
    m.box("apron", "iron", (0, 798, 0), (1144, 124, 565), 6)
    m.box("bench top", "timber", (0, 862, 0), (1250, 66, 686), 9)
    for x in (-282, 282):
        m.box("drawer", finish, (x, 779, 285), (548, 109, 32), 4)
        m.box("chrome bail", "chrome", (x, 782, 312), (168, 16, 30), 4)
    return m


def intake():
    m = stand("intake", "coat")
    for x in (-419, 419):
        for z in (-121, 196):
            m.turned("load cell", "iron", (x, 893, z), [(0, 47), (63, 39)])
    m.box("scale rim", "teal", (0, 951, 45), (1118, 57, 496), 9)
    m.box("pan", "steel", (0, 979, 45), (1108, 16, 489), 4)
    m.tray(987, 1056, 268, 450, 350)
    for x in (-109, 109):
        m.box("head support", "iron", (x, 1186, -287), (39, 593, 44), 5)
        m.tube("stay", "chrome", (x, 1150, -287), (x * 3, 895, -287), 12)
    m.turned(
        "scale head",
        "teal",
        (0, 1460, -343),
        [(0, 191), (17, 212), (85, 212), (97, 202)],
        32,
        Z,
    )
    m.turned("stainless bezel", "steel", (0, 1460, -250), [(0, 199), (11, 196)], 32, Z)
    m.turned("scale face", "bone", (0, 1460, -241), [(0, 180), (5, 180)], 32, Z)
    for i in range(-13, 14):
        a = i * 0.1745
        r = 135 if i % 3 == 0 else 151
        shade = "signal" if i >= 10 else "ink"
        m.tube(
            "graduation",
            shade,
            (r * sin(a), 1460 + r * cos(a), -234),
            (168 * sin(a), 1460 + 168 * cos(a), -234),
            3,
            6,
        )
    m.tube("pointer", "oxide", (10, 1436, -228), (-61, 1595, -228), 6)
    m.turned("zero adjuster", "brass", (0, 1460, -228), [(0, 23), (22, 19)], 12, Z)
    m.box("maker plate", "ink", (0, 1373, -232), (86, 26, 8))
    for x in (-490, 490):
        m.box("shock guard", "signal", (x, 948, 296), (95, 39, 19), 5)
    return m


def packing():
    m = stand("packing", "spruce")
    m.box("cutting mat", "coat", (0, 901, 65), (1110, 12, 499), 3)
    m.tray(907, 1044, 296, 465, 338)
    for x in (-526, 526):
        m.box("reel upright", "navy", (x, 1162, -260), (45, 544, 85), 6)
        m.box("base clamp", "brass", (x, 906, -260), (82, 24, 114), 5)
        m.turned(
            "bearing cap", "steel", (x - 44, 1278, -260), [(0, 42), (88, 42)], 14, X
        )
    m.tube("arbor", "iron", (-598, 1278, -260), (598, 1278, -260), 24)
    for x, w, r, tint in [
        (-441, 524, 82, "tape"),
        (140, 90, 77, "ivory"),
        (279, 98, 65, "signal"),
        (414, 59, 48, "honey"),
    ]:
        m.turned(
            "stock roll",
            tint,
            (x, 1278, -260),
            [(0, r - 4), (7, r), (w - 7, r), (w, r - 4)],
            20,
            X,
        )
        for end in [x - 6, x + w]:
            m.turned("hub", "stain", (end, 1278, -260), [(0, 33), (6, 33)], 10, X)
    m.box("tear bar", "steel", (0, 1060, -204), (1098, 52, 32), 4)
    m.box("kraft tail", "tape", (-179, 1162, -184), (521, 232, 6), pitch=-2)
    for i in range(5):
        m.box(
            "shipping slip",
            "paper",
            (587, 898 + i * 6, 143),
            (52, 6, 144),
            yaw=(i - 2) * 2,
        )
    m.box("handle", "timber", (587, 953, 124), (36, 37, 32), 5)
    m.box("stamp", "dark", (587, 932, 124), (54, 15, 54), 3)
    return m
