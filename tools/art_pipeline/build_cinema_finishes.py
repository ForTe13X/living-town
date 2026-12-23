"""Build two original, seamless monochrome albedos for metre-scaled cinema materials."""
from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from random import Random
from PIL import Image

SIZE = 256


def field(period, seed):
    rng = Random(seed)
    cells = [[rng.uniform(-1., 1.) for _ in range(period)] for _ in range(period)]

    def at(x, y):
        u, v = x * period / SIZE, y * period / SIZE
        i, j = int(u), int(v)
        a, b = u - i, v - j
        a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
        row = lambda k: (1 - a) * cells[k % period][i] + a * cells[k % period][(i + 1) % period]
        return (1 - b) * row(j) + b * row(j + 1)
    return at


SEED = 11903


def build(folder):
    broad, mid, fleck = (field(n, seed) for n, seed in [(4, 711), (13, 507), (48, 916)])
    rng = Random(SEED)
    fabric, plaster, canvas = [], [], []
    for y in range(SIZE):
        for x in range(SIZE):
            mottle = 16 * broad(x, y) + 9 * mid(x, y)
            # Interlaced yarn catches light in opposite directions, with a soft
            # wider rib that stays visible when a cushion spans a dozen pixels.
            warp = cos(x * 2 * pi / 4)
            weft = cos(y * 2 * pi / 4)
            crossing = (x // 4 + y // 4) % 2
            rib = sin(y * 2 * pi / 32 + 0.6 * broad(x, y))
            pile = (8 * warp + 3 * weft) if crossing else (8 * weft + 3 * warp)
            fabric.append(round(183 + mottle + 6.5 * rib + pile + 5 * fleck(x, y)))
            soft = 7 * broad(x, y) + 2.6 * mid(x, y)
            dirt = 5 * ((y / SIZE) ** 4)
            canvas.append(tuple(round(v + soft - dirt) for v in (244, 220, 199)))
            plaster.append(round(183 + mottle * 0.64 + 4.7 * fleck(x, y) + rng.uniform(-2.5, 2.5)))
    folder.mkdir(parents=True, exist_ok=True)
    cloth = Image.new('RGB', (SIZE, SIZE))
    cloth.putdata(canvas)
    cloth.save(folder / 'idle-cinema-canvas.png', optimize=True)
    for name, values in [('cinema-cloth', fabric), ('auditorium-plaster', plaster)]:
        img = Image.new('L', (SIZE, SIZE))
        img.putdata(values)
        img.convert('RGB').save(folder / (name + '.png'), optimize=True)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=Path(__file__).resolve().parents[2] / 'assets/kits/surfaces')
    build(parser.parse_args().output)
