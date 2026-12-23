"""Stronger colours for the neon tetra, the monarch and the dragonfly, so that they stand out in the terrarium. Only the colour pictures
change. Shape, skeleton, movements, shine and relief stay as they are.

    boost(material, (hue, width, colour, light, turn), ...)

Each rule is for one colour. hue and width: in degrees around the colour circle (red 30, orange 60, green 130, blue 240).
colour: how many times stronger. light: 0 leaves the brightness, 1 is much brighter.
turn: degrees to move the hue, may be left out. Black, grey and white stay as they are,
and so does the fine pattern: no colour is driven so far that it turns into one flat patch.
"""
import os
import tempfile

import bpy
import numpy as np

M1 = np.array([[.4122214708, .5363325363, .0514459929], [.2119034982, .6806995451, .1073969566], [.0883024619, .2817188376, .6299787005]])
M2 = np.array([[.2104542553, .7936177850, -.0040720468], [1.9779984951, -2.4285922050, .4505937099], [.0259040371, .7827717662, -.8086757660]])
KEEP = .96      # a colour that is already as strong as it can be keeps at least this share when it is made brighter
N1, N2 = np.linalg.inv(M1), np.linalg.inv(M2)


def to_lab(c):
    c = np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
    return np.cbrt(c @ M1.T) @ M2.T


def from_lab(lab):
    return (lab @ N2.T) ** 3 @ N1.T


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def strongest():
    """Table of the strongest colour a screen can show, for each brightness (257 steps) and hue (361). No channel reaches zero."""
    L, h = np.meshgrid(np.linspace(0, 1, 257), np.radians(np.arange(361)), indexing='ij')
    L, way = L.ravel(), np.stack([np.cos(h.ravel()), np.sin(h.ravel())], 1)
    lo, hi = np.zeros(len(L)), np.full(len(L), .5)
    for _ in range(14):
        mid = (lo + hi) / 2
        rgb = from_lab(np.concatenate([L[:, None], way * mid[:, None]], 1))
        ok = (rgb.min(1) >= .0015) & (rgb.max(1) <= 1)
        lo, hi = np.where(ok, mid, lo), np.where(ok, hi, mid)
    return lo.reshape(257, 361)


TABLE = strongest()


def limit(L, hue):
    x, y = np.clip(L, 0, 1) * 256, hue % 360
    i, j = np.minimum(x.astype(int), 255), np.minimum(y.astype(int), 359)
    x, y = x - i, y - j
    return (TABLE[i, j] * (1 - x) + TABLE[i + 1, j] * x) * (1 - y) + (TABLE[i, j + 1] * (1 - x) + TABLE[i + 1, j + 1] * x) * y


def stronger(c, rules):
    """c: rows of red, green, blue from 0 to 1, as in the picture."""
    lab = to_lab(c)
    L, C = lab[:, 0], np.hypot(lab[:, 1], lab[:, 2])
    hue = np.degrees(np.arctan2(lab[:, 2], lab[:, 1])) % 360
    light, gain, shift = np.zeros(len(L)), np.zeros(len(L)), np.zeros(len(L))
    for h, width, colour, bright, *turn in rules:
        near = smooth(1.5 - np.abs((hue - h + 180) % 360 - 180) / width) * smooth((C - .025) / .06)
        light += near * bright
        gain += near * (colour - 1)
        shift += near * (turn[0] if turn else 0)
    touched = np.clip((light + np.abs(gain)) * 20, 0, 1)[:, None]
    hue += shift
    want = C * (1 + gain)
    # As much brighter as asked, but only while the colour can stay strong. Without this, orange turns to salmon and blue to white.
    lo, hi = np.zeros(len(L)), np.ones(len(L))
    for _ in range(9):
        mid = (lo + hi) / 2
        ok = limit(1 - (1 - L) ** (1 + light * mid), hue) >= np.minimum(want, C * KEEP)
        lo, hi = np.where(ok, mid, lo), np.where(ok, hi, mid)
    new = 1 - (1 - L) ** (1 + light * lo)
    top = limit(new, hue)
    knee = .85 * top      # ease towards the limit instead of hitting it
    want = np.where(want > knee, knee + (top - knee) * np.tanh((want - knee) / np.maximum(top - knee, 1e-6)), want)
    way = np.stack([np.cos(np.radians(hue)), np.sin(np.radians(hue))], 1)
    rgb = np.clip(from_lab(np.concatenate([new[:, None], way * want[:, None]], 1)), 0, 1)
    rgb = np.where(rgb <= .0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - .055)
    return c + (rgb - c) * touched


done = {}


def boost(material, *rules):
    bsdf = next(n for n in bpy.data.materials[material].node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
    node = bsdf.inputs['Base Color'].links[0].from_node
    old = node.image
    if old.name in done:
        node.image = done[old.name]
        return
    w, h = old.size
    px = np.empty(w * h * 4, np.float32)
    old.pixels.foreach_get(px)
    px = px.reshape(-1, 4)
    see = old.file_format == 'PNG'
    for i in range(0, len(px), 1 << 20):
        px[i:i + (1 << 20), :3] = stronger(px[i:i + (1 << 20), :3].astype(float), rules)
    new = bpy.data.images.new('strong', w, h, alpha=see)
    new.pixels.foreach_set(px.ravel())
    name, new.file_format = old.name, 'PNG' if see else 'JPEG'
    path = os.path.join(tempfile.mkdtemp(), name.split('.')[0] + ('.png' if see else '.jpg'))
    new.save(filepath=path, quality=95)
    node.image = bpy.data.images.load(path)
    node.image.alpha_mode = old.alpha_mode
    node.image.pack()
    os.remove(path)
    bpy.data.images.remove(new)
    old.name = name + ' calm'
    node.image.name = name
    done[name] = node.image


RULES = {
    'fish': {'Prismatic scales': [(28, 40, 1.5, .65, 1), (225, 60, 1.5, .25, 3), (95, 30, 1.35, .3)],
             'Iris.001': [(235, 50, 1.4, .2)]},
    'butterfly': {'Monarch scales': [(60, 38, 1.4, .17, -5)]},
    'dragonfly': {'Body': [(125, 45, 1.6, .6, 9), (240, 60, 1.6, .45), (60, 20, 1.4, .3)],
                  'Hair': [], 'Forewing': [(80, 30, 1.5, .1)], 'Hindwing': []}}


def boost_all(animal):
    for material, rules in RULES[animal].items():
        boost(material, *rules)
