"""Plants for the dinosaur tank, after its reference picture and photos of living ones: big shaggy tree ferns, tall jointed
horsetails, curled fern shoots, a bare branch and a red fern. Every maker gives a picture and the parts. Run make_grove.py."""
from math import cos, pi, radians, sin, tau

import numpy as np

from grove_kit import LEVEL, Part, Picture, Z, curve, fewer, hash3, mix, noise, ramp, rgb, turn, unit
from plants import arch, feather, flat, husks, sideways


def ring_space(x, y, L, W, r=.05):
    """Places on a closed ring, so that a picture goes on without a seam both along a trunk and around it."""
    u, t, big = x / L * tau, y / W * tau, max(L / tau, 1.4 * r)
    return np.stack([(big + r * np.cos(t)) * np.cos(u), (big + r * np.cos(t)) * np.sin(u), r * np.sin(t)], -1)


def big_tree_fern():
    LEAF, TRUNK, TUFT, STALK, ROLL = (0, 0, 512, 212), (0, 220, 300, 502), (306, 220, 512, 346), (306, 352, 512, 418), (306, 424, 512, 502)
    p = Picture('big-tree-fern', True)
    p.rough, p.deep, p.green = .78, 1.12, (90, 128, 38)

    def outline(s):
        return np.clip((s - .15) / .22, 0, 1) ** .6 * np.clip((1.02 - s) / .62, 0, 1) ** .85
    p.paint(LEAF, (2.6, 1.10), feather(2.6, 1.10, 20, .46, outline, .054, rgb('3f8420'), rgb('b0d850'), rgb('8f7a3a'), bow=.55, lobes=.036, rib=.0110, seed=14, start=.21,
                                      foot=(.42, .27, .13), cut=.90, point=.62))
    tiles = husks(11, 9, (1.5, 2.07), (rgb('4b3320'), rgb('9a7146')), rgb('1d130c'), seed=16, spread=.40, long_=1.5)

    def trunk(x, y):        # feet of old leaves, with fibres over them and some moss
        c, _, h = tiles(x, y)
        P = ring_space(x, y, 1.5, 2.07, .16)
        fibre = noise(np.stack([P[..., 0] * 6, P[..., 1] * 6, y * 0 + np.sin(y / 2.07 * tau)], -1) + 3 * noise(P, 9, 51, 2)[..., None], 9, 52, 3)
        c = c * (.62 + .76 * fibre)[..., None]
        m = ramp(noise(P, 11, 53, 4) + .25 * (noise(P, 60, 54, 2) - .5), .55, .66)
        return mix(c, mix(rgb('4c5a1e'), rgb('a3aa48'), noise(P, 70, 55, 3)), .8 * m), 1, 2.2 * h + .012 * fibre + .010 * m
    p.paint(TRUNK, (1.5, 2.07), trunk)

    def tuft(x, y):         # rough brown fibres that stand off the trunk
        high, colour = np.zeros(x.shape), np.zeros((*x.shape, 3))
        for k in range(17):
            a, b, c = (float(hash3(np.array(k), i, 0, 61)) for i in range(3))
            mid = .16 + (a - .5) * .16 + (a - .5) * .22 * (x / .5) ** 1.3 + .010 * np.sin(x * 26 + 6 * b)
            end = .20 + .29 * b
            on = (np.abs(y - mid) < .0125 * np.clip(1 - x / end, 0, 1) ** .6) & (x < end)
            colour = np.where(on[..., None], mix(rgb('4a2f1a'), rgb('b98a50'), np.clip(c * .7 + .5 * x / end, 0, 1)), colour)
            high = np.maximum(high, on * (.5 + .5 * c))
        return colour, high > 0, .006 * high
    p.paint(TUFT, (.5, .32), tuft)
    p.paint(STALK, (.6, .16), lambda x, y: (mix(rgb('5a3a1c'), rgb('a98442'), np.clip(noise(flat(x * .3, y), 45, 62, 3) * .8 + x * .6, 0, 1)), 1, .004 * noise(flat(x * .3, y), 90, 63, 3)))

    def roll(x, y):
        n, m = noise(flat(x * .5, y * 2), 30, 64, 3), np.abs((x * 24) % 1 - .5)
        return mix(rgb('6e4a20'), rgb('b9b04e'), np.clip(.8 * n + .5 * x, 0, 1)) * (1 - .5 * m)[..., None], 1, .006 * n
    p.paint(ROLL, (.8, .2), roll)

    def plant(seed, high, radius, lean_, fronds, length, tufts, rise):
        q = Part(seed)
        r = q.r
        n = max(6, round(high / 1.5 * 5))
        top = np.array([lean_, 0, high])
        line = curve([[0, 0, -.04], [lean_ * .15, 0, high * .4], [lean_ * .6, 0, high * .8], top], n + 1)
        s = np.linspace(0, 1, n + 1)
        R = radius * (1.16 - .22 * ramp(s, 0, .22) + .10 * ramp(s, .75, 1))
        bumps = r.normal(0, 1, n + 1)
        q.tube(line, R, 13, TRUNK, repeat=n / 5, lump=lambda i, f: 1 + .05 * np.sin(4 * f + 2.1 * bumps[i]) + .045 * np.sin(7 * f - 1.7 * i) + .03 * bumps[i], wood=True)
        q.tube([top - Z * .02, top + Z * radius * .45, top + Z * radius * .62], [radius * 1.06, radius * .66, .01], 11, TRUNK, wood=True)
        for k in range(fewer(tufts, tufts // 4)):        # all over the trunk, more under the crown
            f = (k + .5) / fewer(tufts, tufts // 4)
            h = .04 + .95 * f ** .8
            a = k * 2.39996 + r.normal(0, .2)
            out = np.array([cos(a), sin(a), 0])
            at = np.array([np.interp(h, s, line[:, i]) for i in range(3)]) + out * np.interp(h, s, R) * .90
            l = r.uniform(.22, .40) * (1 + .35 * ramp(h, .8, 1))
            up = 1 if r.random() < .45 + .5 * ramp(h, .8, 1) else -1
            end = at + out * l * r.uniform(.34, .60) + Z * up * l * .85
            q.tint = np.ones(3) * r.uniform(.75, 1.15)
            q.strip([at, at + out * l * .30 + Z * up * l * .32, end], np.array([-sin(a), cos(a), r.normal(0, .25)]), l * r.uniform(.55, .8), TUFT, 1, lean=out * .5, flip=r.random() < .5)
        for k in range(fronds):
            f = k / fronds
            a = k * 137.5 + r.normal(0, 7)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = length * (1 - .24 * f ** 1.6) * r.uniform(.88, 1.08)
            start = top + out * radius * (.88 - .55 * f) + Z * radius * (.05 + .45 * f)
            P = arch(start, a, rise + (82 - rise) * f ** 1.2 + r.normal(0, 4), l, (80 + 22 * f) * r.uniform(.88, 1.12), 8, 1.65, r.normal(0, 15))
            q.tint = np.ones(3)
            q.tube(P[:3], np.array([.050, .030, .016]) * (length / 2.4), 4, STALK, lean=out * .3, start=0.)
            q.leaf_tint(max(0, .45 - 1.8 * f) * r.random(), .11)
            q.strip(P, sideways(a, r.normal(0, .14)), l * .43, LEAF, 4, sag=r.uniform(.10, .24), lean=(0, 0, .6), flip=r.random() < .5, root=(out + [0, 0, .5], (.62, .46, .32)), blend=.2)
        q.tint = np.ones(3)
        return q
    return p, dict(a=plant(1, 3.35, .33, .10, 21, 3.10, 116, 34), b=plant(2, 3.10, .30, -.12, 19, 2.75, 100, 28), c=plant(3, 3.50, .36, .16, 22, 3.25, 122, 38)), dict(shade=.62, far=1.1, leaf=.36, rays=36)


def tall_horsetails():
    CANE, LEAF = (0, 0, 512, 150), (0, 156, 512, 220)
    p = Picture('tall-horsetails', True)
    p.rough, p.green = .42, (104, 150, 46)
    nodes = 14

    def cane(x, y):         # ribs along it, a dark ring at every joint and a pale band above the ring
        u, t = (x / 2.1 * nodes) % 1, y / .27
        n = noise(np.stack([x * 2.2, np.cos(t * tau) * .5, np.sin(t * tau) * .5], -1), 5, 71, 3)
        rib = np.abs((t * 16) % 1 - .5) * 2
        c = mix(rgb('4a9024'), rgb('b8e255'), np.clip(.12 + .75 * n + .34 * rib - .12, 0, 1)) * (1 - .30 * np.exp(-((1 - u) / .10) ** 2))[..., None]
        tooth = .115 + .035 * np.abs((t * 16) % 1 - .5) * 2
        c = np.where((u < tooth)[..., None], mix(rgb('c9d68a'), rgb('9db65a'), n), c)
        dark = np.maximum(np.exp(-((u - .018) / .022) ** 4), .75 * np.exp(-((u - tooth) / .012) ** 2))
        return mix(c, rgb('231d10'), dark), 1, .0016 * rib + .006 * np.exp(-((u - .06) / .06) ** 2)
    p.paint(CANE, (2.1, .27), cane)

    def blade(x, y):
        v, s = np.abs(y - .035), x / .9
        w = .031 * np.clip(s / .15, .35, 1) * np.clip((1 - s) / .7, 0, 1) ** .7
        return mix(rgb('4d9426'), rgb('b2dc5c'), np.clip(.25 + .5 * s + .4 * noise(flat(x * .2, y), 90, 73, 2) - .3 * (v < .004), 0, 1)), v < w, .002 * (v / .03)
    p.paint(LEAF, (.9, .07), blade)

    def clump(seed, count, spread, high, thick, blades):
        q = Part(seed)
        r = q.r
        spots = []
        while len(spots) < count:       # none grows into another
            d, a = spread * r.random() ** .5, r.random() * tau
            s = np.array([d * cos(a) * 1.25, d * sin(a)])
            if all(np.hypot(*(s - o)) > 2.7 * thick for o in spots):
                spots.append(s)
        for k, s in enumerate(spots):
            d = np.hypot(*s) / spread
            h = high * (1 - .38 * d ** 1.5) * r.uniform(.72, 1.0) if k else high
            w = thick * r.uniform(.78, 1.05)
            foot = np.array([*s, -.02])
            lean = np.append(s * .16 + r.normal(0, .018, 2) * h, 0)
            q.leaf_tint(max(0, r.random() - .75) * 1.5, .12)
            u = r.integers(0, 4) / nodes
            m = max(5, round(h / .30))
            t = np.append(np.linspace(0, 1 - .05 / h, m), [1 - .015 / h, 1])
            P = foot + lean * t[:, None] ** 1.5 + Z * h * t[:, None]
            ends = np.append(1 - .16 * np.linspace(0, 1, m) ** 2, [.74, .16])
            box = (int(u * 512), 1, int(min(1, u + h / 2.1) * 512), 149)
            q.tube(P, w * ends, 6, box, lean=(*unit(s + 1e-6) * .35, .1))
        for k in range(blades):         # young leaves at the foot
            a = k * 137.5 + r.normal(0, 12)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = r.uniform(.35, .62) * high / 2
            q.leaf_tint(0, .12)
            q.strip(arch(out * spread * r.uniform(.75, 1.1) - Z * .01, a, r.uniform(62, 80), l, r.uniform(40, 85), 4, 1.5), sideways(a), l * .085, LEAF, 1, lean=(0, 0, .7), root=(Z, (.6, .62, .45)))
        return q
    return p, dict(a=clump(1, 22, .30, 2.12, .037, 14), b=clump(2, 16, .24, 1.76, .034, 12), c=clump(3, 11, .19, 1.50, .032, 10)), dict(shade=.6, far=.5, leaf=.8)


def fiddleheads():
    STEM, FRINGE, LEAF = (0, 0, 512, 150), (0, 156, 512, 250), (0, 256, 512, 440)
    p = Picture('fiddleheads', True)
    p.rough, p.green = .5, (112, 150, 52)

    def stem(x, y):         # a green, slightly grooved stem with brown scales near its foot; folded leaflets on the roll
        t = y / .30 * tau
        P = np.stack([x * 1.2, .09 * np.cos(t), .09 * np.sin(t)], -1)
        n, m = noise(P, 14, 81, 3), noise(P * [.45, 1, 1], 60, 82, 3)
        c = mix(rgb('77a838'), rgb('cdea7c'), np.clip(1.1 * n + .15 * np.cos(t), 0, 1))
        fold = np.abs((x * 21 + .10 * np.cos(2 * t)) % 1 - .5) * 2 * ramp(x, 1.0, 1.25)
        c = c * (1 - .20 * fold ** 3)[..., None]
        scale = ramp(m + .55 * (1 - ramp(x, .05, .75)), .70, .84)
        return mix(c, mix(rgb('5f3d1c'), rgb('b98b4c'), n), .85 * scale), 1, .006 * scale + .008 * (1 - fold)
    p.paint(STEM, (2.2, .30), stem)

    def fringe(x, y):       # little leaflets, still curled, on both sides of the roll
        v, k = y - .11, np.floor(x / .062)
        side, r = v > 0, np.abs(v)
        a = hash3(k, side * 1., 0, 83)
        size = .040 * (.7 + .5 * a)
        d = np.hypot(x - (k + .5) * .062, (r - .052) * .8)
        spiral = (np.arctan2(r - .052, x - (k + .5) * .062) / tau + d / size * 1.3) % 1
        c = mix(rgb('6da033'), rgb('cbe67a'), np.clip(.3 + .6 * a, 0, 1)) * (.62 + .5 * np.abs(spiral - .5) * 2)[..., None]
        return c, (d < size * .72) | (r < .040), .006 * np.abs(spiral - .5)
    p.paint(FRINGE, (1.1, .22), fringe)
    p.paint(LEAF, (.62, .22), feather(.62, .22, 21, .36, lambda s: np.clip(s / .3, 0, 1) ** .6 * np.clip((1.03 - s) / .66, 0, 1) ** .85, .0115,
                                     rgb('3f8a22'), rgb('b2dc58'), rgb('a7a04c'), bow=.4, lobes=.013, rib=.0036, seed=85, cut=.7))

    def shoot(q, foot, around, stem_, size, thick, rise, turns):
        """A stem that ends in a roll like a snail's. Its turns lie beside each other without touching."""
        r = q.r
        a = radians(around)
        out, axis = np.array([cos(a), sin(a), 0]), np.array([-sin(a), cos(a), 0])
        e = np.radians(np.linspace(rise, 92, 7))
        d = np.stack([np.cos(e), np.sin(e)], -1)
        line = np.vstack([[0, 0], np.cumsum((d[1:] + d[:-1]) / 2 * stem_ / 6, axis=0)])
        m = 29 if LEVEL[0] == 0 else 17 if LEVEL[0] == 1 else 12
        t = np.linspace(0, 1, m) ** .92
        rad = size * (1 - .84 * t ** .82)
        f = pi - t * turns * tau
        coil = np.stack([rad * np.cos(f), rad * np.sin(f)], -1)
        P = np.vstack([line, line[-1] + coil[1:] - coil[0]])
        # the roll gets thinner so that a turn never reaches into the next one
        gap = np.append(np.full(7, 1.), np.interp(t[1:], [0, .25, 1], [1, .80, .20]))
        w = thick * gap * np.append(np.linspace(1.18, 1.0, 7), np.ones(m - 1))
        P3 = P[:, :1] * out + P[:, 1:] * Z + foot
        q.leaf_tint(0, .08)
        q.tube(P3, w, fewer(7, 5), STEM, first=axis, lean=out * -.1 + Z * .2, exact=True)
        k = 8
        q.strip(P3[k:], axis, w[k:] * 4.2, (0, 156, 512, 250), 1, lean=Z * .3)

    def plant(seed, shoots, leaves, spread, length):
        q = Part(seed)
        r = q.r
        for x, y, around, s, size, thick, rise in shoots:
            shoot(q, np.array([x, y, -.015]), around, s, size, thick, rise, 1.9)
        for k in range(leaves):
            a = k * 137.5 + r.normal(0, 12)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = length * r.uniform(.7, 1.1)
            q.leaf_tint(0, .12)
            q.strip(arch(out * spread * r.uniform(.8, 1.2) - Z * .008, a, r.uniform(48, 74), l, r.uniform(60, 90), 6, 1.4, r.normal(0, 14)), sideways(a, r.normal(0, .15)), l * .35, LEAF, 2, sag=.16, lean=(0, 0, .6), root=(Z, (.6, .52, .36)))
        return q
    a = plant(1, [(0, 0, 10, 1.20, .165, .036, 80), (.14, -.06, 5, .86, .128, .029, 74), (-.11, .09, 165, .96, .132, .030, 76), (.02, .16, 60, .62, .100, .024, 70)], 11, .13, .62)
    b = plant(2, [(0, 0, 0, .84, .135, .031, 80), (.12, .05, 25, .60, .106, .025, 72), (-.10, -.07, 190, .50, .092, .022, 70)], 9, .11, .50)
    return p, dict(a=a, b=b), dict(shade=.6, far=.35, leaf=.6)


def driftwood(long=.72, thick_=.54):
    """long, thick_: 1 and 1 give a branch 5 long and 0.4 thick, which is more than the trunks around it."""
    WOOD, END, MOSS = (0, 0, 512, 330), (0, 336, 170, 506), (180, 336, 350, 506)
    p = Picture('driftwood', False)
    p.rough, p.green, p.full = .86, (92, 112, 40), 1.05

    def wood(x, y):         # long grain that twists, with deep cracks and silver-grey ridges
        L, W = 2.5, 1.15
        t = (y / W + .35 * np.sin(x / L * tau) * .12) * tau
        warp = noise(ring_space(x, y, L, W, .16), 2.6, 91, 2) - .5
        g = np.stack([np.cos(t + .5 * warp) * 5.6, np.sin(t + .5 * warp) * 5.6, 1.5 * np.sin(x / L * tau)], -1)
        h = np.stack([np.cos(t + .5 * warp) * 19, np.sin(t + .5 * warp) * 19, 2.4 * np.cos(x / L * tau)], -1)
        a, b, n = noise(g, 1, 92, 3), noise(h, 1, 93, 3), noise(ring_space(x, y, L, W, .16), 5, 94, 3)
        crack = ramp(np.abs(a - .5) * 2, .02, .20)
        c = mix(rgb('64492f'), rgb('9d7d59'), np.clip(.9 * b + .5 * (n - .5) + .05, 0, 1))
        c = mix(c, rgb('8a7f6e'), .6 * ramp(n, .48, .66))
        return c * (.50 + .50 * crack)[..., None], 1, .030 * crack + .016 * b
    p.paint(WOOD, (2.5, 1.15), wood)

    def end(x, y):
        u, v = x - .17, y - .17
        q, f = np.hypot(u, v) * (1 + .15 * noise(flat(u, v), 12, 95)), np.arctan2(v, u)
        ray = noise(np.stack([np.cos(f) * 7, np.sin(f) * 7, q * 5], -1), 1, 96, 3)
        return mix(rgb('5f4630'), rgb('b8946a'), .4 * (.5 + .5 * np.sin(q * 330)) + .6 * ray), 1, .010 * ray
    p.paint(END, (.34, .34), end)

    def moss(x, y):
        n, m = noise(flat(x, y), 26, 97, 3), noise(flat(x, y), 90, 98, 3)
        return mix(rgb('3c4d18'), rgb('a7b84a'), np.clip(1.1 * n + .8 * m - .5, 0, 1)), 1, .010 * n + .010 * m
    p.paint(MOSS, (.3, .3), moss)
    q = Part(1)
    r = q.r

    def limb(points, radii, n, sides, repeat=1, seed=0., deep=.13):
        n = n if repeat > 1 else fewer(n, 4)
        sides = fewer(sides, 6)
        P = curve(np.array(points) * long, n + 1)
        s = np.linspace(0, 1, n + 1)
        R = np.interp(s, np.linspace(0, 1, len(radii)), radii) * thick_

        def lump(i, f):     # ridges that wind around it
            x = i / n
            return 1 + deep * np.sin(3 * f + 5.5 * x + seed) + .6 * deep * np.sin(5 * f - 4 * x + 2 * seed) + .07 * np.sin(9 * x + f + seed)
        first = q.N
        q.tube(P, R, sides, WOOD, repeat=repeat, lump=lump, first=Z, exact=True)
        V, w = q.V[-1], sides + 1
        for row, d, back in ((V[-w:], unit(P[-1] - P[-2]), False), (V[:w], unit(P[0] - P[1]), True)):     # broken ends, not sawn ones
            rr = R[0] if back else R[-1]
            row += d * ((r.random(sides) ** 1.5)[np.arange(w) % sides] * rr * .9)[:, None]
            c = (P[0] if back else P[-1]) + d * rr * .25
            f = np.arange(w) / sides * tau
            F = [(k, k + 1, w) for k in range(sides)]
            q.add(np.vstack([row, c]), [g[::-1] for g in F] if back else F, np.vstack([np.stack([85 + 80 * np.cos(f), 421 + 80 * np.sin(f)], -1), [85, 421]]))
        return P, R
    body, thick = limb([(-1.25, .02, .47), (-.65, -.16, .72), (.10, .02, .80), (.75, .20, .84), (1.40, .06, .58), (1.95, -.12, .36), (2.45, -.08, .12)], [.140, .195, .190, .205, .165, .150, .085], 20, 12, 2, .4)
    limb([(-1.05, .0, .52), (-1.45, .06, .50), (-1.90, .16, .62), (-2.20, .30, .84), (-2.48, .34, .92)], [.135, .115, .078, .050, .020], 9, 9, seed=1.2)
    limb([(-1.02, -.02, .54), (-1.38, -.14, .34), (-1.72, -.24, .15), (-2.02, -.40, .055), (-2.30, -.47, .045)], [.140, .120, .088, .058, .024], 9, 9, seed=2.3)
    limb([(.62, .16, .86), (.74, .32, 1.06), (.98, .40, 1.22)], [.075, .052, .022], 4, 7, seed=.8)
    limb([(-.25, -.10, .74), (-.32, -.36, .66), (-.22, -.58, .50)], [.070, .046, .018], 4, 7, seed=3.1)
    limb([(1.42, .06, .60), (1.62, .28, .70), (1.86, .40, .72)], [.060, .040, .016], 4, 6, seed=4.)
    s = np.linspace(0, 1, len(body))
    for at, big in ((.70, .15), (.77, .17), (.86, .13), (.44, .10), (.60, .09)):        # a little moss on the upper side
        size = big * thick_ * 1.1
        c = np.array([np.interp(at, s, body[:, i]) for i in range(3)])
        along = unit(np.array([np.interp(at + .04, s, body[:, i]) for i in range(3)]) - c)
        up = unit(Z - along * along[2])
        side, here = np.cross(along, up), np.interp(at, s, thick)
        m = fewer(9, 5)
        f = np.arange(m) / m * tau
        rows, U = [], []
        for g, h in ((1.0, -.20), (.66, .16), (.30, .24)):
            j = r.uniform(.8, 1.2, m)
            x, y = np.cos(f) * size * 1.5 * g * j, np.sin(f) * size * .8 * g * j
            rows.append(c + x[:, None] * along + y[:, None] * side + (np.sqrt(np.maximum(here ** 2 - y ** 2, 0)) + h * size)[:, None] * up)
            U.append(np.stack([265 + 80 * g * np.cos(f), 421 + 80 * g * np.sin(f)], -1))
        F = [(i * m + j, i * m + (j + 1) % m, (i + 1) * m + (j + 1) % m, (i + 1) * m + j) for i in range(2) for j in range(m)] + [(2 * m + j, 2 * m + (j + 1) % m, 3 * m) for j in range(m)]
        V = np.vstack([*rows, c + up * (here + size * .27)])
        if np.dot(np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][3]] - V[F[0][0]]), up) < 0:
            F = [g[::-1] for g in F]
        q.add(V, F, np.vstack([*U, [265, 421]]))
    return p, dict(a=q), dict(shade=.6, far=.45, leaf=1.)


