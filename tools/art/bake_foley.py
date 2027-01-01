"""Pack our original, isolated foley takes for the shared live and capture mixer.

Usage: python tools/art/bake_foley.py LOCAL_TAKES assets/foley
Input names and editorial notes are in assets/foley/README.md. Only the edited
game banks ship. NumPy is required for this offline edit, never for playback.
"""
from argparse import ArgumentParser
from functools import lru_cache
from pathlib import Path
import wave

import numpy as np

RATE = 24_000
# Keep in Surface order. Each pair of contacts has a second performance.
STEPS = (
    ("oak", (0.214, 3.039, 4.063, 1.202), 675),
    ("sole", (0.233, 3.335, 4.282, 5.260), 625),
    ("turf", (1.063, 2.851, 4.686, 6.909), 550),
    ("gravel", (5.049, 1.131, 6.971, 3.060), 595),
    ("iron", (0.153, 2.145, 4.517, 1.087), 670),
    ("wool", (1.503, 3.654, 4.727, 6.862), 455),
    ("tile", (0.112, 2.394, 3.441, 5.661), 645),
    ("rush", (0.836, 1.193, 4.277, 4.555), 475),
)


@lru_cache(maxsize=None)
def source(path):
    with wave.open(str(path), "rb") as take:
        if (take.getframerate(), take.getnchannels(), take.getsampwidth()) != (48000, 2, 2):
            raise ValueError(f"{path} must be 48 kHz stereo PCM16")
        frames = take.readframes(take.getnframes())
    mono = np.frombuffer(frames, "<i2").reshape(-1, 2).mean(axis=1)
    # Linear phase anti-alias filter, then remove DC and mic rumble.
    t = np.arange(-48, 49) * (2 * 10_500 / 48_000)
    fir = np.sinc(t) * np.blackman(len(t))
    signal = np.convolve(mono, fir / fir.sum(), "same")[::2]
    return signal - np.convolve(signal, np.ones(481) / 481, "same")


def trim(takes, name, start, duration, fade_in=0.005, fade_out=0.045):
    begin = round(start * RATE)
    count = round(duration * RATE)
    clip = source(takes / (name + ".wav"))[begin:begin + count].copy()
    if len(clip) != count:
        raise ValueError(f"short {name} take at {start} s")
    for side, seconds in ((clip, fade_in), (clip[::-1], fade_out)):
        length = round(seconds * RATE)
        side[:length] *= np.sin(np.linspace(0, np.pi / 2, length))
    return clip


def level(clip, rms, ceiling=7400):
    gain = rms / np.sqrt(np.mean(clip ** 2))
    return clip * min(gain, ceiling / np.abs(clip).max())


def steps(takes):
    for name, starts, weight in STEPS:
        for i, start in enumerate(starts):
            # An audible load at contact, then a soft release and trouser motion.
            hit = level(trim(takes, name, start, 0.32), weight)
            if name == "rush":
                # Compress the leaf contact under the shoe and let the blades
                # brush back out for a moment after heel strike.
                swish = np.convolve(hit, [0.12, 0.22, 0.32, 0.22, 0.12], "same")
                swish *= np.hanning(len(swish)) ** 0.56
                brush = level(swish, (143, 117, 180, 150)[i])
                turf = trim(takes, "turf", STEPS[2][1][i], 0.32)
                kernel = np.hanning(17)
                sole = np.convolve(turf, kernel / kernel.sum(), "same")
                hit = level(sole, 323) + brush
                hit += level(trim(takes, "wool", STEPS[5][1][i], 0.32), 221)
            elif name == "turf":
                grain = trim(takes, name, (0.344, 2.080, 3.843, 6.010)[i], 0.22)
                hit[1200:6480] += level(grain, (137, 102, 129, 111)[i])
            elif name == "iron":
                ring = trim(takes, name, (0.273, 1.197, 2.353, 3.345)[i], 0.22)
                hit[1560:6840] += level(ring, 117)
            elif name not in ("wool", "gravel", "rush"):
                toe = trim(takes, "wool", (1.51, 3.65, 4.73, 6.86)[i], 0.19)
                hit[1584:6144] += level(toe, 105)
            if name in ("gravel", "turf", "sole", "tile"):
                # The weight is in the shoe. Gravel on its own sounds like keys.
                load = trim(takes, "oak", STEPS[0][1][(i + 1) % 4], 0.32)
                load = np.convolve(load, np.ones(32) / 32, "same")
                hit += level(load, 374 if name == "gravel" else 212)
            if name in ("gravel", "turf"):
                # Rounded contact on a yielding surface, no hard-edged heel spike.
                hit = np.convolve(hit, [0.15, 0.22, 0.26, 0.22, 0.15], "same")
            cloth = trim(takes, "fold", (1.65, 2.155, 5.975, 6.757)[i], 0.32, 0.038, 0.10)
            hit += level(cloth, 41)
            yield level(hit, weight * (1, 0.94, 0.90, 1.03)[i])


