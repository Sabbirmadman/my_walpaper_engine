"""Paints the dragonfly: colour, relief, gloss, and the net of wing veins. Run by dragonfly.py with the normal Python:
    python dragonfly_skin.py <folder for the pictures>
"""
import os
import sys

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.spatial import cKDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from dragonfly_shape import *

SIZE = 2048
PLACE = {   # part: left, top, right, bottom in the picture
    'thorax': (0, 0, 1240, 1040), 'eye': (1250, 0, 2048, 640), 'face': (1250, 650, 2048, 1040), 'abdomen': (0, 1050, 2048, 1650),
    'leg': (0, 1660, 2048, 1850), 'neck': (0, 1860, 400, 2040), 'claspers': (410, 1860, 810, 2040), 'skull': (820, 1860, 1220, 2040),
    'hair': (1230, 1860, 1330, 2040), 'dark': (1340, 1860, 1440, 2040), 'costa': (1450, 1860, 1650, 2040), 'ocelli': (1660, 1860, 1760, 2040),
    'stigma': (1770, 1860, 1870, 2040)}
EDGE = 5


def uv(part, s, t):
    """Place in the picture for a place on the part, v upwards."""
    x0, y0, x1, y1 = PLACE[part]
    return np.stack([(x0 + EDGE + s * (x1 - x0 - 2 * EDGE)) / SIZE, 1 - (y0 + EDGE + t * (y1 - y0 - 2 * EDGE)) / SIZE], -1)


def srgb(*c):
    return np.array(c, float)


rng = np.random.default_rng(11)


GRAIN = [1.0, 1.0]       # stretch of the picture on the part, so that spots come out round


def cloud(shape, size, seed):
    n = gaussian_filter(np.random.default_rng(seed).standard_normal(shape), (size * GRAIN[0], size * GRAIN[1]), mode='wrap')
    return n / n.std()


def mix(a, b, w):
    w = np.asarray(w)[..., None] if np.ndim(w) else w
    return a * (1 - w) + b * w


BLACK, BROWN = srgb(.105, .092, .082), srgb(.27, .19, .11)
GREEN, LIME, BLUE, PALE = srgb(.40, .49, .22), srgb(.55, .58, .31), srgb(.22, .41, .56), srgb(.43, .56, .60)


def paint_thorax(s, t, p):
    shape = s.shape
    cx, cz = np.sin(tau * t), -np.cos(tau * t)
    a, b, c = cloud(shape, 28, 1), cloud(shape, 7, 2), cloud(shape, 1.6, 3)
    col = mix(GREEN, LIME, np.clip(.42 + .22 * a + .3 * (cz < -.1) * bump(s, .5, .4), 0, 1))
    col = mix(col, srgb(.36, .42, .15), np.clip(.18 + .14 * b, 0, .5))
    # brown front with green shoulders, blue between the wings
    top = ramp(cz, .55, .85)
    col = mix(col, mix(BROWN, srgb(.40, .42, .18), np.clip(.55 + .25 * a, 0, 1)), top * (1 - ramp(s, .26, .36)) * .75)
    col = mix(col, mix(BLUE, PALE, np.clip(.4 + .25 * a, 0, 1)), ramp(cz, .70, .86) * ramp(s, .32, .40) * (1 - .6 * ramp(s, .9, 1)))
    trough = np.maximum.reduce([bump(s, at + .115, .020) * ramp(cz, .72, .9) for at in (.42, .68)] + [bump(s, .345, .016) * ramp(cz, .70, .86)]
                               + [.8 * bump(np.abs(cx), .52, .05) * bump(s, at, .09) * (cz > 0) for at in (.42, .68)])
    wob = .003 * a + .0006 * b
    line = np.zeros(shape)
    for q, wide in zip(SEAMS, (.0085, .0055, .0085)):
        line = np.maximum(line, (1 - ramp(np.abs(s - q + wob), wide * .6, wide * 1.7)) * ramp(np.abs(cx), .22, .5))
    line = np.maximum(line, (1 - ramp(np.abs(cx), .012, .03)) * (cz > 0) * (1 - ramp(s, .24, .3)))
    line = np.maximum(line, ramp(-cz, .80, .97) * .75)
    line = np.maximum(line, np.maximum(1 - ramp(s, .035, .06), ramp(s, .955, .975)))
    dark = np.clip(np.maximum(line, trough), 0, 1)
    col = mix(col, BLACK, dark * .94)
    spots = ramp(b + .5 * c, 2.0, 2.8) * (1 - dark)
    col = mix(col, BROWN, spots * .45) * (1 + .035 * c[..., None])
    # breathing hole on the side
    hole = np.hypot((s - .565) / .012, (np.abs(cx) - .93) / .05) < 1
    height = .006 * b + .0022 * c + .01 * a - .05 * line * ramp(np.abs(cx), .22, .5)
    pits = ramp(cloud(shape, 2.2, 5), 1.4, 2.4)
    height = height - .006 * pits - .10 * hole
    col = mix(col, BLACK, hole * .8)
    return col, height, np.clip(.50 + .07 * b * .5 + .08 * pits - .07 * dark, .3, .8)


