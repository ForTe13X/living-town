"""Paint seamless, metre-scaled domestic finishes from original pigment and grain patterns."""
from pathlib import Path
import numpy as np
from PIL import Image

SIZE = 512
T = np.pi * 2
Y, X = np.mgrid[0:SIZE, 0:SIZE] / SIZE
OUT = Path(__file__).resolve().parents[2] / "assets/kits/surfaces"
RNG = np.random.default_rng(6602)


def pigment(name, base, variation):
    values = np.array(base)[None, None, :] + variation[:, :, None]
    Image.fromarray(np.uint8(np.clip(values, 0, 255))).save(OUT / (name + ".png"))


def haze():
    field = np.zeros_like(X)
    for kx, ky, scale in [(1, 3, 1.8), (5, 2, 1.3), (7, 9, 1.1), (17, 11, 0.8)]:
        field += np.cos(T * (kx * X + ky * Y) + RNG.uniform(0, T)) * scale
    return field


def plaster():
    dust = RNG.normal(0, 2.0, (SIZE, SIZE))
    grain = np.cos(T * (53 * Y + 2 * X)) * np.sin(T * 77 * X)
    pigment("upper-limewash", (216, 205, 188), haze() + dust + 1.05 * grain)


def paper():
    # Half-drop repeat of a small stem, alternating leaf sprays and pressed dots.
    # Muted green on a warm paper ground keeps the bolder gallery prints legible.
    x = X * 6
    y = Y * 6
    v = (y + 0.5 * (np.floor(x) % 2)) % 1
    u = (x % 1) - 0.5
    stem = 0.078 * np.sin(T * v)
    ink = np.exp(-((u - stem) / 0.016)**2) * np.sin(np.pi * v)**2 * 0.58
    for side, height in [(-1, .27), (1, .40), (-1, .55), (1, .68)]:
        du, dv = (u - side * .085), (v - height)
        ink += np.exp(-((side * du + dv) / .127)**2 - ((side * du - dv) / .042)**2)
    center = np.exp(-(u / .032)**2 - ((v - .83) / .04)**2)
    base = np.array([211, 208, 184])
    color = base - ink[..., None] * np.array([42, 29, 35]) - center[..., None] * [41, 41, 50]
    noise = (RNG.normal(0, 1.5, (SIZE,SIZE)) + haze() * .48 + np.cos(T * Y * 128) * .65)[...,None]
    Image.fromarray(np.uint8(np.clip(color + noise, 0, 255))).save(OUT / "upper-sprig-paper.png")


def oak():
    # Twenty narrow strips across 2.4 metres, each with staggered end joints.
    strips = 20
    board = np.floor(Y * strips).astype(int)
    cross = Y * strips % 1
    offsets = RNG.random(strips)
    length = (X + offsets[board]) % 1
    shade = RNG.normal(0, 4, strips)[board]
    warp = (np.sin(T * (2 * X + offsets[board])) * .28
            + np.sin(T * (X - offsets[board])) * .40)
    fibers = np.sin(T * (cross * 6 + warp)) * 2.5 + np.sin(T * (cross * 15 + warp)) * 1.9
    end = np.minimum(length, 1 - length)
    joint = np.exp(-(np.minimum(cross, 1 - cross) / .032)**2) * 37 + np.exp(-(end / .0018)**2) * 34
    flecks = np.maximum(np.cos(T * (X * 17 + cross * .6 + offsets[board])),0)**10 * np.sin(T * cross * 2)
    pigment("upper-strip-oak", (207, 181, 148),
            shade + fibers + flecks * 3 - joint + RNG.normal(0, 1.8, (SIZE, SIZE)))


if __name__ == "__main__":
    plaster()
    paper()
    oak()
