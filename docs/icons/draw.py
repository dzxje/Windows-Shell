"""Draws the icons of Files, Task Manager, Settings and the round buttons in the look of Barely's: python docs/icons/draw.py (needs Pillow)."""
from pathlib import Path
from PIL import Image, ImageDraw

N = 1024
PINK, PALE, TOP, BOTTOM, EDGE = "#f472b6", "#fbcfe8", (49, 46, 129), (19, 17, 48), (67, 63, 150)
ROOT = Path(__file__).resolve().parents[2]


def mask(box, r):
    m = Image.new("L", (N, N))
    ImageDraw.Draw(m).rounded_rectangle(box, r, fill=255)
    return m


def tile():
    img = Image.new("RGBA", (N, N))
    img.paste(EDGE, mask((40, 40, 983, 983), 216))
    shade = Image.new("RGB", (1, N))
    for y in range(N):
        shade.putpixel((0, y), tuple(round(a + (b - a) * y / N) for a, b in zip(TOP, BOTTOM)))
    img.paste(shade.resize((N, N)), mask((52, 52, 971, 971), 204))
    return img


def files(d):
    d.rounded_rectangle((204, 276, 560, 520), 62, fill=PINK)
    d.rounded_rectangle((204, 348, 820, 760), 62, fill=PINK)
    d.rounded_rectangle((204, 440, 820, 768), 62, fill=PALE)


def line(d, points, width, fill):
    d.line(points, fill=fill, width=width, joint="curve")
    for x, y in points:
        d.ellipse((x - width / 2, y - width / 2, x + width / 2, y + width / 2), fill=fill)


def tasks(d):
    for x, top, fill in [(236, 560, PINK), (386, 400, PALE), (536, 490, PINK), (686, 256, PALE)]:
        d.rounded_rectangle((x, top, x + 102, 768), 51, fill=fill)


def settings(d):
    for y, knob, bar, dot in [(344, 640, PINK, PALE), (512, 384, PALE, PINK), (680, 576, PINK, PALE)]:
        line(d, [(244, y), (780, y)], 58, bar)
        d.ellipse((knob - 92, y - 92, knob + 92, y + 92), fill="#1f1c55")
        d.ellipse((knob - 68, y - 68, knob + 68, y + 68), fill=dot)


def buttons(d):
    for x, fill in [(276, "#febc2e"), (512, "#28c840"), (748, "#ff5f57")]:
        d.ellipse((x - 92, 420, x + 92, 604), fill=fill)


for name, glyph in [("files", files), ("tasks", tasks), ("settings", settings), ("buttons", buttons)]:
    img = tile()
    glyph(ImageDraw.Draw(img))
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    small = [img.resize((s, s), Image.LANCZOS) for s in sizes]
    small[-1].save(ROOT / f"crates/{name}/res/{name}.ico", sizes=[(s, s) for s in sizes], append_images=small[:-1])