def paint_abdomen(s, t, p):
    shape = s.shape
    i, q = ring(s)
    mm = q * LONG[i]
    cx, cz = np.sin(tau * t), -np.cos(tau * t)
    ang = np.abs(np.where(t > .5, 1 - t, t) * 2 - 1)            # 0 on the back, 1 below
    a, b, c = cloud(shape, 26, 21), cloud(shape, 6, 22), cloud(shape, 1.4, 23)
    blue = mix(BLUE, srgb(.29, .50, .63), np.clip(.45 + .25 * a, 0, 1))
    blue = mix(blue, PALE, ramp(ang, .40, .62) * .55)
    col = mix(blue, srgb(.42, .56, .34), np.where(i == 0, .8, np.where(i == 1, .35, 0)) * (1 - .5 * ramp(ang, .1, .3)))
    # The dark band on the back: narrow at the start of a ring, wider behind its cross line, and wide at its end
    wob = .010 * a + .0035 * b
    wide = .085 + .05 * ramp(q, .20, .33) - .035 * ramp(q, .36, .55) + .125 * ramp(q, .66, .97) + .03 * bump(q, .28, .05)
    wide = wide * np.array([1.2, .55, .85, 1, 1, 1, 1.05, 1.15, 1.2, 1.0])[i] + np.array([0, .0, 0, 0, 0, .005, .01, .02, .03, .05])[i]
    band = 1 - ramp(ang + wob, wide - .012, wide + .016)
    cross = bump(q, np.where(i == 1, .42, .30), np.where(i == 1, .035, .012)) * (1 - ramp(ang, .28, .42)) * (i > 0) * (i < 8)
    joint = np.maximum(1 - ramp(mm, .10, .26), ramp(mm, LONG[i] - .26, LONG[i] - .12) * .95) * (i > 0)
    low = ramp(ang + .5 * wob, .60 + .05 * np.sin(np.pi * q), .68 + .05 * np.sin(np.pi * q))
    fork = ramp(q, .72, 1.0) * bump(ang, .46, .055) * .85 * (i > 1)
    dark = np.clip(np.maximum.reduce([band, cross, joint, low * .88, fork * (1 - .3 * b.clip(0, 1))]), 0, 1)
    col = mix(col, mix(BLACK, srgb(.20, .16, .12), np.clip(.25 + .2 * b, 0, 1)), dark * .95)
    freckles = ramp(b + .4 * c, 1.7, 2.6) * (1 - dark)
    col = mix(col, srgb(.10, .20, .28), freckles * .5) * (1 + .03 * c[..., None])
    wrinkles = np.sin(mm * tau / .34 + 1.2 * b) * .0022 * (1 - ramp(np.abs(q - .5), .3, .5))
    height = .004 * b + .0016 * c + wrinkles - .05 * bump(q, np.where(i == 1, .42, .30), .010) * (i > 0) * (i < 8)
    return col, height, np.clip(.47 + .04 * b + .05 * freckles + .03 * dark, .3, .8)


