"""Plants from the time of the dinosaurs that still live today: horsetails, ferns, cycads, tree ferns, monkey-puzzle trees,
and a fallen trunk. Shapes and colours follow photos of living ones. Every maker gives a picture and the parts a, b, c."""
from math import cos, pi, radians, sin, tau

import numpy as np

from grove_kit import LEVEL, Part, Picture, Z, curve, fewer, hash3, mix, noise, ramp, rgb, turn, unit


# ---- painting

def flat(x, y, k=0.):
    return np.stack([x, y, 0 * x + k], -1)


def feather(L, W, pairs, slope, outline, wide, dark, light, stalk, bow=0., lobes=None, start=.06, rib=.0016, seed=1, gloss=0., foot=(.36, .25, .15), cut=.62, point=None):
    """A leaf with leaflets on both sides of its stalk. slope: how much the leaflets point forward. outline(s): how long they
    are along the leaf, 0 to 1. wide: half the width of a leaflet. lobes: the distance between the notches in it, cut: how deep they are. point: leaflets that end in a point."""
    step = L * (1 - start) / pairs

    def look(x, y):
        v = y - W / 2
        r, side = np.abs(v), v > 0
        run = slope * r + bow * r * r / W
        lean = 1 / np.hypot(1, slope)
        k0 = np.floor((x - L * start - run) / step - .5 * side)
        high, colour = np.full(x.shape, -1.), np.zeros((*x.shape, 3))
        n = noise(flat(x, y), 1.8 / W, seed, 3)
        for dk in (0, 1):
            k = k0 + dk
            at = L * start + (k + .5 * side) * step
            s = at / L
            uneven = hash3(k, side * 1., 0, seed)
            long_ = np.maximum(outline(np.clip(s, 0, 1)), 1e-3) * W / 2 * (.84 + .16 * uneven)
            q = r / long_
            d = (x - at - run) * lean + (uneven - .5) * .10 * step * q
            w = wide * (np.clip(1 - q ** 3.2, 0, 1) ** .6 if point is None else np.clip(1 - q, 0, 1) ** point) * np.clip(.62 + 3 * q, 0, 1)
            fold = 0
            if lobes:
                size = lobes * (1 - .35 * q)
                e = np.abs(((r / lean - np.abs(d) * .55) / size) % 1 - .5) * 2
                w = w * (1 - cut * e ** 3)
                fold = e
            inside = (np.abs(d) < w) & (q < 1) & (at > L * start * .5) & (s < 1)
            top = np.where(inside, 1 - np.abs(d) / np.maximum(w, 1e-9), -1)
            tone = mix(dark, light, np.clip(.25 + .5 * n + .35 * (uneven - .5) + .28 * q * q + .15 * s, 0, 1))
            tone = tone * (1 - .22 * np.asarray(fold) ** 2 * (lobes is not None))[..., None]
            tone = mix(tone, light * 1.12, .55 * np.clip(1 - np.abs(d) / (wide * .16), 0, 1) * (q < .92))
            tone = tone + gloss * (np.clip(1 - np.abs(d / wide - .35) * 3, 0, 1))[..., None]
            take = top > high
            high, colour = np.where(take, top, high), np.where(take[..., None], tone, colour)
        w = rib * (1.15 - .8 * x / L) * (1 + 1.1 * np.exp(-x / (.045 * L)))      # its foot is wider
        on = (r < w) & (x < L * .985)
        colour = np.where(on[..., None], mix(mix(foot, stalk, ramp(x / L, .03, .16)), light, ramp(x / L, .15, .9)) * (1.1 - .3 * (r / w) ** 2)[..., None], colour)
        return colour, (high > 0) | on, np.where(on, .0016, .0011 * np.maximum(high, 0) ** .7)
    return look


def husks(around, rows, size, colours, dark, seed=2, spread=.36, long_=1.7):
    """Bark of old leaf feet that lie over each other like tiles. x runs up the trunk, y around it, and it closes in itself."""
    L, W = size

    def look(x, y):
        u, v = x / L * rows, y / W * around
        high, colour = np.full(x.shape, 0.), np.broadcast_to(dark, (*x.shape, 3)).copy()
        colour = colour * (.6 + .9 * noise(flat(x * .35, y), 9 / L * 4, seed, 3))[..., None]
        for di in (0, 1, 2):
            i = np.floor(u) - di
            for dj in (-1, 0, 1):
                j = np.floor(v - .5 * (i % 2)) + dj
                name = hash3(i % rows, j % around, 0, seed)
                b = v - (j + .5 + .5 * (i % 2)) - .25 * (hash3(i % rows, j % around, 1, seed) - .5)
                a = (u - i) / (long_ * (.8 + .4 * name))
                w = spread * np.clip(1 - a, 0, 1) ** .55
                inside = (np.abs(b) < w) & (a > 0) & (a < 1)
                top = np.where(inside, .25 + a * .75 + .2 * (1 - (b / np.maximum(w, 1e-6)) ** 2) + .02 * name, -1)
                c = mix(colours[0], colours[1], np.clip(name * .8 + .35 * a, 0, 1)) * (.62 + .5 * a + .25 * noise(flat(x * .2, y, 3), 60 / L, seed + 1, 2) - .3 * np.abs(b) / np.maximum(w, 1e-6) * .6)[..., None]
                take = top > high
                high, colour = np.where(take, top, high), np.where(take[..., None], c, colour)
        return colour, 1, .012 * high
    return look


# ---- lines

def arch(base, around, rise, length, bend, n=8, power=1.25, curl=0.):
    """A line that leaves the base upwards and bows over. Angles in degrees."""
    s = np.linspace(0, 1, 40)
    e = np.radians(rise - bend * s ** power)
    a = radians(around) + np.radians(curl) * s ** 2
    d = np.stack([np.cos(e) * np.cos(a), np.cos(e) * np.sin(a), np.sin(e)], -1) * length / 39
    P = np.vstack([[0, 0, 0], np.cumsum((d[1:] + d[:-1]) / 2, axis=0)]) + base
    k = np.linspace(0, 39, n + 1)
    return np.stack([np.interp(k, np.arange(40), P[:, i]) for i in range(3)], -1)


def sideways(around, twist=0.):
    a = radians(around)
    return np.array([-sin(a), cos(a), twist])