def red_fern():
    LEAF, STEM = (0, 0, 512, 250), (0, 256, 512, 300)
    p = Picture('red-fern', True)
    p.rough, p.deep, p.full = .5, 1.1, 1.05
    p.paint(LEAF, (.52, .25), feather(.52, .25, 11, .62, lambda s: np.clip((s + .02) / .22, 0, 1) ** .5 * np.clip((1.04 - s) / .74, 0, 1) ** .85, .0185,
                                     rgb('8c2a1c'), rgb('ea7a4c'), rgb('7a2c1a'), bow=.45, lobes=.017, rib=.0034, seed=101, start=.12, foot=(.34, .16, .10), cut=.6, point=.55))
    p.paint(STEM, (.4, .03), lambda x, y: (mix(rgb('5a2616'), rgb('a8502e'), noise(flat(x * .3, y), 90, 102, 3)), 1, 0 * x))

    def plant(seed, leaves, length, high):
        q = Part(seed)
        r = q.r
        q.tube([[0, 0, -.01], [.005, 0, high * .5], [0, .005, high]], [.013, .011, .007], 5, STEM)
        for k in range(leaves):
            f = k / leaves
            a = k * 137.5 + r.normal(0, 9)
            out = np.array([cos(radians(a)), sin(radians(a)), 0])
            l = length * (1 - .30 * f) * r.uniform(.85, 1.1)
            k1 = r.normal(0, 1)
            q.tint = np.clip(np.array([.94, .84 + .10 * k1, .84 + .04 * k1]) * (1 + .10 * r.normal()), .5, 1.2)
            q.strip(arch(np.array([0, 0, high * (.35 + .65 * f)]) + out * .006, a, 8 + 72 * f ** 1.1 + r.normal(0, 5), l, r.uniform(34, 62), 6, 1.4, r.normal(0, 12)), sideways(a, r.normal(0, .16)), l * .48, LEAF,
                    2, sag=r.uniform(-.14, .10), lean=(0, 0, .6), flip=r.random() < .5, root=(out + Z * .5, (.62, .52, .48)))
        q.tint = np.ones(3)
        return q
    return p, dict(a=plant(1, 17, .47, .28), b=plant(2, 13, .38, .19)), dict(shade=.6, far=.25, leaf=.45)