def net(p, count, spread):
    """Facets of nearly even size on any rounded surface. Distance from each place to the edge of its facet, and its number."""
    flat = p.reshape(-1, 3)
    pick = flat[rng.choice(len(flat), count * 9)]
    area = pick[rng.random(len(pick)) < 1]
    seeds = area[:count].copy()
    tree_all = cKDTree(area)
    for _ in range(14):                     # settle into an even pattern
        near = cKDTree(seeds).query(area, workers=-1)[1]
        n = np.bincount(near, minlength=count)
        for k in range(3):
            seeds[:, k] = np.where(n > 0, np.bincount(near, area[:, k], count) / np.maximum(n, 1), seeds[:, k])
    d, i = cKDTree(seeds).query(flat, k=2, workers=-1)
    gap = np.linalg.norm(seeds[i[:, 0]] - seeds[i[:, 1]], axis=1)
    return ((d[:, 1] ** 2 - d[:, 0] ** 2) / (2 * gap + 1e-9)).reshape(p.shape[:-1]), i[:, 0].reshape(p.shape[:-1]), d[:, 0].reshape(p.shape[:-1])


def paint_eye(s, t, p):
    shape = s.shape
    z = (p[..., 2] - EYE[2]) / EYE_R[2]
    out = p[..., 0] / 4.8
    front = -(p[..., 1] - EYE[1]) / EYE_R[1]
    a, b = cloud(shape, 40, 31), cloud(shape, 8, 32)
    h = z + .12 * front + .03 * a
    col = mix(srgb(.45, .47, .20), srgb(.30, .42, .29), ramp(h, -.75, -.15))
    col = mix(col, srgb(.19, .37, .42), ramp(h, -.05, .45))
    col = mix(col, srgb(.25, .39, .52), ramp(h, .5, .95))
    # soft level stripes, and the dark spots that seem to look at you
    col = col * (1 - .10 * np.sin(h * 34 + .5 * a)[..., None] * (1 - ramp(h, .3, .6))[..., None])
    for y, x, r, much in ((.05, .35, .19, .65), (-.25, .52, .10, .4), (.34, .30, .10, .38), (.02, .72, .10, .35), (-.12, .05, .09, .3)):
        d = np.hypot((h - y), (front - x) * .9)
        col = mix(col, srgb(.07, .10, .10), much * (1 - ramp(d, r * .35, r)))
    edge, which, d = net(p, 26000, 0)
    shade = np.random.default_rng(3).normal(1, .035, 26000)[which]
    line = 1 - ramp(edge, .002, .010)
    col = col * shade[..., None] * (1 - .20 * line[..., None])
    rim = ramp(p[..., 1], -8.25, -7.75)
    col = mix(col, mix(BLACK, srgb(.45, .42, .18), bump(p[..., 1], -7.95, .1) * .6), rim)
    return col, -d ** 2 * 2.2, np.clip(.22 + .08 * line + .25 * rim, 0, 1)


def paint_face(s, t, p):
    shape = s.shape
    d = (p - [0, -11.7, -.95]) / [2.7, 1.95, 2.75]
    x, z = d[..., 0], d[..., 2]
    a, b, c = cloud(shape, 20, 41), cloud(shape, 5, 42), cloud(shape, 1.3, 43)
    col = mix(srgb(.53, .52, .27), srgb(.62, .58, .37), np.clip(.4 + .3 * a + .5 * ramp(-z, .2, .5), 0, 1))
    col = mix(col, srgb(.36, .43, .27), ramp(z, .22, .42) * .6)
    col = mix(col, srgb(.40, .47, .20), np.clip(.25 + .2 * b, 0, .6))
    line = np.maximum.reduce([bump(z, q, w) for q, w in ((.20, .014), (-.26, .011), (-.70, .016))])
    mark = np.maximum(ramp(z, .50, .60) * (1 - ramp(np.abs(x), .10 + .5 * (z - .5).clip(0), .20 + .6 * (z - .5).clip(0))), ramp(z, .74, .80))           # dark spot on the forehead
    lip = ramp(-z, .74, .82) * .85
    dark = np.clip(np.maximum.reduce([line * .7, mark, lip, .55 * bump(np.abs(x), .98, .10) * (z < .1)]), 0, 1)
    col = mix(col, BLACK, dark * .92) * (1 + .03 * c[..., None])
    pits = ramp(cloud(shape, 1.8, 44), 1.3, 2.2)
    return col, .004 * b + .0015 * c - .006 * pits - .04 * line, np.clip(.42 + .1 * pits, 0, 1)