def crozier(p, base, around, rise, stem, size, thick, rect, turns=1.6, sides=4, parts=13, lean=None):
    """A young fern leaf, still rolled up like a snail."""
    a = radians(around)
    out = np.array([cos(a), sin(a), 0])
    e = np.radians(np.linspace(rise, 88, 5))
    line = np.vstack([[0, 0, 0], np.cumsum(np.stack([np.cos(e), np.sin(e)], -1)[:4] * stem / 4, axis=0) @ np.stack([out, Z])])
    t = np.linspace(0, 1, parts)
    r = size * (1 - .80 * t ** .8)
    f = pi - t * turns * tau
    roll = np.stack([r * np.cos(f), r * np.sin(f)], -1)
    roll = roll - roll[0]
    P = np.vstack([line, line[-1] + roll[1:] @ np.stack([out, Z])]) + base
    k = np.linspace(0, 1, len(P))
    p.tube(P, thick * np.where(k < .3, 1, 1 - .62 * (k - .3) / .7), sides, rect, lean=lean, first=np.cross(out, Z))


# ---- plants

def ferns():
    LEAF, WIDE, ROLL = (0, 0, 512, 170), (0, 170, 512, 440), (0, 440, 512, 512)
    p = Picture('ferns', True)
    p.rough, p.green = .55, (84, 118, 42)
    # the leaf of a male fern, longest a little above its middle, and a broad one like bracken
    p.paint(LEAF, (.36, .12), feather(.36, .12, 27, .28, lambda s: np.clip(s / .42, 0, 1) ** .55 * np.clip((1.03 - s) / .62, 0, 1) ** .85, 0.0050,
                                      rgb('2f6a1c'), rgb('86bf45'), rgb('8a8a3c'), bow=.35, lobes=.0062, rib=.0017, seed=3))
    p.paint(WIDE, (.30, .16), feather(.30, .16, 19, .42, lambda s: np.clip(s / .16, 0, 1) ** .6 * np.clip((1.02 - s) / .84, 0, 1) ** .9, .0070,
                                      rgb('3b7a20'), rgb('9ccf4e'), rgb('97a045'), bow=.5, lobes=.0085, rib=.0017, seed=8, start=.14))

    def roll(x, y):     # brown scales on a green stem, and folded leaflets towards the end
        n, m = noise(flat(x, y * 3), 60, 4, 3), noise(flat(x * .4, y * 2), 220, 6, 2)
        c = mix(mix(rgb('5f7f2c'), rgb('93b14a'), n), mix(rgb('7a4520'), rgb('c98a4a'), m), np.clip(ramp(m + .25 * n, .55, .75) + .35 * ramp(x, .1, .25), 0, 1))
        k = np.abs((x * 130 + .5 * n) % 1 - .5) * ramp(x, .14, .22)
        return c * (1 - .28 * k)[..., None], 1, .002 * m + .003 * (.5 - k)
    p.paint(ROLL, (.36, .05), roll)
    parts = {}

    def crown(seed, fronds, length, rise, bend, rect, ratio, young=0, base=.012):
        q = Part(seed)
        r = q.r
        for k in range(fronds):
            a = k * 137.5 + r.normal(0, 12)
            f = k / fronds
            l = length * r.uniform(.72, 1.1) * (1 - .22 * f)
            q.leaf_tint(max(0, .5 - 1.6 * f) * r.random())
            up = rise + (84 - rise) * f ** 1.3 + r.normal(0, 4)
            start = np.array([cos(radians(a)), sin(radians(a)), 0]) * base * (1.2 - f) - [0, 0, .004]
            q.strip(arch(start, a, up, l, bend * r.uniform(.85, 1.15), 6, 1.35, r.normal(0, 14)), sideways(a, r.normal(0, .16)), l * ratio, rect,
                    2, sag=r.uniform(.08, .2), lean=(0, 0, .6), flip=r.random() < .5, root=(Z, (.55, .45, .36)))
        q.tint = np.ones(3)
        for k in range(young):
            a = r.random() * 360
            crozier(q, np.array([cos(radians(a)), sin(radians(a)), 0]) * base * .4 * (k > 0) - [0, 0, .004], a, 74, r.uniform(.05, .10), .013, .0042, ROLL)
        return q
    parts['a'] = crown(1, 27, .39, 46, 84, LEAF, .27, 3)
    parts['b'] = crown(2, 24, .31, 32, 62, WIDE, .44, 2)
    c = Part(5)         # spring: young leaves still rolled up, a few half open
    for k in range(5):
        a = k * 74 + c.r.normal(0, 12)
        crozier(c, np.array([cos(radians(a)), sin(radians(a)), 0]) * .021 - [0, 0, .004], a, 70 + c.r.normal(0, 5), c.r.uniform(.07, .17), c.r.uniform(.015, .021), .0056, ROLL, turns=1.7, sides=5, parts=17)
    for k in range(7):
        a = k * 51 + 20 + c.r.normal(0, 10)
        l = c.r.uniform(.12, .20)
        c.leaf_tint()
        c.strip(arch(np.array([cos(radians(a)), sin(radians(a)), 0]) * .036 - [0, 0, .004], a, 62, l, 80, 6, 2.2), sideways(a, c.r.normal(0, .2)), l * .28, LEAF, 2, sag=.2, lean=(0, 0, .9))
    parts['c'] = c
    return p, parts, dict(shade=.62, far=.2, leaf=.5)