def handling(takes):
    # Two separate latch events. Don't bake in the time a player spends passing through.
    yield level(trim(takes, "latch", 3.482, 0.48), 730)
    yield level(trim(takes, "latch", 1.47, 0.48), 950, 9800)


def bathroom(takes):
    # Change of clothing, then open valve, two steady sections and close.
    for start in (1.651, 6.842):
        yield level(trim(takes, "fold", start, 0.56, 0.041, 0.099), 335, 2970)
    valve = level(trim(takes, "shower", 0.443, 0.56, 0.014, 0.16), 509, 4750)
    valve[-8400:] += level(trim(takes, "basin", 3.416, 0.35, 0.066, 0.16), 139)
    yield valve
    for start, runoff, fall in ((1.703, 1.703, 3.248), (4.206, 4.206, 1.979)):
        spray = level(trim(takes, "shower", start, 0.56, 0.16, 0.16), 472)
        spray += level(trim(takes, "basin", runoff, 0.56, 0.16, 0.16), 85)
        spray += level(trim(takes, "basin", fall, 0.56, 0.16, 0.16), 67)
        yield spray
    off = np.zeros(round(0.56 * RATE))
    off[:8640] = level(trim(takes, "shower", 6.56, 0.36, 0.068, 0.104), 383)
    # The last drops reach the ceramic after the mechanical click.
    off[-10080:] += level(trim(takes, "basin", 6.371, 0.42, 0.026, 0.104), 120)
    off[-5520:] += level(trim(takes, "basin", 6.786, 0.23, 0.08, 0.084), 48)
    yield off
    yield level(trim(takes, "basin", 0.554, 0.56, 0.016, 0.160), 570, 4600)
    for start in (2.123, 4.795):
        yield level(trim(takes, "basin", start, 0.56, 0.16, 0.16), 585, 5310)
    yield level(trim(takes, "basin", 5.991, 0.56, 0.114, 0.056), 596, 5300)

    # Keep the rounded heel and the light slap separate. Damp steps
    # on the way out carry a little spray off the foot.
    for heel, pad, water in (
        (0.234, 2.146, None), (3.288, 8.825, None),
        (6.796, 5.308, 3.517), (3.291, 2.154, 6.328),
    ):
        foot = level(trim(takes, "bare", heel, 0.56, 0.014, 0.205), 210)
        foot[864:7104] += level(trim(takes, "bare", pad, 0.26, 0.012, 0.118), 106)
        if water is not None:
            foot[:5760] += level(trim(takes, "basin", water, 0.24, 0.025, 0.143), 97)
        yield 3060 * np.tanh(foot / 3060)


def atmosphere(takes):
    # Four sections per environment. Crossfade over the 400 ms handles,
    # never reverse transients or cut a bird call across the loop seam.
    def air(name, start):
        return trim(takes, name, start, 2.0, 0.4, 0.4)

    for start in (3.14, 4.33, 3.84, 3.52):
        wind = air("breeze", start)
        yield level(wind, 81, 940)

    for start in (0.22, 1.49, 6.42, 7.58):
        yield level(air("breeze", start), 115, 1540)

    for start in (0.13, 2.41, 4.72, 7.31):
        yield level(air("night", start), 73, 1120)

    # The same drops at the same phase through glass. Keep some low
    # impact energy inside without a wash of high-frequency hiss.
    for sheltered in (False, True):
        for start in (0.36, 2.65, 4.9, 7.3):
            rain = air("rain", start)
            if sheltered:
                kernel = np.hanning(13)
                rain = np.convolve(rain, kernel / kernel.sum(), "same")
                yield level(rain, 46, 550)
            else:
                yield 1540 * np.tanh(level(rain, 146) / 1540)

    # Use different starts to keep the low room wash decorrelated in
    # overlapping sections. Keep the room quieter than sheltered rain.
    for start in (1.09, 3.12, 5.23, 7.33):
        yield level(air("room", start), 24, 220)


def pan_layer(takes, name, start, rms):
    # The loudest crackles must not land on the same beat every 400 ms.
    # Ride a 72 ms local RMS envelope before applying equal-power handles.
    begin = round(start * RATE)
    count = round(0.56 * RATE)
    radius = round(0.036 * RATE)
    window = source(takes / (name + ".wav"))[begin - radius:begin + count + radius]
    if len(window) != count + 2 * radius:
        raise ValueError(f"short {name} take at {start} s")
    area = np.cumsum(np.r_[0., window ** 2])
    energy = area[2 * radius:-1] - area[:count]
    mean = energy.mean()
    if mean <= 0:
        raise ValueError(f"silent {name} take at {start} s")
    dry = window[radius:-radius] * (mean / np.maximum(energy, 0.15 * mean)) ** 0.4
    clip = level(dry, rms, 13100)
    fade = np.sin(np.linspace(0, np.pi / 2, round(0.16 * RATE)))
    clip[:len(fade)] *= fade
    clip[-len(fade):] *= fade[::-1]
    return clip