def paint_leg(s, t, p):
    shape = s.shape
    b, c = cloud(shape, 5, 51), cloud(shape, 1.3, 52)
    col = mix(BLACK, srgb(.21, .155, .11), np.clip(.35 + .25 * b, 0, 1))
    col = mix(col, srgb(.48, .33, .15), (1 - ramp(s, .22, .33)) * .85 * np.clip(.8 + .15 * b, 0, 1))
    col = mix(col, srgb(.33, .37, .16), (1 - ramp(s, .07, .10)) * .8)
    return col * (1 + .05 * c[..., None]), .003 * b + .0015 * c, np.clip(.46 + .05 * b, .3, .7)


def plain(base, other, seed, rough):
    def fn(s, t, p):
        b, c = cloud(s.shape, 6, seed), cloud(s.shape, 1.3, seed + 1)
        return mix(base, other, np.clip(.4 + .3 * b, 0, 1)) * (1 + .04 * c[..., None]), .004 * b + .002 * c, np.full(s.shape, rough)
    return fn


def body(folder):
    color, rough = np.tile(BROWN, (SIZE, SIZE, 1)), np.full((SIZE, SIZE), .5)
    normal = np.tile([.5, .5, 1.], (SIZE, SIZE, 1))
    flat = lambda s, t: np.stack([s * 3, t * 3, 0 * s], -1)
    jobs = {'thorax': (thorax, paint_thorax), 'abdomen': (abdomen, paint_abdomen), 'eye': (eye, paint_eye), 'face': (face, paint_face),
            'leg': (lambda s, t: leg(2, s, t), paint_leg), 'neck': (neck, plain(srgb(.36, .36, .16), BROWN, 61, .55)),
            'claspers': (flat, plain(BLACK, BROWN, 63, .45)), 'skull': (skull, plain(srgb(.30, .31, .15), BLACK, 65, .5)),
            'hair': (flat, plain(srgb(.60, .56, .40), srgb(.42, .36, .22), 67, .6)), 'dark': (flat, plain(BLACK, BROWN, 69, .45)),
            'costa': (flat, plain(srgb(.60, .50, .18), srgb(.46, .36, .13), 71, .45)), 'ocelli': (flat, plain(srgb(.45, .30, .14), srgb(.6, .45, .25), 73, .2)),
            'stigma': (flat, plain(srgb(.42, .27, .13), srgb(.30, .19, .10), 75, .4))}
    for part, (shape, paint) in jobs.items():
        x0, y0, x1, y1 = PLACE[part]
        s = np.clip((np.arange(x1 - x0) + .5 - EDGE) / (x1 - x0 - 2 * EDGE), 0, 1)
        t = np.clip((np.arange(y1 - y0) + .5 - EDGE) / (y1 - y0 - 2 * EDGE), 0, 1)
        s, t = np.meshgrid(s, t)
        p = shape(s, t)
        # millimetres for each dot of the picture
        du, dv = (np.linalg.norm(np.gradient(p, axis=k), axis=-1) + 2e-3 for k in (1, 0))
        ratio = np.clip(np.sqrt(np.median(du) / np.median(dv)), .4, 2.5)
        GRAIN[:] = ratio, 1 / ratio
        c, h, r = paint(s, t, p)
        n = np.stack([-np.gradient(h, axis=1) / du, np.gradient(h, axis=0) / dv, np.ones_like(h)], -1)
        n[..., :2] = np.clip(n[..., :2], -1.2, 1.2)
        n /= np.linalg.norm(n, axis=-1, keepdims=True)
        box = np.s_[y0:y1, x0:x1]
        color[box], normal[box], rough[box] = c, n * .5 + .5, r
    save(folder, 'body-color', color)
    save(folder, 'body-normal', normal)
    save(folder, 'body-rough', np.stack([np.ones_like(rough), rough, 0 * rough], -1))