def cycad():
    LEAF, BARK, CONE, STEM = (0, 0, 512, 180), (0, 180, 300, 400), (300, 180, 512, 400), (0, 400, 512, 440)
    p = Picture('cycad', True)
    p.rough, p.green = .42, (66, 104, 40)
    p.paint(LEAF, (.46, .15), feather(.46, .15, 44, .70, lambda s: np.clip((s + .02) / .24, 0, 1) ** .5 * np.clip((1.0 - s) / .55, 0, 1) ** .62, .0026,
                                      rgb('1f5a22'), rgb('6fae3c'), rgb('a9b356'), bow=.7, rib=.0022, seed=5, start=.07, gloss=.05))
    p.paint(BARK, (.24, .38), husks(9, 8, (.24, .38), (rgb('54463a'), rgb('8f8069')), rgb('231c16'), seed=3, spread=.52, long_=1.35))
    p.paint(CONE, (.16, .16), husks(12, 9, (.16, .16), (rgb('b9792f'), rgb('e9b765')), rgb('6e431c'), seed=9, spread=.5, long_=1.2))
    p.paint(STEM, (.4, .03), lambda x, y: (mix(rgb('6f7a35'), rgb('a9b356'), noise(flat(x, y * 4), 40, 2)), 1, 0 * x))

    def plant(seed, trunk, radius, lean_, fronds, length, low, cone=0.):
        q = Part(seed)
        r = q.r
        top = np.array([lean_, 0, trunk])
        line = curve([[0, 0, -.012], [lean_ * .25, 0, trunk * .5], top], 5 if trunk > .15 else 4)
        q.tube(line, radius * np.linspace(1.08, .92, len(line)), 9, BARK, lump=lambda i, f: 1 + .07 * np.sin(3 * f + i) + .05 * np.sin(5 * f - 2 * i), wood=True)
        # the top of the trunk closes
        q.tube([top, top + [0, 0, radius * .5], top + [0, 0, radius * .62]], [radius * .92, radius * .55, .002], 9, BARK, wood=True)
        for k in range(fronds):
            f = k / fronds
            a = k * 137.5 + r.normal(0, 7)
            up = low + (80 - low) * f ** 1.15 + r.normal(0, 4)
            l = length * (1 - .25 * f) * r.uniform(.82, 1.08)
            q.leaf_tint(max(0, .6 - 2.2 * f) * r.random(), .11)
            start = top + np.array([cos(radians(a)), sin(radians(a)), 0]) * radius * (.86 - .5 * f) + [0, 0, radius * .42 * f]
            q.strip(arch(start, a, up, l, 44 * r.uniform(.7, 1.3), 5, 1.5, r.normal(0, 8)), sideways(a, r.normal(0, .14)), l * .27, LEAF,
                    2, sag=-.24, lean=(0, 0, .6), flip=r.random() < .5, root=((cos(radians(a)), sin(radians(a)), .5), (.62, .46, .36)))
        q.tint = np.ones(3)
        if cone:
            h = np.array([0, .25, .6, .85, 1]) * cone
            q.tube(top + np.stack([0 * h, 0 * h, h + radius * .45], -1), np.array([.7, 1, .9, .55, .08]) * cone * .24, 8, CONE)
        return q
    return p, dict(a=plant(1, .16, .062, .0, 46, .45, -14), b=plant(2, .40, .058, .07, 44, .42, -30), c=plant(4, .09, .070, 0., 40, .43, 0, cone=.19)), dict(shade=.66, far=.28, leaf=.42)


def horsetails():
    CANE, WHORL, SIDE, PALE = (0, 0, 512, 60), (0, 72, 230, 302), (0, 310, 512, 490), (240, 72, 512, 120)
    p = Picture('horsetails', True)
    p.rough, p.green = .5, (92, 130, 52)

    def cane(nodes, dark, light, ring, L):
        def look(x, y):
            u = (x / L * nodes) % 1
            n = noise(flat(x, y * 2), 30, 3, 3)
            ribs = np.abs((y / .02 * 9) % 1 - .5) * 2
            c = mix(dark, light, np.clip(.3 + .5 * n + .25 * x / L - .25 * ribs, 0, 1))
            tooth = .10 + .03 * np.abs((y / .02 * 9) % 1 - .5) * 2
            c = np.where((u < tooth)[..., None], mix(ring, ring * .9, n), c)
            c = np.where(((u < .022) | ((u > tooth - .018) & (u < tooth + .004)))[..., None], rgb('2a2418'), c)
            return c, 1, .0008 * ribs + .0016 * (u < tooth)
        return look
    p.paint(CANE, (.7, .02), cane(9, rgb('2f5a22'), rgb('7fa043'), rgb('c9c79a'), .7))
    p.paint(PALE, (.5, .02), cane(12, rgb('8fae62'), rgb('d6dfae'), rgb('8a7a4a'), .5))
    needle = rgb('3f8a2a'), rgb('9ad653')

    def whorl(x, y):
        u, v = x - .08, y - .08
        r, f = np.hypot(u, v), np.arctan2(v, u) / tau * 34
        k = np.round(f)
        name = hash3(k % 34, 0, 0, 4)
        off = np.abs(f - k - .25 * (name - .5) * (r / .08)) * tau / 34 * r
        w, end = .00105 * (1.15 - .4 * r / .08), .079 * (.78 + .22 * name)
        joint = (r * 85 + name) % 1
        c = mix(needle[0], needle[1], np.clip(.2 + .6 * r / .08 + .4 * (name - .5), 0, 1)) * np.where(joint < .12, .62, 1)[..., None]
        core = r < .0055
        return np.where(core[..., None], rgb('6b6438'), c), ((off < w) & (r < end)) | core, .001 * np.clip(1 - off / w, 0, 1)
    p.paint(WHORL, (.16, .16), whorl)

    def side(x, y):         # the whole shoot from the side: whorls of thin branches that rise and bow
        v = np.abs(y - .09)
        long_, high, colour = .5, np.zeros(x.shape), np.zeros((*x.shape, 3))
        for k in range(17):
            at = .035 + k * .0275
            reach = .086 * np.clip(at / .10, .35, 1) * np.clip((.52 - at) / .30, .10, 1) ** .8
            for j, (share, rise) in enumerate(((1, .42), (.86, .72), (.62, 1.15), (.93, .16))):
                name = hash3(np.where(y > .09, 1., 0.), k, j, 7)
                e = reach * share * (.85 + .2 * name)
                q = np.clip(v / e, 0, 1.2)
                line = at + v * (rise + .25 * (name - .5)) + .012 * q * q
                d = np.abs(x - line) / np.hypot(1, rise)
                on = (d < .00080) & (q < 1)
                colour = np.where(on[..., None], mix(needle[0], needle[1], np.clip(.15 + .7 * q + .3 * (name - .5), 0, 1)) * np.where((v * 90 + name) % 1 < .1, .65, 1)[..., None], colour)
                high = np.maximum(high, on)
        stem = v < .0022 * (1.2 - x / long_)
        return np.where(stem[..., None], rgb('b9c58a'), colour), (high > 0) | (stem & (x < .485)), .001 * high
    p.paint(SIDE, (.5, .18), side)
    parts = {}

    def canes(q, count, spread, high):
        r = q.r
        for k in range(count):
            a, d = k * 2.39996, spread * ((k + .5) / count) ** .5
            b = np.array([d * cos(a), d * sin(a), -.006]) + [*r.normal(0, .006, 2), 0]
            h = high * r.uniform(.55, 1.0) * (1 - .25 * d / spread)
            lean = np.array([cos(a), sin(a), 0]) * (.04 + .20 * d / spread) * h + np.append(r.normal(0, .03, 2) * h, 0)
            q.leaf_tint(max(0, r.random() - .7) * 2, .16)
            u = r.uniform(0, .25)
            if LEVEL[0] == 2 and k % 2:
                continue
            box = (int(u * 512), 1, int(min(1, u + h / .7) * 512), 59)
            q.tube([b, b + lean * .3 + [0, 0, h * .5], b + lean + [0, 0, h]], [.0066, .0058, .0034], 3, box, lean=(cos(a) * .3, sin(a) * .3, .3))

    def shoot(q, at, h, wide, whorls=11):
        r = q.r
        tilt = np.append(r.normal(0, .07, 2), 1) * h
        b = np.array([*at, -.006])
        line = np.stack([b, b + tilt * [.3, .3, .5], b + tilt])
        q.tint = np.ones(3)
        q.tube(line, [.0046, .0036, .0010], 3, PALE)
        q.leaf_tint(0, .10)
        spin = r.random() * 180
        for k in (0, 90):
            q.strip(line, sideways(spin + k), wide * 2.1, SIDE, 1, lean=(0, 0, .8))
        for k in range(whorls):
            s = .04 + .92 * k / whorls
            c = np.array([np.interp(s, [0, .5, 1], line[:, i]) for i in range(3)])
            reach = wide * np.clip(s / .2, .62, 1) * np.clip((1.06 - s) / .62, .12, 1) ** .8
            f = np.arange(6) / 6 * tau + r.random() * tau
            V = np.vstack([c, c + np.stack([np.cos(f), np.sin(f), 0 * f + .42 + r.normal(0, .06)], -1) * reach])
            UV = np.vstack([[0, 0], np.stack([np.cos(f), np.sin(f)], -1) * 1.0]) * 114 + [115, 187]
            if LEVEL[0] == 0 or (k % 3 > 0) == (LEVEL[0] == 1):
                q.add(V, [(0, 1 + i, 1 + (i + 1) % 6) for i in range(6)], UV, lean=(0, 0, .9))
    a = Part(1)
    canes(a, 88, .13, .70)
    b = Part(2)
    for k in range(12):
        d, f = .165 * ((k + .3) / 12) ** .5, k * 2.39996
        shoot(b, (d * cos(f), d * sin(f)), b.r.uniform(.34, .56) * (1 - .8 * d), b.r.uniform(.062, .085))
    c = Part(3)
    for k in range(6):
        d, f = .10 * ((k + .3) / 6) ** .5, k * 2.39996
        shoot(c, (d * cos(f), d * sin(f)), c.r.uniform(.22, .40), c.r.uniform(.05, .07), 10)
    canes(c, 42, .12, .46)
    return p, dict(a=a, b=b, c=c), dict(shade=.6, far=.2, leaf=.3)


