"""Generate original early domestic block-printed wallpaper for the upstairs corner room."""
from pathlib import Path
from math import cos, sin, pi
import numpy as np
from PIL import Image, ImageDraw

SIZE = 512
OUT_DIR = Path(__file__).resolve().parents[2] / "assets/kits/surfaces"


def flower_stripe():
    rng = np.random.default_rng(6709)
    size = SIZE * 2
    y, x = np.mgrid[:size, :size] / size
    weave = 1.25 * np.cos(2 * pi * 143 * y) + rng.normal(0, 2.1, (size, size))
    band = 7 * np.cos(2 * pi * 2 * x) + 3 * np.cos(2 * pi * 8 * x)
    color = np.array((207, 208, 178)) + (weave + band)[:, :, None]
    paper = Image.fromarray(np.uint8(np.clip(color, 0, 255)))
    ink = ImageDraw.Draw(paper, "RGBA")

    def leaf(x, y, angle, length, width, rgba):
        points = []
        for i in range(20):
            t = 2 * pi * i / 20
            along = length * (1 - cos(t)) / 2
            across = width * sin(t) * sin(t / 2)
            points.append((x + along * cos(angle) - across * sin(angle),
                           y + along * sin(angle) + across * cos(angle)))
        ink.polygon(points, fill=rgba)

    def rosette(cx, cy, radius):
        # Lobed outer petals and turned-in inner petals leave small paper-colored cuts.
        for n, rr, pigment in ((7, 1., (153,96,101,214)), (5,.61,(187,125,120,239))):
            for i in range(n):
                a = 2*pi*i/n + rr*.45
                leaf(cx,cy,a,radius*rr,radius*.34*rr,pigment)
        r=radius*.12
        ink.ellipse((cx-r,cy-r,cx+r,cy+r),fill=(141,108,79,205))

    # Alternating half-drop sprigs, separated by a narrow double pinstripe.
    for lane in range(-1, 3):
        cx = (lane + .5) * size/2
        offset = (lane%2) * size/6
        edge = lane * size/2
        for dx,w,c in ((0,13,(117,135,109,178)),(15,4,(147,144,116,141)),(-15,4,(147,144,116,141))):
            ink.line((edge+dx,0,edge+dx,size),fill=c,width=w)
        for row in range(-1,4):
            cy = row * size/3 + offset + size/6
            sign = 1 if lane%2 else -1
            branch = [(cx+sign*a*1.47,cy+b*1.15) for a,b in [(-36,91),(-19,54),(10,26),(24,-26),(17,-60)]]
            ink.line(branch,fill=(97,120,93,184),width=7)
            for dx,dy,a,L in ((-24,64,2.92,45),(-11,44,-.30,50),(11,16,3.48,51),(23,-21,-.46,42)):
                angle = a if sign==1 else pi-a
                leaf(cx+dx*sign*1.47,cy+dy*1.15,angle,L*1.51,19,(118,141,110,221))
                leaf(cx+(dx+1)*sign*1.47,cy+dy*1.15-1,angle,L*1.17,4.7,(160,171,133,192))
            rosette(cx+sign*25,cy-66,57)
            rosette(cx-sign*18,cy-49,31)
            rosette(cx+sign*55,cy-39,30)
    from compile_assets import write_surface_ktx2_triplet
    write_surface_ktx2_triplet(
        OUT_DIR,
        "upper-flower-stripe",
        paper.resize((SIZE, SIZE), Image.Resampling.LANCZOS),
        0.79,
        target_size=SIZE,
    )


if __name__ == "__main__":
    flower_stripe()

