"""Turn the generated artwork in art/source into the files the app loads.

Run from the project folder:  python tools/prepare_art.py
Needs: pillow, numpy, scipy

Writes to assets/:
  scene.jpg    the empty tank
  masks.png    red: falling water, green: swaying leaves,
               blue: things in front of the fish, alpha: pond surface
  sprites.png  a row of 256 px cells: tetra, platy, angelfish, monarch, morpho
"""

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

SOURCE = "art/source/gen1/"
CELL = 256

scene = Image.open(SOURCE + "scene.png").convert("RGB")
W, H = scene.size
scene.save("assets/scene.jpg", quality=95, subsampling=0)


def shape(*polygons, blur):
    """Soft-edged mask, 0..1, made of (weight, points) polygons."""
    image = Image.new("L", (W, H))
    for weight, points in polygons:
        ImageDraw.Draw(image).polygon(points, fill=int(255 * weight))
    return ndimage.gaussian_filter(np.asarray(image, float) / 255, blur)


def box(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


hsv = np.asarray(scene.convert("HSV"), float) / 255
hue, saturation, value = hsv[..., 0] * 360, hsv[..., 1], hsv[..., 2]

falls = shape(
    (1, [(1240, 388), (1378, 386), (1356, 494), (1222, 492)]),
    (1, [(1072, 510), (1240, 512), (1240, 574), (1062, 572)]),
    blur=3,
)

pond = shape(
    (1, [(540, 590), (650, 570), (1050, 570), (1320, 582), (1350, 594), (1470, 598), (1470, 615), (540, 615)]),
    blur=3,
)

# Leaves and petals are strongly coloured; rock, bark and the frame are not.
green = (hue > 58) & (hue < 160) & (saturation > 0.45) & (value > 0.3)
red = ((hue < 28) | (hue > 285)) & (saturation > 0.45) & (value > 0.4)
rows = np.arange(H)[:, None]
leafy = green | (red & (rows > 115))
regions = shape(
    (0.35, box(80, 0, 760, 112)),  # over the frame, which must stay still
    (1.0, box(80, 112, 895, 330)),
    (0.8, box(28, 240, 655, 500)),
    (1.0, box(285, 270, 495, 402)),
    (0.8, box(955, 318, 1150, 420)),
    (0.8, box(1245, 190, 1640, 360)),
    (0.8, box(1400, 395, 1640, 600)),
    (0.8, box(48, 455, 300, 600)),
    (0.9, box(35, 630, 1635, 770)),
    blur=9,
)
sway = ndimage.gaussian_filter(ndimage.binary_opening(leafy, iterations=1).astype(float), 5) * regions

# Fish swim in front of dim, distant plants but behind bright, near ones.
near = (value > 0.42) & ((saturation > 0.3) | (value > 0.5))
near = ndimage.binary_closing(near, iterations=3) & (rows > 626)
labels, count = ndimage.label(near)
sizes = ndimage.sum(near, labels, range(1, count + 1))
near = np.isin(labels, 1 + np.flatnonzero(sizes > 500))
near = ndimage.binary_fill_holes(near)
front = ndimage.gaussian_filter(near.astype(float), 1.0)

masks = np.stack([falls, sway, front, pond], axis=-1)
Image.fromarray((masks.clip(0, 1) * 255).astype(np.uint8), "RGBA").save("assets/masks.png")


def cutout(sheet, x0, y0, x1, y1):
    pixels = np.asarray(sheet.crop((x0, y0, x1, y1)), float) / 255
    # Drop the faint speckles around the edges and make the body fully solid.
    alpha = ((pixels[..., 3] - 0.35) / 0.5).clip(0, 1)
    labels, count = ndimage.label(alpha > 0)
    sizes = ndimage.sum(alpha > 0, labels, range(1, count + 1))
    alpha[labels != 1 + int(np.argmax(sizes))] = 0
    # Give see-through pixels the colour of the nearest solid one, so no fringe
    # shows up when the sprite is scaled down.
    nearest = ndimage.distance_transform_edt(alpha < 0.95, return_distances=False, return_indices=True)
    colour = pixels[..., :3][tuple(nearest)]
    image = Image.fromarray((np.dstack([colour, alpha]) * 255).astype(np.uint8), "RGBA")
    image.thumbnail((CELL - 12, CELL - 12), Image.LANCZOS)
    cell = np.zeros((CELL, CELL, 4), np.uint8)
    top, left = (CELL - image.height) // 2, (CELL - image.width) // 2
    padding = ((top, CELL - image.height - top), (left, CELL - image.width - left))
    small = np.asarray(image)
    cell[..., :3] = np.dstack([np.pad(small[..., c], padding, "edge") for c in range(3)])
    cell[..., 3] = np.pad(small[..., 3], padding)
    return cell


fish = Image.open(SOURCE + "fish.png").convert("RGBA")
butterflies = Image.open(SOURCE + "butterflies.png").convert("RGBA")
sprites = [
    cutout(fish, 20, 170, 700, 510),
    cutout(fish, 745, 135, 1455, 545),
    cutout(fish, 1515, 0, 2172, 715),
    # Centred on the body, so the wings can fold about the middle.
    cutout(butterflies, 547 - 495, 70, 547 + 495, 675),
    cutout(butterflies, 1630 - 500, 60, 1630 + 500, 695),
]
Image.fromarray(np.concatenate(sprites, axis=1), "RGBA").save("assets/sprites.png")