def tree_fern():
    LEAF, TRUNK, DEAD, ROLL, STUB = (0, 0, 512, 200), (0, 200, 280, 460), (280, 200, 512, 300), (280, 304, 512, 380), (280, 384, 512, 460)
    p = Picture('tree-fern', True)
    p.rough, p.deep = .55, 1.12

    def outline(s):
        return np.clip((s + .02) / .30, 0, 1) ** .6 * np.clip((1.03 - s) / .60, 0, 1) ** .8
    p.green = (84, 120, 42)
    p.paint(LEAF, (.80, .31), feather(.80, .31, 30, .34, outline, .0098, rgb('2f7a22'), rgb('93cc4a'), rgb('9aa04a'), bow=.35, lobes=.0098, rib=.0042, seed=4, start=.05))
    p.paint(DEAD, (.80, .31), feather(.80, .31, 22, .5, outline, .0100, rgb('5b3d20'), rgb('b58a52'), rgb('6a4a2a'), bow=.8, lobes=.016, rib=.0045, seed=9, start=.05))
    p.paint(TRUNK, (.44, .40), husks(9, 11, (.44, .40), (rgb('54422f'), rgb('97806a')), rgb('261e17'), seed=6, spread=.30, long_=1.6))

    def roll(x, y):
        n, m = noise(flat(x * .5, y * 2), 90, 4, 3), np.abs((x * 60) % 1 - .5)
        return mix(rgb('6b4020'), rgb('c98f4c'), n) * (1 - .5 * m)[..., None], 1, .003 * n
    p.paint(ROLL, (.4, .06), roll)
    p.paint(STUB, (.12, .04), lambda x, y: (mix(rgb('4a2c18'), rgb('b98350'), np.clip(noise(flat(x * .25, y), 120, 3) * .7 + x * 3, 0, 1)), 1, .001 * noise(flat(x * .2, y), 200, 5)))

    def plant(seed, trunk, radius, lean_, fronds, length, dead, stubs=34):
        q = Part(seed)
        r = q.r
        n = max(6, round(trunk / .44 * 6))
        top = np.array([lean_, 0, trunk])
        line = curve([[0, 0, -.02], [lean_ * .15, 0, trunk * .45], [lean_ * .6, 0, trunk * .8], top], n + 1)
        s = np.linspace(0, 1, n + 1)
        repeat = n / 6
        q.tube(line, radius * (1.25 - .55 * ramp(s, 0, .25) + .25 * ramp(s, .6, 1)), 10, TRUNK, repeat=repeat, lump=lambda i, f: 1 + .06 * np.sin(4 * f + 1.7 * i) + .05 * np.sin(3 * f - i), wood=True)
        q.tube([top, top + [0, 0, radius * .5], top + [0, 0, radius * .7]], [radius * .95, radius * .7, .003], 10, (280, 304, 340, 380), wood=True)
        for k in range(stubs):          # the feet of fallen leaves, below the crown
            s_ = 1 - .42 * (k / stubs) ** 1.2
            c = np.array([np.interp(s_, s, line[:, i]) for i in range(3)])
            a = k * 2.39996
            out = np.array([cos(a), sin(a), 0])
            l = r.uniform(.05, .085) * (1.1 - .5 * k / stubs)
            foot = c + out * radius * .80
            q.tube([foot, foot + (out * r.uniform(.45, .7) + Z * .85) * l], [.011, .006], 3, STUB, caps=True, wood=True)
        for k in range(fronds):
            f = k / fronds
            a = k * 137.5 + r.normal(0, 7)
            up = 8 + 68 * f ** .9 + r.normal(0, 4)
            l = length * (1 - .22 * f ** 2) * r.uniform(.8, 1.1)
            q.leaf_tint(max(0, .6 - 2 * f) * r.random(), .11)
            start = top + np.array([cos(radians(a)), sin(radians(a)), 0]) * radius * (.8 - .5 * f) + [0, 0, radius * .5 * f]
            q.strip(arch(start, a, up, l, 78 * r.uniform(.75, 1.25), 6, 1.4, r.normal(0, 14)), sideways(a, r.normal(0, .16)), l * .32, LEAF,
                    4, sag=r.uniform(.07, .16), lean=(0, 0, .6), flip=r.random() < .5, root=((cos(radians(a)), sin(radians(a)), .5), (.60, .42, .32)))
        q.tint = np.ones(3) * .8
        for k in range(dead):
            a = k * 360 / dead + r.normal(0, 14)
            l = length * r.uniform(.5, .7)
            start = top + np.array([cos(radians(a)), sin(radians(a)), 0]) * radius * 1.12 - [0, 0, .03]
            q.strip(arch(start, a, -28, l, 52, 4, .6, r.normal(0, 20)), sideways(a, r.normal(0, .3)), l * .34, DEAD, 2, sag=.3, lean=(0, 0, .3), root=((cos(radians(a)), sin(radians(a)), .1), (.5, .42, .36)))
        q.tint = np.ones(3)
        for k in range(3):
            a = k * 120 + r.normal(0, 20)
            crozier(q, top + np.array([cos(radians(a)), sin(radians(a)), 0]) * radius * .25 + [0, 0, radius * .5], a, 78, r.uniform(.08, .15), .024, .0085, ROLL, parts=11)
        return q
    return p, dict(a=plant(1, 1.10, .066, .06, 38, .84, 9), b=plant(2, .74, .070, -.05, 36, .78, 7), c=plant(3, 1.32, .060, .20, 36, .78, 10)), dict(shade=.66, far=.5, leaf=.4)