def save(folder, name, a, kind='jpg'):
    a = (np.clip(a, 0, 1) * 255 + .5).astype(np.uint8)
    Image.fromarray(a).save(os.path.join(folder, f'{name}.{kind}'), **({'quality': 95, 'subsampling': 0} if kind == 'jpg' else {}))


ROWS = {'fore': (0, 880), 'hind': (890, 2048)}
FAR = {'fore': (-1.6, 11.8), 'hind': (-1.6, 15.2)}         # b in mm at the first and last row


def wing_uv(name, a, b):
    y0, y1 = ROWS[name]
    b0, b1 = FAR[name]
    return np.stack([(12 + a * (SIZE - 24)) / SIZE, 1 - (y0 + (b - b0) / (b1 - b0) * (y1 - y0)) / SIZE], -1)


def wings(folder):
    color, alpha = np.zeros((SIZE, SIZE, 3)), np.zeros((SIZE, SIZE))
    normal, rough = np.tile([.5, .5, 1.], (SIZE, SIZE, 1)), np.full((SIZE, SIZE), .3)
    for name, (y0, y1) in ROWS.items():
        L = WING[name]['long']
        b0, b1 = FAR[name]
        col_a = np.clip((np.arange(SIZE) + .5 - 12) / (SIZE - 24), 0, 1)
        a, b = np.meshgrid(col_a, b0 + (np.arange(y1 - y0) + .5) / (y1 - y0) * (b1 - b0))
        x = a * L
        lines = veins(name, col_a)
        front, back = edges(name, col_a)
        where = np.where([on for on, *_ in lines], [at for _, at, *_ in lines], np.nan)         # vein, column
        # which long vein lies just in front of each place
        above = np.zeros(a.shape, int)
        best = np.full(a.shape, -np.inf)
        solid = np.zeros(a.shape)
        for k, (on, at, thick, _, _) in enumerate(lines):
            row = np.where(on, at, np.nan)[None]
            ok = (b >= row) & (row > best)
            above[ok] = k
            best = np.where(ok, np.broadcast_to(row, a.shape), best)
            slope = np.gradient(at, L / (SIZE - 24))
            far = np.abs(b - row) / np.sqrt(1 + np.minimum(slope, 6) ** 2)
            thick = np.broadcast_to(thick, col_a.shape)[None]
            solid = np.maximum(solid, np.where(np.isnan(far), 0, 1 - ramp(far, thick * .75, thick * 1.35 + .012)))
        rear = np.abs(b - back[None]) / np.sqrt(1 + np.minimum(np.abs(np.gradient(back, L / (SIZE - 24))), 6) ** 2)
        solid = np.maximum(solid, 1 - ramp(rear, .035, .085))
        # Cells. Between two long veins lie one or more rows of them; one row gives plain cross veins.
        net_, cell = np.zeros(a.shape), np.zeros(a.shape)
        dome = np.zeros(a.shape)
        base = np.random.default_rng(5 if name == 'fore' else 6)
        for k in range(len(lines)):
            seeds, xs = [], .4
            while xs < L:
                j = min(int(xs / L * (SIZE - 24) + 12), SIZE - 1)
                size = (1.75 - .5 * xs / L if k < 2 else 1.45 - .45 * xs / L if k == 2 else .98 - .12 * xs / L) * (1 if name == 'fore' else 1.05)
                if not np.isnan(where[k, j]):
                    below = np.where(np.isnan(where[:, j]) | (where[:, j] <= where[k, j] + 1e-6), np.inf, where[:, j]).min()
                    top, low = where[k, j], min(below, back[j])
                    rows = max(1, int(round((low - top) / (size * .92)))) if k > 2 else 1
                    for r in range(rows):
                        shake = base.normal(0, .10, 2) * size * (rows > 1 or .5)
                        seeds.append((xs + (r % 2) * size * .5 + shake[0], top + (r + .5) * (low - top) / rows + shake[1] * (rows > 1)))
                xs += size
            pick = (above == k) & (b >= front[None]) & (b <= back[None])
            if len(seeds) < 3 or not pick.any():
                continue
            seeds = np.array(seeds)
            q = np.stack([x[pick], b[pick]], 1)
            d, i = cKDTree(seeds).query(q, k=2, workers=-1)
            gap = np.linalg.norm(seeds[i[:, 0]] - seeds[i[:, 1]], axis=1)
            e = (d[:, 1] ** 2 - d[:, 0] ** 2) / (2 * gap)
            half = .036 if k < 3 else .025
            net_[pick] = 1 - ramp(e, half * .6, half * 1.7)
            cell[pick] = np.random.default_rng(k).random(len(seeds))[i[:, 0]]
            dome[pick] = np.minimum(e, .35)
        inside = ramp(b, front[None] - .10, front[None] + .02) * (1 - ramp(b, back[None] - .01, back[None] + .05))
        # wing mark near the tip, between the first and third vein
        m0, m1 = (.82, .895) if name == 'fore' else (.805, .885)
        R = where[2][None]
        mark = ramp(a, m0 - .002, m0 + .002) * (1 - ramp(a, m1 - .002, m1 + .002)) * (b > front[None]) * (b < R)
        vein = np.maximum(solid, net_ * .95)
        near = gaussian_filter(vein, 5)
        c1 = mix(srgb(.24, .17, .11), srgb(.115, .09, .07), ramp(a, .0, .35))
        c1 = mix(c1, srgb(.62, .50, .17), (1 - ramp(b - front[None], .12, .26)) * (1 - ramp(a, .95, .995)) * .9)       # yellow front edge
        film = mix(srgb(.66, .66, .56), srgb(.62, .55, .34), np.clip(.35 * bump(a, .45, .35) + .8 * (1 - ramp(a, 0, .07)) + .25 * (cell - .5), 0, 1))
        c = mix(film, c1, vein)
        c = mix(c, mix(srgb(.45, .29, .13), srgb(.35, .22, .10), ramp(b - front[None], .2, .9)), mark * (1 - .6 * vein))
        clear = .085 + .05 * near + .05 * (1 - ramp(a, 0, .1)) + .025 * (cell - .5)
        al = np.maximum(clear + (.97 - clear) * vein, mark * .93)
        color[y0:y1] = c
        alpha[y0:y1] = al * inside
        # every cell is a tiny cushion, the veins stand out: this breaks up the reflections
        tiltx, tilty = ((np.random.default_rng(77 + j).random(4096)[(cell * 4095).astype(int)] - .5) * .07 for j in (0, 1))
        h = .012 * vein + .05 * dome ** 2
        px, py = L / (SIZE - 24), (b1 - b0) / (y1 - y0)
        n = np.stack([-np.gradient(gaussian_filter(h, .7), px, axis=1) + tiltx * (1 - vein), np.gradient(gaussian_filter(h, .7), py, axis=0) + tilty * (1 - vein), np.ones_like(h)], -1)
        n /= np.linalg.norm(n, axis=-1, keepdims=True)
        normal[y0:y1] = n * .5 + .5
        rough[y0:y1] = .33 + .52 * np.maximum(near.clip(0, .5) * 1.2, vein) + .3 * mark
    edge = gaussian_filter(color * (alpha > .02)[..., None], (6, 6, 0)) / (gaussian_filter((alpha > .02) * 1., 6)[..., None] + 1e-4)
    color = np.where((alpha > .02)[..., None], color, edge)
    save(folder, 'wing-color', np.dstack([color, alpha]), 'png')
    save(folder, 'wing-normal', normal)
    save(folder, 'wing-rough', np.stack([np.ones_like(rough), rough, 0 * rough], -1))


if __name__ == '__main__':
    from concurrent.futures import ProcessPoolExecutor
    with ProcessPoolExecutor(2) as pool:
        for job in [pool.submit(body, sys.argv[1]), pool.submit(wings, sys.argv[1])]:
            job.result()
    print('PAINTED', sys.argv[1])
