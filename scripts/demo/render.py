"""Render the virtual terminal with a caption bar outside the application."""

from functools import lru_cache

from PIL import Image, ImageDraw, ImageFont

CELL = (10, 19)
BAR = 60
PAD = 14
INK = "#e6eefb"
MINT = "#57e8d6"
BG = "#070c14"
# The terminal supplies the indexed ANSI colors. Keep the TUI's RGB colors intact.
ANSI = {
    "default": INK, "000000": BG, "cd0000": "#fb7679", "00cd00": "#75db9e",
    "cdcd00": "#efc46d", "cd00cd": "#c5a6fa", "5c5cff": "#84b7ff",
    "00ff00": "#7ae1a2", "00ffff": "#74dce6", "e5e5e5": "#9caec6",
}


@lru_cache(maxsize=16)
def font(size, bold=False, mono=False):
    family = "DejaVuSansMono" if mono else "DejaVuSans"
    return ImageFont.truetype(family + ("-Bold" if bold else "") + ".ttf", size)


@lru_cache(maxsize=4096)
def tile(cell):
    fg = ANSI.get(cell.fg, "#" + cell.fg)
    bg = BG if cell.bg == "default" else ANSI.get(cell.bg, "#" + cell.bg)
    if cell.reverse:
        fg, bg = bg, fg
    glyph = Image.new("RGB", CELL, bg)
    if cell.data.strip():
        ImageDraw.Draw(glyph).text((0, 0), cell.data, fg, font=font(16, cell.bold, mono=True))
    return glyph


def render(cells, caption, keys):
    width = len(cells[0]) * CELL[0] + PAD * 2
    height = len(cells) * CELL[1] + BAR + PAD
    frame = Image.new("RGB", (width, height), BG)
    draw = ImageDraw.Draw(frame)
    draw.rectangle((0, 0, width, BAR - 1), "#111d2e")
    draw.line((0, BAR - 1, width, BAR - 1), "#2c425c")
    draw.rounded_rectangle((24, 13, 57, 46), 7, MINT)
    draw.line(((32, 23), (38, 29), (32, 35)), BG, width=3)
    draw.line((40, 36, 49, 36), BG, width=3)
    draw.text((70, 29), "tentacli", INK, font=font(24, True), anchor="lm")
    draw.text((192, 30), "WotLK replay", "#98b3d0", font=font(18), anchor="lm")
    draw.text((width // 2, 30), caption, INK, font=font(24, True), anchor="mm")
    right = width - 25
    if not keys:
        draw.text((right, 30), "●  Tracking", MINT, font=font(18, True), anchor="rm")
    for key in reversed(keys.split()):
        left = right - max(36, 24 + int(draw.textlength(key, font(19, True))))
        draw.rounded_rectangle((left, 12, right, 47), 6, "#19323e", "#428583")
        draw.text(((left + right) // 2, 30), key, MINT, font=font(19, True), anchor="mm")
        right = left - 7
    for y, row in enumerate(cells):
        for x, cell in enumerate(row):
            frame.paste(tile(cell), (PAD + x * CELL[0], BAR + y * CELL[1]))
    return frame


def export(frames, output, speed):
    screenshots = output / "screenshots"
    screenshots.mkdir(parents=True, exist_ok=True)
    images, durations = [], []
    for cells, caption, keys, ms, name in frames:
        frame = render(cells, caption, keys)
        images.append(frame)
        durations.append(max(20, round(ms / speed / 10) * 10))
        if name:
            frame.save(screenshots / f"{name}.png")

    # One palette prevents flicker and lets GIF store just the changed regions.
    sample = Image.new("RGB", (400, 200 * len(images)))
    for i, frame in enumerate(images):
        sample.paste(frame.resize((400, 200), resample=0), (0, 200 * i))
    palette = sample.quantize(256)
    images = [frame.quantize(palette=palette, dither=0) for frame in images]
    gif = output / "tentacli.gif"
    images[0].save(
        gif, save_all=True, append_images=images[1:], loop=0,
        duration=durations, disposal=1, optimize=True,
    )
    print(f"{gif} ({sum(durations)/1000:.1f}s, {gif.stat().st_size/1024:.0f} KiB)")
    print(screenshots)