def feather_palm():
    """A slender feather palm: ringed grey trunk, swollen at its foot, long leaves whose leaflets hang."""
    LEAF, TRUNK, DEAD, SHEATH = (0, 0, 512, 196), (0, 200, 280, 460), (284, 200, 512, 300), (284, 306, 512, 460)
    p = Picture('feather-palm', True)
    p.rough, p.deep, p.green = .55, 1.1, (80, 114, 42)

    def outline(s):
        return np.clip((s - .10) / .14, 0, 1) ** .5 * np.clip((1.015 - s) / .74, 0, 1) ** .95
    p.paint(LEAF, (.95, .36), feather(.95, .36, 43, .62, outline, .0058, rgb('2c6420'), rgb('8dbb48'), rgb('c9b85e'), bow=.9, rib=.0056, seed=12, start=.13, gloss=.03))
    p.paint(DEAD, (.95, .36), feather(.95, .36, 34, .8, outline, .0070, rgb('6a4a2a'), rgb('c09a64'), rgb('8a6840'), bow=.9, rib=.0056, seed=21, start=.13))

    def bark(x, y):         # it closes in itself both ways: rings where leaves have been, and fine cracks along the trunk
        L, t = .44, y / .30 * tau
        u, big = x / L * tau, L / tau
        P = np.stack([(big + .045 * np.cos(t)) * np.cos(u), (big + .045 * np.cos(t)) * np.sin(u), .045 * np.sin(t)], -1)
        n, m = noise(P, 24, 31, 4), noise(P, 70, 35, 3)
        k = (x / L * 13 + .22 * np.sin(2 * u + 1) + .13 * np.sin(5 * u) + .5 * (n - .5) + .14 * np.sin(t)) % 1
        ring = np.exp(-((k - .5) / .10) ** 2)
        crack = ramp(np.abs(noise(np.stack([np.cos(t) * .9, np.sin(t) * .9, .12 * np.sin(u)], -1), 9, 37, 3) - .5) * 2, 0, .22)
        c = mix(rgb('7d705f'), rgb('beb19b'), np.clip(1.5 * n - .25 + .25 * (m - .5), 0, 1))
        c = c * (1 - .26 * ring)[..., None] * (.86 + .14 * crack)[..., None] * (1 + .12 * np.exp(-((k - .72) / .08) ** 2))[..., None]
        return c, 1, .0050 * (1 - ring) + .0022 * crack + .0016 * m
    p.paint(TRUNK, (.44, .30), bark)

    def fibre(x, y):        # the brown web that holds the feet of the leaves
        a, b = noise(flat(x * .22 + y * .5, y), 120, 41, 3), noise(flat(x * .22 - y * .5, y, 2), 120, 43, 3)
        n = np.maximum(a, b)
        return mix(rgb('4a3120'), rgb('b58c58'), np.clip(2.2 * n - .8, 0, 1)), 1, .003 * n
    p.paint(SHEATH, (.24, .16), fibre)

    def stem(q, foot, lean_, high, radius, fronds, length, dead, around=0.):
        """One trunk with its crown. lean_: how far its top stands to the side; it starts leaning and then straightens."""
        r = q.r
        n = max(6, round(high / .44 * 6))
        way = np.array([cos(radians(around)), sin(radians(around)), 0])
        top = foot + way * lean_ + [0, 0, high]
        line = curve([foot - [0, 0, .02], foot + way * lean_ * .40 + [0, 0, high * .30], foot + way * lean_ * .82 + [0, 0, high * .68], top], n + 1)
        s = np.linspace(0, 1, n + 1)
        q.tint = np.ones(3)
        q.tube(line, radius * (1 - .26 * s + .75 * np.exp(-s * high / .10)), 9, TRUNK, repeat=n / 6, lump=lambda i, f: 1 + .035 * np.sin(3 * f + 1.3 * i) + .025 * np.sin(2 * f - i), wood=True)
        up_ = unit(line[-1] - line[-2])
        q.tube([top - up_ * .05, top + up_ * .03, top + up_ * .12, top + up_ * .17], np.array([.80, 1.12, .80, .06]) * radius, 9, SHEATH, wood=True)
        for k in range(fronds):
            f = k / fronds
            a = k * 137.5 + r.normal(0, 7)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = length * (1 - .30 * max(0, f - .55) / .45) * r.uniform(.86, 1.08)
            q.leaf_tint(max(0, .7 - 2.6 * f) * r.random(), .11)
            start = top + out * radius * (.95 - .65 * f) + up_ * (.01 + .12 * f)
            q.strip(arch(start, a, -22 + 100 * f ** .85 + r.normal(0, 5), l, (62 + 26 * f) * r.uniform(.8, 1.2), 7, 1.35, r.normal(0, 16)), sideways(a, r.normal(0, .22)), l * .40, LEAF,
                    4, sag=r.uniform(.38, .62), lean=(0, 0, .55), flip=r.random() < .5, root=(out + [0, 0, .5], (.66, .54, .42)), blend=.2)
        q.tint = np.ones(3) * .85
        for k in range(dead):
            a = k * 360 / dead + r.normal(0, 25)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = length * r.uniform(.55, .75)
            q.strip(arch(top + out * radius * 1.05 - up_ * .02, a, -40, l, 42, 4, .6, r.normal(0, 20)), sideways(a, r.normal(0, .3)), l * .30, DEAD, 2, sag=.45, lean=(0, 0, .3), root=(out, (.5, .42, .34)))
        q.tint = np.ones(3)

    def plant(seed, *stems):
        q = Part(seed)
        for st in stems:
            stem(q, np.array(st[0], float), *st[1:])
        return q
    return p, dict(a=plant(3, ((0, 0, 0), .62, 2.28, .052, 24, .98, 3)),
                   b=plant(5, ((0, 0, 0), .10, 1.30, .054, 21, .90, 2)),
                   c=plant(8, ((-.10, 0, 0), .55, 1.92, .046, 17, .86, 2, 170.), ((.10, .02, 0), .26, 1.42, .044, 15, .78, 1, 20.))), dict(shade=.62, far=.45, leaf=.35)


