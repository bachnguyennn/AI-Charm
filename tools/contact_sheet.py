# /// script
# dependencies = ["pillow==12.*"]
# ///
"""Builds contact sheets and videos from `cargo run -- --export <folder>`.

    uv run tools/contact_sheet.py <folder> <output folder>

The faces are copied pixel for pixel; only labels and spacing are added here.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SIZE = 360
FPS = 20
COLUMNS = 5
EXPRESSIONS = [
    "idle", "happy", "excited", "curious", "listening",
    "thinking", "speaking", "confused", "surprised", "sleepy",
    "sleeping", "error", "disconnected",
]  # fmt: skip
VIDEOS = ["conversation", "moods"]
PAPER, INK = "#181818", "#e8e8e8"


def sheet(faces, size, labels):
    gap, label = 12, 28 if labels else 0
    width, height = size + gap, size + gap + label
    rows = -(-len(faces) // COLUMNS)
    image = Image.new("RGB", (gap + width * COLUMNS, gap + height * rows), PAPER)
    draw, font = ImageDraw.Draw(image), ImageFont.load_default(18)
    for index, (name, face) in enumerate(faces.items()):
        x, y = gap + index % COLUMNS * width, gap + index // COLUMNS * height
        if size != SIZE:
            face = face.resize((size, size), Image.Resampling.LANCZOS)
        image.paste(face, (x, y))
        if labels:
            draw.text((x + size // 2, y + size + 14), name, INK, font, anchor="mm")
    return image


def main():
    source, output = Path(sys.argv[1]), Path(sys.argv[2])
    output.mkdir(parents=True, exist_ok=True)
    faces = {n: Image.open(source / f"{n}.bmp").convert("RGB") for n in EXPRESSIONS}
    sheet(faces, SIZE, True).save(output / "expressions.png")
    # 180 px is close to the real screen on a common 96 dpi monitor. No names, to
    # check whether each mood is clear on its own.
    sheet(faces, 180, False).save(output / "expressions-real-size.png")
    for name, face in faces.items():
        face.save(output / f"{name}.png")

    for name in VIDEOS:
        raw, step = (source / f"{name}.rgb").read_bytes(), SIZE * SIZE * 3
        frames = [
            Image.frombytes("RGB", (SIZE, SIZE), raw[at : at + step]).quantize(64)
            for at in range(0, len(raw), step)
        ]
        frames[0].save(
            output / f"{name}.gif",
            save_all=True,
            append_images=frames[1:],
            duration=1000 // FPS,
            loop=0,
        )
    print(f"Saved {len(EXPRESSIONS) + len(VIDEOS) + 2} files in {output}")


main()
