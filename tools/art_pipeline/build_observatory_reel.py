"""Draw an original 128-frame short of a telescope tracking the night sky. Requires Pillow."""
from math import cos, pi, sin
from pathlib import Path
from random import Random
from PIL import Image, ImageDraw

OUTPUT = Path(__file__).resolve().parents[2] / "assets/kits/models/observatory-reel.jpg"
W, H = 160, 90
SEED = 481902
_rng = Random(SEED)
STARS = [(_rng.randrange(W), _rng.randrange(56), _rng.random()) for _ in range(56)]


def frame(n):
    t = 2 * pi * n / 128
    sky = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(sky)
    for y in range(H):
        f = y / H
        d.line((0, y, W, y), fill=(int(17 + f * 67), int(40 + f * 58), int(56 + f * 51)))
    for x, y, phase in STARS:
        strength = int(145 + 60 * sin(t + phase * 10))
        d.point((x, y), (strength, strength + 15, min(255, strength + 26)))
    mx, my = 93 + 36 * cos(t), 25 - 12 * sin(t)
    d.ellipse((mx-12, my-12, mx+12, my+12), fill=(230, 215, 166))
    for dx, dy, radius in [(-4,-4,2), (4,2,3),(-2,6,1)]:
        d.ellipse((mx+dx-radius,my+dy-radius,mx+dx+radius,my+dy+radius),fill=(205,194,157))
    for y, frequency, color in [(56, 0.055, (52,79,84)), (66,0.077,(36,59,65))]:
        ridge = [(x, int(y + sin(x*frequency)*4 + sin(x*0.07+t)*2)) for x in range(0,W+4,4)]
        d.polygon(ridge+[(W,H),(0,H)],fill=color)
    d.polygon([(0,80),(39,72),(94,80),(160,75),(160,90),(0,90)],fill=(23,40,46))
    d.polygon([(13,73),(16,58),(30,52),(44,58),(48,73)],fill=(132,105,81))
    d.rectangle((16,63,46,74),fill=(189,156,106))
    for x in [22,32,40]:
        d.rectangle((x,66,x+3,69),fill=(53,69,64))
    d.pieslice((14,45,47,75),180,360,fill=(193,179,142))
    d.line((30,47,30,59),fill=(105,105,96),width=1)
    angle=-0.48+0.26*sin(t)
    dx,dy=18*cos(angle),18*sin(angle)
    d.line((34,52,34+dx,52+dy),fill=(49,64,68),width=4)
    d.line((35+dx,50+dy,36+dx,54+dy),fill=(218,198,149),width=2)
    return sky


if __name__ == "__main__":
    atlas = Image.new("RGB", (W*16,H*8))
    for index in range(128):
        atlas.paste(frame(index), ((index%16)*W,(index//16)*H))
    atlas.save(OUTPUT, quality=91, subsampling=0, optimize=True)

