"""A painted pantry dresser fitted against a real kitchen wall, facing local -Z."""

from build_court_props import Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from math import cos, sin


def cupboard(folder):
    m = Model("home-activity-kitchen-pantry", folder)
    paint = m.material("Grey-sage milk paint", (0.57, 0.63, 0.53), 0.71)
    edge = m.material("Pale rubbed frame", (0.75, 0.76, 0.64), 0.59)
    shade = m.material("Dark drawer reveals", (0.23, 0.26, 0.21), 0.77)
    wood = m.material(
        "Oiled maple dresser slab", (0.71, 0.57, 0.39), 0.46, base="quarter-cut.jpg"
    )
    brass = m.material("Patinated brass pulls", (0.47, 0.32, 0.15), 0.34, 0.62)
    inner = m.material("Warm painted tongue and groove", (0.82, 0.77, 0.60), 0.73)
    # Plinth and door frames sit on the floor. The upper bay is set back from the work surface.
    m.box(shade, (0, 0.064, 0.087), (0.813, 0.108, 0.525))
    m.box(paint, (0, 0.435, 0.063), (0.895, 0.684, 0.590))
    m.box(shade, (0, 0.429, -0.238), (0.838, 0.631, 0.015))
    for side in (-1, 1):
        x = side * 0.209
        m.box(edge, (x, 0.433, -0.252), (0.403, 0.616, 0.023))
        m.box(paint, (x, 0.436, -0.266), (0.307, 0.493, 0.014))
        m.box(edge, (x, 0.432, -0.276), (0.266, 0.448, 0.009))
        m.box(paint, (x, 0.432, -0.283), (0.244, 0.427, 0.008))
        handle_x = x - side * 0.133
        for y in (0.497, 0.612):
            rod(
                m, brass, (handle_x, y, -0.273), (handle_x, y, -0.302), 0.011, 0.011, 10
            )
        rod(
            m,
            brass,
            (handle_x, 0.493, -0.305),
            (handle_x, 0.616, -0.305),
            0.012,
            0.012,
            12,
        )
    m.box(wood, (0, 0.794, 0.040), (0.939, 0.054, 0.650))
    m.box(shade, (0, 0.759, 0.041), (0.909, 0.018, 0.615))
    # Two visible finite stock decks. Grooves and shelf lips remain when the last item is taken.
    for j in range(10):
        m.box(inner, ((j - 4.5) * 0.083, 1.171, 0.332), (0.082, 0.70, 0.028))
    for x in (-0.429, 0.429):
        m.box(paint, (x, 1.189, 0.129), (0.041, 0.785, 0.458))
        m.box(edge, (x, 1.189, -0.106), (0.048, 0.785, 0.019))
    for y in (1.156, 1.548):
        m.box(wood, (0, y - 0.013, 0.117), (0.858, 0.026, 0.423))
        m.box(edge, (0, y - 0.015, -0.104), (0.89, 0.037, 0.020))
    m.box(edge, (0, 1.565, 0.120), (0.925, 0.036, 0.472))
    m.box(paint, (0, 1.590, 0.127), (0.958, 0.022, 0.491))
    # A narrow plank shutter is folded against the left jamb. Its operating sweep stays in-cell.
    x0, z0 = -0.413, -0.111
    a = 1.24

    def shutter(x, y, z=0):
        return (x0 + cos(a) * x + sin(a) * z, y, z0 - sin(a) * x + cos(a) * z)

    for x in (0.02, 0.159):
        rod(m, edge, shutter(x, 0.844), shutter(x, 1.506), 0.017, 0.017, 8)
    for y in (0.859, 1.164, 1.496):
        rod(m, edge, shutter(0.007, y), shutter(0.174, y), 0.017, 0.017, 8)
    for j in range(7):
        y = 0.922 + j * 0.077
        m.quad(
            paint,
            [
                shutter(0.022, y - 0.028),
                shutter(0.16, y - 0.028),
                shutter(0.16, y + 0.028, 0.016),
                shutter(0.022, y + 0.028, 0.016),
            ],
        )
    for y in (0.919, 1.408):
        circle_part(
            m, brass, (x0, y, z0), [(0, 0.012, 0.012), (0.056, 0.012, 0.012)], 12
        )
    return m
