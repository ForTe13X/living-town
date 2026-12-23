"""Author a 1.5 m wide, one-storey strip of washable paint. Requires Pillow."""
from math import cos, pi, sin
from pathlib import Path
from random import Random

from PIL import Image

WIDTH, HEIGHT = 256, 512
BASE = (110, 129, 136)
OUTPUT_DIR = Path(__file__).resolve().parents[2] / "assets/kits/surfaces"


def noise_field(rng, count):
    """Periodic grain with smooth changes between adjacent rollers' marks."""
    values = [[rng.uniform(-1, 1) for _ in range(count)] for _ in range(count)]

    def sample(u, v):
        x, y = u * count, v * count
        i, j = int(x), int(y)
        fx, fy = x - i, y - j
        fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
        top = values[j][i] * (1 - fx) + values[j][(i + 1) % count] * fx
        bottom = values[(j + 1) % count][i] * (1 - fx) + values[(j + 1) % count][(i + 1) % count] * fx
        return top * (1 - fy) + bottom * fy

    return sample


def paint():
    rng = Random(49604)
    broad, grain = noise_field(rng, 7), noise_field(rng, 46)
    pixels = []
    for y in range(HEIGHT):
        v = y / HEIGHT
        elevation = (1 - v) * 3.2
        for x in range(WIDTH):
            u = x / WIDTH
            nap = 0.8 * sin(2 * pi * (9 * u + 0.12 * cos(4 * pi * v)))
            cloud, tooth = broad(u, v), grain(u, v)
            # Wheels and cleaning leave a softly broken band just above the skirting.
            low = min(1, max(0, (0.74 + 0.14 * cloud - elevation) / 0.55))
            wear = low * (3 + 7 * max(0, cloud) + 4 * max(0, tooth))
            shade = round(4.6 * cloud + 2.5 * tooth + nap + rng.uniform(-1.8, 1.8) - wear)
            pixels.append(tuple(c + shade for c in BASE))
    image = Image.new("RGB", (WIDTH, HEIGHT))
    image.putdata(pixels)
    return image


if __name__ == "__main__":
    from compile_assets import write_surface_ktx2_triplet
    write_surface_ktx2_triplet(OUTPUT_DIR, "washable-ward-paint", paint(), 0.69, target_size=512)
