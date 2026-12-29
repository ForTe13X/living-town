"""Household folding bedding, laid from the pillow towards +Z.

The stitched border and closures sit beside the loaded centre. The two
pillow probes and the contact on the quilt use the same datum as a cot.
"""

from joinery import Drawing


def bedroll():
    m = Drawing("bedroll", 754, 1954)
    # Field cloth over three hinged pads. The seams in the ticking
    # follow the folds and the binding overlaps the short edges.
    m.box("canvas", "navy", (0, 9, 0), (742, 18, 1948), 8)
    for z in (-646, 0, 646):
        m.box("felt", "honey", (0, 39, z), (726, 64, 642), 25)
    m.box("quilting", "linen", (0, 77, 0), (732, 38, 1930), 17)
    for sign in (-1, 1):
        m.box("welt", "teal", (sign * 359, 74, 0), (33, 42, 1920), 15)
        m.box("stripe", "wool", (sign * 302, 86, 0), (83, 26, 1914), 11)
        for x in (260, 330):
            m.box("piping", "band", (sign * x, 98, 0), (9, 8, 1896), 3)
        # Folded diamond embroidery and short thread runs along each selvedge.
        for z in range(-475, 752, 175):
            for k in (-1, 1):
                for side in (-1, 1):
                    m.box(
                        "diamond",
                        "ivory",
                        (sign * 297 + side * 12, 99, z + k * 24),
                        (7, 6, 56),
                        2,
                        yaw=side * k * 26.565,
                    )
        for z in (-320, 320):
            m.box("tab", "navy", (sign * 330, 65, z), (68, 88, 53), 9)
            m.box("loop", "leather", (sign * 331, 110, z), (33, 9, 37), 4)
            m.tube("snap", "brass", (sign * 331, 113, z), (sign * 331, 118, z), 8)
    for z in (-944, 944):
        m.box("binding", "teal", (0, 75, z), (724, 46, 58), 19)
    # A shallow wedge is anchored to the head pad. The VEX probes
    # follow the bevelled cushion even when the profile is edited.
    m.box("bolster", "bone", (0, 127, -758), (605, 100, 332), 44)
    m.box("pillow", "linen", (0, 150, -745), (596, 136, 300), 57, pitch=9)
    for sign in (-1, 1):
        m.box("trim", "teal", (sign * 251, 142, -747), (12, 130, 306), 5, pitch=9)
    m.sleep_surface(0, 96, -122, -745)
    return m
