"""Makes engine/assets/skies/forest.jpg: a rainforest far out of focus, which
fits three times around ("repeat": 3). It is painted in layers from far to near, each blurred through a
round lens opening, and its left edge runs on into its right one."""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

WIDE, HIGH = 2048, 1024
random = np.random.default_rng(int(sys.argv[1]) if len(sys.argv) > 1 else 7)
y, x = np.mgrid[0:HIGH, 0:WIDE].astype(np.float32)
up = 0.5 - y / HIGH  # -0.5 straight down, 0 level, 0.5 straight up


def color(text):
    parts = np.array([int(text[i : i + 2], 16) for i in (0, 2, 4)], np.float32) / 255
    return parts**2.2


def lens(picture, radius):
    """Blurs through a round opening, which is what makes discs of small lights."""
    dx = np.minimum(x, WIDE - x)
    dy = np.minimum(y, HIGH - y)
    disc = np.clip(radius - np.hypot(dx, dy) + 0.5, 0, 1)
    disc = np.fft.rfft2(disc / disc.sum())
    if picture.ndim == 2:
        return np.fft.irfft2(np.fft.rfft2(picture) * disc, (HIGH, WIDE)).astype(np.float32)
    return np.stack([lens(picture[..., i], radius) for i in range(picture.shape[2])], -1)


def noise(cells, octaves=4):
    total = np.zeros((HIGH, WIDE), np.float32)
    strength = 0.5
    for _ in range(octaves):
        grid = random.random((cells // 2 + 2, cells), np.float32)
        gx, gy = x / WIDE * cells, y / HIGH * (cells // 2)
        ix, iy = gx.astype(int), gy.astype(int)
        fx, fy = gx - ix, gy - iy
        fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
        at = lambda a, b: grid[iy + b, (ix + a) % cells]
        total += strength * ((at(0, 0) * (1 - fx) + at(1, 0) * fx) * (1 - fy) + (at(0, 1) * (1 - fx) + at(1, 1) * fx) * fy)
        cells *= 2
        strength *= 0.5
    return total


# The far light between the trees.
glow = np.exp(-(((up - 0.13) / 0.12) ** 2))
picture = color("1f4a3c") + glow[..., None] * (color("a9d6b4") * 0.75) * (0.35 + noise(10)[..., None] * 1.1)
openings = np.clip((noise(14) - 0.56) * 7, 0, 1) * np.clip((up - 0.04) * 9, 0, 1) * np.clip((0.36 - up) * 8, 0, 1)
picture += openings[..., None] * color("fdf3cf") * 2.6


def trunks(count, wide, tint, radius):
    global picture
    shade = np.zeros((HIGH, WIDE), np.float32)
    for middle in random.random(count) * WIDE:
        half = wide * random.uniform(0.5, 1.3)
        lean = random.uniform(-0.06, 0.06)
        away = (x - middle - lean * (y - HIGH / 2) + WIDE / 2) % WIDE - WIDE / 2
        flare = 1 + 1.5 * np.clip(-up - 0.02, 0, 1) * 4
        shade = np.maximum(shade, np.clip((half * flare - abs(away)) / 2, 0, 1) * (up > -0.12))
    shade = lens(shade, radius)[..., None]
    picture = picture * (1 - shade) + tint * shade * (0.7 + 0.6 * noise(24)[..., None])


def leaves(count, size, low, high, tints, radius, bright):
    """Clumps of leaves as small patches, before the lens turns them to discs."""
    global picture
    cover = np.zeros((HIGH, WIDE), np.float32)
    paint = np.zeros((HIGH, WIDE, 3), np.float32)
    for _ in range(count):
        mx, my = random.random() * WIDE, (0.5 - random.uniform(low, high)) * HIGH
        r = size * random.uniform(0.4, 1.4)
        turn = random.uniform(0, np.pi)
        reach = int(r * 1.5)
        ys = np.arange(max(0, int(my) - reach), min(HIGH, int(my) + reach))
        xs = np.arange(int(mx) - reach, int(mx) + reach)
        if len(ys) == 0:
            continue
        gx, gy = np.meshgrid(xs - mx, ys - my)
        a = gx * np.cos(turn) + gy * np.sin(turn)
        b = -gx * np.sin(turn) + gy * np.cos(turn)
        inside = (a / r) ** 2 + (b / (r * 0.45)) ** 2 < 1
        spot = np.ix_(ys, xs % WIDE)
        tint = tints[random.integers(len(tints))] * random.uniform(0.35, bright)
        old = paint[spot]
        old[inside] = tint
        paint[spot] = old
        kept = cover[spot]
        kept[inside] = 1
        cover[spot] = kept
    shade = lens(cover, radius)[..., None]
    picture = picture * (1 - shade) + lens(paint, radius)


greens = [color(c) for c in ("2f6b2a", "4d8f34", "6aa53c", "1f5236", "8dbb4d", "2d7050")]
dark = [color(c) for c in ("16351f", "1d4526", "27562c", "12301f")]
trunks(26, 9, color("2c4438"), 9)
leaves(1500, 20, 0.02, 0.36, greens, 12, 1.5)
trunks(16, 20, color("1b2620"), 13)
leaves(620, 30, 0.12, 0.5, greens, 17, 1.2)
leaves(1300, 26, -0.16, 0.04, dark + greens[:2], 15, 1.0)
trunks(5, 30, color("131a14"), 20)
leaves(330, 46, 0.2, 0.5, dark + greens[:3], 26, 1.1)
leaves(620, 44, -0.32, -0.05, dark, 24, 1.0)
floor = np.clip((-up - 0.1) * 6, 0, 1)[..., None]
picture = picture * (1 - floor) + floor * color("1c1d12") * (0.5 + noise(12)[..., None])
# A few points of light, which the lens turns into faint discs.
sparks = np.zeros((HIGH, WIDE, 3), np.float32)
for _ in range(38):
    mx, my = int(random.random() * WIDE), int((0.5 - random.uniform(-0.03, 0.3)) * HIGH)
    sparks[my, mx] = color(("fff2c0", "d9f0b0", "c4e8c0")[random.integers(3)]) * random.uniform(30, 150)
picture += lens(sparks, 19)
picture = lens(np.maximum(picture, 0), 9)
grey = (picture @ np.array([0.21, 0.72, 0.07], np.float32))[..., None]
picture = (picture * 0.5 + grey * color("cfe0d2") * 0.7 + 0.004) * 0.8
picture = np.clip(picture / (1 + 0.25 * picture.max(-1, keepdims=True)), 0, 1) ** (1 / 2.2)
to = Path(__file__).parents[1] / "engine/assets/skies/forest.jpg"
Image.fromarray((picture * 255 + random.random(picture.shape)).clip(0, 255).astype(np.uint8)).save(to, quality=93)
print(to, to.stat().st_size)