def araucaria():
    SHOOT, BARK, TIP = (0, 0, 512, 84), (0, 90, 330, 400), (0, 410, 512, 494)
    p = Picture('araucaria', True)
    p.rough, p.green = .5, (72, 98, 40)

    def rope(L, W, core, dark, light, tip, seed):
        """A shoot wrapped in stiff, pointed leaves that lie over each other."""
        gap = .0112

        def look(x, y):
            v = y - W / 2
            high, colour = np.zeros(x.shape), np.zeros((*x.shape, 3))
            taper = 1 - .45 * ramp(x / L, .80, 1.0)
            i0 = np.floor(x / gap)
            for di in range(0, 4):
                i = i0 - di
                for j in range(-3, 4):
                    odd = .5 * (i % 2)
                    a = (j + odd) / 3.2         # where on the round shoot it grows, -1 to 1 are its edges
                    name = hash3(i, j * 1., 0, seed)
                    root = np.sin(np.clip(a, -1, 1) * pi / 2) * core * taper
                    l = gap * (2.3 + .5 * name)
                    out = a * .62 + .1 * (name - .5)
                    t = (x - i * gap) / l
                    mid = root + out * (x - i * gap) * (.6 + .55 * t)
                    w = .0050 * np.clip(1 - t, 0, 1) ** .75 * (1 - .25 * np.abs(a))
                    on = (np.abs(v - mid) < w) & (t > 0) & (t < 1) & (i * gap + l < L)
                    top = np.where(on, 2 - np.abs(a) + .5 * t + .3 * (1 - np.abs(v - mid) / np.maximum(w, 1e-9)), 0)
                    c = mix(dark, light, np.clip(.15 + .6 * t + .35 * (name - .5) + .3 * x / L, 0, 1))
                    c = mix(c, tip, ramp(t, .72, 1) * .8 + .5 * ramp(x / L, .86, 1))
                    c = c * (.55 + .5 * np.clip(t * 2.2, 0, 1))[..., None]
                    take = top > high
                    high, colour = np.where(take, top, high), np.where(take[..., None], c, colour)
            return colour, high > 0, .0022 * high
        return look
    p.paint(SHOOT, (.40, .066), rope(.40, .066, .0155, rgb('1f4a1c'), rgb('5f9a35'), rgb('b9cc62'), 3))
    p.paint(TIP, (.40, .066), rope(.40, .066, .0135, rgb('2b5a1f'), rgb('78b23e'), rgb('cfe07a'), 11))

    def bark(x, y):         # grey plates with rings where branches were
        t = y / .42 * tau
        P = np.stack([.067 * np.cos(t), .067 * np.sin(t), x * 1.6], -1)
        n, m = noise(P, 30, 2, 4), noise(P * [1, 1, 3], 45, 5, 3)
        ring = np.abs((x / .45 * 7 + .35 * (n - .5)) % 1 - .5) * 2
        crack = ramp(np.abs(m - .5) * 2, .0, .16)
        c = mix(rgb('5b4f42'), rgb('a59684'), np.clip(n * 1.1 - .05, 0, 1)) * (.55 + .45 * crack)[..., None] * (1 - .35 * ramp(ring, .86, 1))[..., None]
        c = mix(c, rgb('7d8a4a'), .45 * ramp(noise(P, 14, 9, 3), .56, .72))
        return c, 1, .006 * crack + .004 * n - .004 * ramp(ring, .86, 1)
    p.paint(BARK, (.45, .42), bark)

    def limb(q, start, a, rise, length, twigs, thick, bend, twig=.26, low=.18):
        """A branch: it sinks and turns up at its end, with shoots on both sides."""
        r = q.r
        q.leaf_tint(.2 * r.random(), .10)
        s = np.linspace(0, 1, 30)
        e = np.radians(rise + bend * s ** 1.6)
        d = np.stack([np.cos(e) * cos(radians(a)), np.cos(e) * sin(radians(a)), np.sin(e)], -1) * length / 29
        P = np.vstack([[0, 0, 0], np.cumsum(d[1:], axis=0)]) + start

        def at(k):
            return np.stack([np.interp(np.asarray(k) * 29, np.arange(30), P[:, i]) for i in range(3)], -1)
        side = sideways(a)
        root = (cos(radians(a)), sin(radians(a)), 0), (.72, .56, .50)
        q.strip(at(np.linspace(0, 1, 5)), side, thick, SHOOT, 2, sag=.42, lean=(0, 0, .5), root=root, blend=.3)
        q.strip(at(np.linspace(0, 1, 4)), Z, thick * .85, SHOOT, 1, lean=(0, 0, .5), root=root, blend=.3)
        for k in range(twigs):
            f = low + (.97 - low) * (k + .5) / twigs
            hand = 1 if k % 2 else -1
            g = a + hand * r.uniform(34, 58)
            l = twig * (1.12 - .55 * f) * r.uniform(.8, 1.15)
            b = at(f)
            up = rise + bend * f ** 1.6 + r.uniform(-14, 10)
            line = arch(b, g, up, l, -r.uniform(34, 62), 2, 1.2, -hand * 16)
            q.leaf_tint(.15 * r.random(), .12)
            q.strip(line, sideways(g, r.normal(0, .25)), thick * r.uniform(.82, .95), TIP, 2, sag=.42, lean=(0, 0, .6))

    def tree(seed, high, radius, bare, whorls, arms, reach, twigs, shape, lean_=0., thick=.058, twig=.26, rise=(-6, 30)):
        q = Part(seed)
        r = q.r
        n = max(4, round(high / .45)) * 2
        line = curve([[0, 0, -.02], [lean_ * .3, 0, high * .5], [lean_, 0, high * .95]], n + 1)
        s = np.linspace(0, 1, n + 1)
        thin = radius * (1.28 - .38 * ramp(s, 0, .12) - .52 * s)
        q.tube(line, thin, 8, BARK, repeat=n / 2, lump=lambda i, f: 1 + .04 * np.sin(3 * f + i), wood=True)
        for w in range(whorls):
            f = w / max(1, whorls - 1)
            h = bare + (.985 - bare) * f
            c = np.array([np.interp(h, s, line[:, i]) for i in range(3)])
            m = max(3, round(arms * (1 - .35 * f)))
            for k in range(m):
                a = 360 * (k + .5 * (w % 2)) / m + r.normal(0, 9)
                edge = np.array([cos(radians(a)), sin(radians(a)), 0]) * np.interp(h, s, thin) * .7
                limb(q, c + edge + [0, 0, r.normal(0, .012)], a, rise[0] + (rise[1] - rise[0]) * f + r.normal(0, 5), reach * shape(f) * r.uniform(.88, 1.1),
                     max(2, round(twigs * shape(f) ** .7)), thick, 58 - 26 * f, twig)
        crown = line[-1]
        for k in range(4):              # the young top
            q.strip(arch(crown - [0, 0, .03], k * 90 + 20, 62, .20, -20, 2), sideways(k * 90 + 20), thick, TIP, 2, sag=.42, lean=(0, 0, .6))
        return q
    old = tree(1, 2.46, .088, .70, 5, 7, .70, 9, lambda f: 1 - .50 * f ** 2.2, .06, thick=.050, twig=.30, rise=(-24, 44))
    young = tree(2, 1.98, .060, .13, 9, 5, .60, 6, lambda f: 1 - .74 * f, 0., thick=.048, twig=.22, rise=(-4, 34))
    middle = tree(3, 2.32, .076, .42, 7, 6, .60, 7, lambda f: 1 - .60 * f ** 1.2, -.08, thick=.050, twig=.27, rise=(-12, 32))
    return p, dict(a=old, b=young, c=middle), dict(shade=.66, far=.45, leaf=.35, rays=32)


