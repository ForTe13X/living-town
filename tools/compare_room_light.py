"""Compare manually paired native floor patches. Source images stay in the private output."""
import argparse
import json
from pathlib import Path
from statistics import median

from PIL import Image, ImageDraw, ImageFont


CASES = ("bank-42", "cinema-42", "home-191", "hospital-97", "neighborhood-shop-42", "bank-97", "cinema-191")
# Half-open native pixel coordinates. Original and generated layouts differ.
PATCHES = {
    "bank-42": {
        "occupied_floor": ((880, 592, 1028, 660), (543, 501, 690, 579)),
        "second_floor_patch": ((982, 580, 1078, 637), (845, 617, 919, 672)),
        "occluded_area": ((1344, 304, 1430, 397), (1156, 305, 1248, 350)),
    },
    "cinema-42": {
        "occupied_floor": ((1200, 620, 1328, 672), (987, 531, 1083, 579)),
        "second_floor_patch": ((774, 841, 864, 886), (871, 459, 924, 516)),
    },
}


def samples(image, box):
    values = sorted(0.2126 * r + 0.7152 * g + 0.0722 * b
                    for r, g, b in image.crop(box).convert("RGB").getdata())
    return {"xyxy": box, "p10": round(values[len(values) // 10], 2),
            "median": round(median(values), 2), "p90": round(values[9 * len(values) // 10], 2)}


def plate(rows, path):
    width, height, bar = 570, 356, 31
    sheet = Image.new("RGB", (width * len(rows[0]), (height + bar) * len(rows)), "#171b1b")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=18)
    for r, row in enumerate(rows):
        for c, (label, picture) in enumerate(row):
            x, y = c * width, r * (height + bar)
            with Image.open(picture) as original:
                im = original.convert("RGB")
                im.thumbnail((width, height), Image.Resampling.LANCZOS)
                sheet.paste(im, (x, y + bar))
            draw.text((x + 9, y + 4), label, font=font, fill="#ffffff")
    sheet.save(path, quality=90, optimize=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("baseline", "candidate", "bank", "theatre", "private_output", "public_plate"):
        parser.add_argument("--" + key.replace("_", "-"), type=Path, required=True)
    args = parser.parse_args()
    args.private_output.mkdir(parents=True, exist_ok=True)
    references = {"bank-42": args.bank, "cinema-42": args.theatre}
    public, private, report = [], [], {}
    for site in CASES:
        bevy_paths = [root / site / "01-arrival.png" for root in (args.baseline, args.candidate)]
        public.append([(site + "  |  " + caption, path)
                       for path, caption in zip(bevy_paths, ("Prior daylight", "Room lighting"))])
        states = [json.loads((path.parent / "world-observation.json").read_text()) for path in bevy_paths]
        report[site] = {"observation_equal": states[0] == states[1]}
        if site not in references:
            continue
        ref = references[site]
        private.append([(site + "  |  Installed game", ref), *public[-1]])
        result = report[site]["patches"] = {}
        for name, (original_box, bevy_box) in PATCHES[site].items():
            result[name] = {}
            for label, path, box in zip(("original", "prior", "candidate"),
                                        (ref, *bevy_paths), (original_box, bevy_box, bevy_box)):
                with Image.open(path) as image:
                    result[name][label] = samples(image, box)
    plate(private, args.private_output / "source-and-bevy.jpg")
    plate(public, args.public_plate)
    (args.private_output / "metrics.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