def check_pan(clips):
    # The listener visits every ordered pair of different sections.
    # Compare 40 ms bins across those joins for a repeated 2.5 Hz pulse.
    hop = round(0.4 * RATE)
    joins = []
    for i, a in enumerate(clips):
        for j, b in enumerate(clips):
            if i != j:
                mix = a.copy()
                mix[hop:] += b[:-hop]
                joins.append(mix[-hop:].reshape(10, -1))
    power = np.mean(np.square(joins), axis=(0, 2))
    if power.min() <= 0 or 10 * np.log10(power.max() / power.min()) > 1.5:
        raise ValueError("audible pulse across pan sections")


def kitchen(takes):
    # Contact events share the same 560 ms slot as a water section.
    drawer = level(trim(takes, "drawer", 3.16, 0.56, 0.024, 0.105), 335)
    latch = level(trim(takes, "drawer", 8.311, 0.32, 0.013, 0.055), 275, 3000)
    drawer[:7680] += latch
    yield drawer
    yield level(trim(takes, "parcel", 5.461, 0.56, 0.03, 0.075), 211, 2490)
    yield level(trim(takes, "drawer", 4.134, 0.56, 0.043, 0.065), 421, 4250)

    # Different moments of the hotter and quieter pan keep the sizzle
    # moving across joins. Give the saucepan its own rounder bubbles.
    fry = []
    for hot, low in ((2.69, 6.93), (3.01, 7.56), (4.192, 8.575), (4.784, 9.124)):
        pan = pan_layer(takes, "skillet", hot, 185)
        pan += pan_layer(takes, "skillet", low, 220)
        fry.append(3200 * np.tanh(pan / 3200))
    check_pan(fry)
    yield from fry

    simmer = []
    for hiss, steam, small, large in (
        (0.29, 0.88, 1.56, 9.458),
        (1.457, 2.89, 2.804, 6.84),
        (2.366, 1.75, 4.9, 4.031),
        (3.944, 4.19, 8.045, 10.16),
    ):
        pot = pan_layer(takes, "simmer", hiss, 162)
        pot += pan_layer(takes, "simmer", steam, 139)
        pot += pan_layer(takes, "bubble", small, 110)
        pot += pan_layer(takes, "bubble", large, 145)
        simmer.append(2950 * np.tanh(pot / 2950))
    check_pan(simmer)
    yield from simmer

    for start in (5.077, 2.735, 7.063, 0.381):
        spoon = trim(takes, "plate", start, 0.56, 0.018, 0.108)
        yield 3380 * np.tanh(level(spoon, 239) / 3380)


def handled_goods(takes):
    def touch(name, start, target):
        # Leave headroom for early reflections and a quiet tail at the cut.
        part = trim(takes, name, start, 0.55, 0.022, 0.078)
        return np.pad(3130 * np.tanh(level(part, target) / 3130), (0, RATE // 100))

    yield touch("bag", 0.621, 395)
    # The heavier fabric damps the crinkle of the outer layer.
    cloth = touch("fold", 1.634, 318)
    cloth += np.convolve(cloth, np.hanning(8), "same")
    yield level(cloth, 318, 3210)
    yield touch("page", 2.312, 355)
    yield touch("bag", 1.668, 393)

    lift = trim(takes, "parcel", 0.489, 0.34, 0.016, 0.099)
    sleeve = trim(takes, "fold", 5.948, 0.34, 0.016, 0.088)
    lift = level(lift, 330, 3100) + level(np.convolve(sleeve, np.hanning(9), "same"), 202)
    grip = np.pad(lift, (0, round(0.56 * RATE) - len(lift)))
    yield grip
    # The same lift, followed by the weight landing inside the bag.
    # STOW_ONSET in the client times the handoff at the shop counter.
    start = 8680
    tail = (len(grip) - start) / RATE
    stow = grip.copy()
    stow[start:] += level(trim(takes, "parcel", 2.941, tail, 0.005, 0.071), 630, 5450)
    stow[start:] += level(trim(takes, "bag", 7.533, tail, 0.01, 0.051), 326)
    yield stow


def write(path, clips):
    data = np.concatenate(list(clips))
    if not np.isfinite(data).all() or np.abs(data).max() >= 32_767:
        raise ValueError(f"invalid signal in {path}")
    with wave.open(str(path), "wb") as out:
        out.setparams((1, 2, RATE, 0, "NONE", "raw"))
        out.writeframes(np.rint(data).astype("<i2").tobytes())


if __name__ == "__main__":
    args = ArgumentParser(description=__doc__)
    args.add_argument("takes", type=Path)
    args.add_argument("dest", type=Path)
    opts = args.parse_args()
    opts.dest.mkdir(parents=True, exist_ok=True)
    write(opts.dest / "steps.wav", steps(opts.takes))
    write(opts.dest / "doors.wav", handling(opts.takes))
    write(opts.dest / "bathroom.wav", bathroom(opts.takes))
    write(opts.dest / "atmosphere.wav", atmosphere(opts.takes))
    write(opts.dest / "kitchen.wav", kitchen(opts.takes))
    write(opts.dest / "handling.wav", handled_goods(opts.takes))