def dead_log():
    BARK, WOOD, ROT, MOSS = (0, 0, 512, 330), (0, 330, 180, 510), (180, 330, 340, 510), (340, 330, 512, 510)
    p = Picture('dead-log', False)
    p.rough, p.green = .88, (74, 100, 38)

    def moss(P, seed):
        n, m, f = noise(P, 26, seed, 3), noise(P, 110, seed + 3, 3), noise(P, 330, seed + 5, 2)
        return mix(mix(rgb('2c3f16'), rgb('7d9438'), np.clip(1.0 * n + .7 * m - .38, 0, 1)), rgb('a9b45c'), .35 * ramp(f + .3 * m, .72, .95)), .004 * n + .005 * m + .003 * f

    def bark(x, y):
        t = y / .56 * tau
        P = np.stack([x * .9, .089 * np.cos(t), .089 * np.sin(t)], -1)
        up = np.cos(t - .75 * tau)      # 1 on top of the trunk
        # long plates with deep cracks between
        warp = .05 * (noise(P, 9, 4, 3) - .5)
        P = P + .03 * np.stack([noise(P, 16, 71 + i, 2) - .5 for i in range(3)], -1)
        k = np.abs(noise(np.stack([x * 9 + 6 * warp, .089 * 58 * np.cos(t + 6 * warp), .089 * 58 * np.sin(t + 6 * warp)], -1), 1, 7, 3) - .5) * 2
        plate = ramp(k, .03, .26)
        n = noise(P * [.3, 1, 1], 60, 2, 4)
        c = mix(rgb('2e2219'), mix(rgb('6b5240'), rgb('a8896a'), n), .15 + .85 * plate)
        h = .010 * plate + .003 * n
        bare = ramp(noise(P, 7, 21, 3) - .22 * up, .60, .66)           # where the bark came off
        g = noise(P * [.10, 1, 1], 130, 12, 3)
        c, h = mix(c, mix(rgb('5f5042'), rgb('a8957c'), g), bare), h * (1 - bare) + bare * (.001 + .002 * g)
        mc, mh = moss(P, 31)
        on = ramp(.62 * up + 1.25 * (noise(P, 11, 41, 4) - .5) + .3 * (noise(P, 70, 44, 2) - .5), .16, .30)
        return mix(c, mc, on), 1, h * (1 - on) + on * (.006 + mh)
    p.paint(BARK, (1.0, .56), bark)

    def wood(x, y):
        u, v = x - .09, y - .09
        r = np.hypot(u, v) * (1 + .08 * noise(flat(u, v), 20, 3)) + .004 * noise(flat(u, v), 60, 4)
        f = np.arctan2(v, u)
        rings, ray = .5 + .5 * np.sin(r * 900), noise(np.stack([np.cos(f) * 9, np.sin(f) * 9, r * 6], -1), 1, 6, 3)
        c = mix(rgb('6f5a45'), rgb('b09674'), .55 * rings + .45 * ray) * (1 - .55 * ramp(np.abs(ray - .5), .04, 0) * ramp(r, .01, .03))[..., None]
        return mix(c, rgb('4a3322'), .7 * ramp(noise(flat(u, v), 28, 8), .5, .72)), 1, .003 * rings + .003 * ray
    p.paint(WOOD, (.18, .18), wood)
    p.paint(ROT, (.3, .3), lambda x, y: (mix(rgb('20150d'), rgb('7a5434'), noise(np.stack([x * 14, y * 90, 0 * x], -1), 1, 5, 4)), 1, .006 * noise(np.stack([x * 14, y * 90, 0 * x], -1), 1, 5, 4)))
    p.paint(MOSS, (.16, .16), lambda x, y: (moss(flat(x, y), 61)[0], 1, moss(flat(x, y), 61)[1]))

    def log(seed, line, radii, hollow=0., stubs=(), cushions=10, sides=13):
        q = Part(seed)
        r = q.r
        n, sides = fewer(12, 5) + 1, fewer(sides, 6)
        P = curve(line, n)
        R = np.interp(np.linspace(0, 1, n), np.linspace(0, 1, len(radii)), radii)
        bumps = r.normal(0, 1, (4, 3))

        def lump(i, f):
            x = i / (n - 1)
            return 1 + .035 * np.sin(2 * f + bumps[0, 0] + 5 * x) + .03 * np.sin(3 * f + bumps[1, 0] + 9 * x) + .02 * np.sin(5 * f + bumps[2, 0] - 7 * x)
        start = q.N
        q.tube(P, R, sides, BARK, lump=lump, first=Z, exact=True)
        V = q.V[-1]
        w = sides + 1
        for end, row in ((0, 0), (1, n - 1)):       # broken, not sawn
            d = unit(P[1] - P[0]) if end == 0 else unit(P[-2] - P[-1])
            f = np.arange(w) % sides
            tooth = (r.random(sides) ** 1.6)[f] * R[row] * (.75 if hollow else .5)
            V[row * w:row * w + w] += d * tooth[:, None]
            ring, c = V[row * w:row * w + w].copy(), P[row] + d * R[row] * (.9 if not hollow else 0)
            if hollow:
                t = np.linspace(0, 1, 3)
                rows = [c + (ring - c) * (1 - (1 - hollow) * k) + d * (k * R[row] * .15 + t_ * .5 * np.linalg.norm(P[-1] - P[0])) for k, t_ in ((.0, 0), (1, .06), (1, 1.0))]
                U = np.vstack([np.stack([np.full(w, 184 + 150 * k), 332 + np.arange(w) / sides * 176], -1) for k in (0, .15, 1)])
                F = [(i * w + k, i * w + k + 1, (i + 1) * w + k + 1, (i + 1) * w + k) for i in range(2) for k in range(sides)]
                F = F if end else [g[::-1] for g in F]
                q.add(np.vstack(rows), [g[::-1] for g in F], U)
            else:
                a = np.arange(w) / sides * tau
                mid = c + (ring - c) * .55 + d * (r.normal(0, .06, sides)[f] * R[row])[:, None]
                U = np.vstack([np.stack([90 + 84 * k * np.cos(a), 420 + 84 * k * np.sin(a)], -1) for k in (1, .55)] + [np.array([[90, 420]])])
                F = [(k, k + 1, w + k + 1, w + k) for k in range(sides)] + [(w + k, w + k + 1, 2 * w) for k in range(sides)]
                q.add(np.vstack([ring, mid, c + d * R[row] * .1]), F if end else [g[::-1] for g in F], U)
        for at, a, up, l, thick in stubs:
            c = np.array([np.interp(at, np.linspace(0, 1, n), P[:, i]) for i in range(3)])
            here = np.interp(at, np.linspace(0, 1, n), R)
            way = turn((1, 0, 0), a) @ np.array([.45, 0, 0]) + turn((1, 0, 0), a) @ Z * 1.0
            way = unit(way)
            pts = curve([c + way * here * .6, c + way * (here + l * .5), c + way * (here + l) + [0, 0, up * l]], 4)
            q.tube(pts, thick * np.array([1.35, 1, .85, .7]), 7, (100, 20, 260, 200), first=Z, exact=True)
            k = q.V[-1][-8:]
            m = k[:7].mean(0)
            q.add(np.vstack([k, m]), [(i, i + 1, 8) for i in range(7)], np.vstack([np.stack([90 + 50 * np.cos(np.arange(8) / 7 * tau), 420 + 50 * np.sin(np.arange(8) / 7 * tau)], -1), [90, 420]]))
        for k in range(cushions):       # cushions of moss, grown onto the upper side
            at = (k + .5 + r.uniform(-.3, .3)) / cushions * .84 + .08
            c = np.array([np.interp(at, np.linspace(0, 1, n), P[:, i]) for i in range(3)])
            here, tilt = np.interp(at, np.linspace(0, 1, n), R), r.normal(0, 30)
            up = turn((1, 0, 0), tilt) @ Z
            side = np.cross((1, 0, 0), up)
            size = r.uniform(.6, 1.1, 2) * [.062, .040]
            m = fewer(9, 5)
            f = np.arange(m) / m * tau
            rows = []
            for g, h in ((1.0, -.30), (.70, .16), (.36, .28)):
                j = r.uniform(.85, 1.15, m)
                x, y = np.cos(f) * size[0] * g * j, np.sin(f) * size[1] * g * j
                rise = np.sqrt(np.maximum(here ** 2 - y ** 2, 0)) + h * size[1]
                rows.append(c + x[:, None] * np.array([1, 0, 0]) + y[:, None] * side + rise[:, None] * up)
            rows.append((c + up * (here + size[1] * .32))[None])
            U = np.vstack([np.stack([426 + 78 * g * np.cos(f), 420 + 78 * g * np.sin(f)], -1) for g in (1, .72, .36)] + [[[426, 420]]])
            F = [(i * m + j, i * m + (j + 1) % m, (i + 1) * m + (j + 1) % m, (i + 1) * m + j) for i in range(2) for j in range(m)] + [(2 * m + j, 2 * m + (j + 1) % m, 3 * m) for j in range(m)]
            V = np.vstack(rows)
            if np.dot(np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][3]] - V[F[0][0]]), up) < 0:
                F = [g[::-1] for g in F]
            q.add(V, F, U)
        return q
    a = log(1, [(-.5, 0, .088), (-.15, .025, .080), (.2, -.02, .078), (.5, .01, .070)], [.098, .088, .086, .078], stubs=[(.36, 48, .15, .10, .026), (.70, -62, .25, .07, .020)])
    b = log(2, [(-.42, 0, .098), (0, .03, .098), (.42, -.015, .094)], [.108, .102, .100], hollow=.76, stubs=[(.55, 55, .1, .05, .024)], cushions=9)
    c = log(3, [(-.48, .03, .066), (-.1, -.02, .060), (.22, .02, .058), (.5, -.02, .046)], [.078, .066, .062, .048], stubs=[(.28, -40, .2, .20, .024), (.52, 35, .3, .16, .020), (.78, -25, .3, .12, .015)], cushions=9)
    return p, dict(a=a, b=b, c=c), dict(shade=.6, far=.16, leaf=1.)
