"""Three dinosaur nests: "a" large with six eggs, "b" small with four, "c" with hatched shells. The eggs are dropped into
the nest and roll to rest by themselves, so none is inside another."""
from math import cos, pi, sin, tau

import bpy
import numpy as np
from mathutils import Matrix, Vector

from grove_kit import LEVEL, Part, Picture, fewer, mix, noise, ramp, rgb, unit

EARTH, EGG, SPECK, INNER, STRAW, TWIG = (0, 0, 512, 250), (0, 250, 200, 400), (200, 250, 400, 400), (400, 250, 512, 400), (0, 400, 512, 472), (0, 472, 512, 512)
STRAWS = 6
AT_REST = {}    # where things came to lie, for the simpler versions
GROW = 25       # the falling eggs are worked out this much larger, as very small things shake


def pictures():
    p = Picture('nests', False)
    p.rough, p.deep, p.full = .85, 1.32, .96

    def earth(x, y):
        """Dried mud, pressed full of straw and leaf bits. It closes in itself along x."""
        t = x / 1.07 * tau
        P = np.stack([.17 * np.cos(t), .17 * np.sin(t), y], -1)
        n, m = noise(P, 14, 1, 4), noise(P, 70, 2, 3)
        c = mix(mix(rgb('4a3522'), rgb('8a6a45'), n), rgb('a98a5e'), .5 * ramp(m, .5, .8))
        h = .006 * n + .0025 * m
        r = np.random.default_rng(4)
        step = x[0, 1] - x[0, 0], y[1, 0] - y[0, 0]
        c, h = c.copy(), h.copy()
        for k in range(2600):        # straws and leaf bits pressed in, each lighter or darker
            at, b, w, l, wide = r.random() * 1.07, r.random() * .5, r.normal(0, .7), .015 + .06 * r.random(), .0007 + .0011 * r.random() ** 2
            bow, tone = 5 * r.normal(), mix(rgb('5c4428'), rgb('cdb27a'), r.random() ** 1.4) * r.uniform(.8, 1.1)
            nx, ny = int(l / step[0] * .55), int((l * abs(sin(w)) * .55 + .006) / step[1])
            i = np.arange(int(at / step[0]) - nx, int(at / step[0]) + nx) % x.shape[1]
            j = np.arange(max(0, int(b / step[1]) - ny), min(x.shape[0], int(b / step[1]) + ny))
            if not len(j):
                continue
            dx, dy = np.meshgrid((np.arange(len(i)) - nx) * step[0], y[j, 0] - b)
            u, v = dx * cos(w) + dy * sin(w), -dx * sin(w) + dy * cos(w) + 0
            v = v + bow * u * u
            on = (np.abs(u) < l / 2) & (np.abs(v) < wide * (1 - .5 * np.abs(u) / l))
            spot = np.ix_(j, i)
            c[spot] = np.where(on[..., None], tone * (1 - .25 * (v / wide)[..., None] ** 2), c[spot])
            h[spot] = np.where(on, .008 + .0012 * r.random() - .0006 * (v / wide) ** 2, h[spot])
        wet = ramp(y, .26, .5)
        return c * (1 - .28 * wet)[..., None], 1, h
    p.paint(EARTH, (1.07, .5), earth)

    def shell(ground, spots, dark, seed):
        def look(x, y):
            t, s = y / .12 * tau, x / .1
            q = .03 * np.sqrt(np.clip(1 - (2 * s - 1) ** 2, 0, 1))
            P = np.stack([q * np.cos(t), q * np.sin(t), x * .8], -1)
            n, m, f = noise(P, 25, seed, 3), noise(P, 130, seed + 5, 3), noise(P, 420, seed + 9, 2)
            c = ground * (.88 + .2 * n)[..., None]
            c = mix(c, spots, .75 * ramp(m, .56, .66))
            c = mix(c, dark, .8 * ramp(noise(P, 210, seed + 3, 2), .7, .78))
            c = mix(c, rgb('6d5535'), .55 * ramp(noise(P, 30, seed + 7, 3), .56, .75))      # dirt from the nest
            return c, 1, .0005 * f + .0004 * m
        return look
    p.paint(EGG, (.1, .12), shell(rgb('efe3c6'), rgb('cfae7e'), rgb('8b6a45'), 1))
    p.paint(SPECK, (.1, .12), shell(rgb('b9cdbb'), rgb('7f9c8a'), rgb('4b4a35'), 21))
    p.paint(INNER, (.1, .12), lambda x, y: (mix(rgb('f7efdf'), rgb('d9c09a'), ramp(noise(np.stack([x, y, 0 * x], -1), 40, 3), .45, .75)), 1, 0 * x))

    def straw(x, y):
        k = np.floor(y / .072 * STRAWS)
        v = (y / .072 * STRAWS) % 1 - .5
        base = np.array([rgb(q) for q in ('d8b970', 'b8924f', '94703c', 'e2cc8e', '8c8a48', '6e4f2c')])[np.clip(k.astype(int), 0, STRAWS - 1)]
        n = noise(np.stack([x * 8, y * 900, k], -1), 1, 3, 2)
        return base * (.72 + .5 * n - .5 * np.abs(v) ** 2)[..., None] * (1 - .35 * ramp(noise(np.stack([x * 30, k, k], -1), 1, 8), .55, .7))[..., None], 1, .0006 * n
    p.paint(STRAW, (.512, .072), straw)

    def twig(x, y):
        n, k = noise(np.stack([x * 40, y * 300, 0 * x], -1), 1, 5, 3), np.abs((x * 24) % 1 - .5)
        return mix(rgb('3d2c1d'), rgb('8b6f50'), n) * (1 - .3 * ramp(k, .46, .5))[..., None], 1, .001 * n
    p.paint(TWIG, (.512, .04), twig)
    return p


class Nest(Part):
    def __init__(self, R, high, deep, seed, around=26):
        super().__init__(seed)
        self.R, self.seed = R, seed
        around = fewer(around, 9)
        # a ring wall with a hollow: share of the radius, height
        self.wall = np.array([(1.0, -.03), (.93, .12 * high), (.82, .55 * high), (.70, .92 * high), (.62, high), (.54, .90 * high), (.42, .45 * (high + deep)), (.24, deep * 1.08), (.0, deep)])
        self.wall[1:, 1] *= R
        self.wall[0, 1] = -.006
        V, UV, F = [], [], []
        rows = len(self.wall) - 1
        for i, (r, z) in enumerate(self.wall[:-1]):
            f = np.arange(around + 1) / around * tau
            P = np.stack([r * R * np.cos(f), r * R * np.sin(f)], -1)
            P = P * (1 + .10 * (self.uneven(P / R * 1.0, 1) if r > .5 else 0))[..., None] if r > .5 else P
            V.append(np.column_stack([P, [self.ground(x, y) if i else -.006 for x, y in P]]))
            UV.append(np.stack([f / tau * 512, np.full(around + 1, 1 + 247 * (i / rows))], -1))
        V.append(np.array([[0, 0, self.ground(0, 0)]] * around))
        UV.append(np.stack([(np.arange(around) + .5) / around * 512, np.full(around, 248)], -1))
        w = around + 1
        for i in range(rows - 1):
            F += [(i * w + k, i * w + k + 1, (i + 1) * w + k + 1, (i + 1) * w + k) for k in range(around)]
        F += [((rows - 1) * w + k, (rows - 1) * w + k + 1, rows * w + k) for k in range(around)]
        self.add(np.vstack(V), F, np.vstack(UV))
        self.earth = np.vstack(V), F
        g = 220     # how high things already lie, for laying the next on top
        self.cell, self.grid = 2.6 * R / g, None
        q = (np.arange(g) + .5) * self.cell - 1.3 * R
        X, Y = np.meshgrid(q, q, indexing='ij')
        self.grid = self.ground(X, Y)

    def uneven(self, P, k):
        P = np.asarray(P, float)
        return 2 * noise(np.stack([P[..., 0], P[..., 1], 0 * P[..., 0] + k], -1), 2.1, self.seed + k, 2) - 1

    def ground(self, x, y):
        x, y = np.asarray(x, float), np.asarray(y, float)
        P = np.stack([x, y], -1) / self.R
        r = np.hypot(P[..., 0], P[..., 1]) / (1 + .10 * np.where(np.hypot(x, y) > .5 * self.R, self.uneven(P, 1), 0))
        w = self.wall[::-1]
        z = np.interp(r, w[:, 0], w[:, 1])
        return np.where(r > 1, 0, z * (1 + .22 * self.uneven(P, 2) * ramp(r, .3, .6)))

    def spot(self, P):
        return tuple(np.clip(((np.asarray(P)[..., i] + 1.3 * self.R) / self.cell).astype(int), 0, len(self.grid) - 1) for i in (0, 1))

    def lay(self, at, way, length, wide, twig=False, bend=0., parts=2, kind=None):
        """A straw or twig that lies on what is already there."""
        way = unit(np.array([cos(way), sin(way)]))
        side = np.array([-way[1], way[0]])
        t = np.linspace(-.5, .5, 25)
        P = np.asarray(at) + way * (t * length)[:, None] + side * (bend * length * (t * t * 4 - 1))[:, None]
        thick = wide if twig else .0012
        under = np.maximum.reduce([self.grid[self.spot(P + side * k * wide / 2)] for k in (-1, 0, 1)])
        nodes = np.linspace(0, 24, parts + 1).round().astype(int)
        # as low as it can lie: each piece stays above everything under it
        z = under[nodes].copy()
        for _ in range(25):
            for k in range(parts):
                i = np.arange(nodes[k], nodes[k + 1] + 1)
                f = (i - i[0]) / (i[-1] - i[0])
                miss = (under[i] - (z[k] * (1 - f) + z[k + 1] * f)).max()
                if miss > 0:
                    z[k] += miss * .6
                    z[k + 1] += miss * .6
        floor = self.ground(P[:, 0], P[:, 1])
        run = np.interp(np.arange(25), nodes, z)
        if (run - floor).max() > .085 * self.R + .006 or np.abs(np.diff(z)).max() > .62 * length / parts:
            return False
        line = np.column_stack([P[nodes], z + thick * (.55 if twig else .8)])
        zs = np.interp(np.arange(25), nodes, z)
        for k in (-1, -.5, 0, .5, 1):
            s = self.spot(P + side * k * wide / 2)
            self.grid[s] = np.maximum(self.grid[s], zs + thick * 1.1)
        u = self.r.random() * .5
        self.laid = getattr(self, 'laid', 0) + 1
        if self.laid % (1, 2, 4)[LEVEL[0]]:
            return True
        if twig:
            self.tube(line, np.linspace(wide / 2, wide / 3, parts + 1), 3, (int(u * 512), 474, int(u * 512) + 200, 510))
        else:
            k = self.r.integers(STRAWS) if kind is None else kind
            self.strip(line, (*side, 0), wide, (int(u * 512), 401 + 12 * k, int(u * 512) + 220, 411 + 12 * k), across=1, tip=.5)
        return True

    def wreath(self, straws, twigs, inner=.60, wide=(.0035, .0075)):
        r, R = self.r, self.R
        left = {True: twigs, False: straws}
        for k in range(6000):
            if not left[True] + left[False]:
                break
            twig = left[True] > 0 and (left[False] == 0 or r.random() < .5)
            f, d = r.random() * tau, R * (inner + .04 + .42 * r.random() ** .9)
            way = f + pi / 2 + r.normal(0, .38 if d < .8 * R else .7)
            l = R * r.uniform(.28, .8)
            e = np.array([cos(f), sin(f)]) * d
            t = np.linspace(-.5, .5, 9)[:, None] * l * np.array([cos(way), sin(way)]) + e
            if np.hypot(*t.T).min() < inner * R or np.hypot(*t.T).max() > 1.14 * R:      # not into the hollow, where the eggs are
                continue
            left[twig] -= bool(self.lay(e, way, l, r.uniform(.6, 1) * wide[1] if twig else r.uniform(*wide), twig, parts=1))
        print('  not laid', left)


def egg(length, width, blunt=.12, around=10, rows=6):
    """An egg along x: corners, faces, places in the picture (0 to 1)."""
    t = np.linspace(0, pi, rows + 1)[1:-1]
    x = -np.cos(t)
    r = np.sin(t) * (1 - blunt * x)
    f = np.arange(around + 1) / around * tau
    V = np.vstack([np.stack([np.full(around + 1, a * length / 2), b * width / 2 * np.cos(f), b * width / 2 * np.sin(f)], -1) for a, b in zip(x, r)]
                  + [[[-length / 2, 0, 0]] * around, [[length / 2, 0, 0]] * around])
    q = (np.arange(around) + .5) / around
    U = np.vstack([np.stack([np.full(around + 1, (a + 1) / 2), f / tau], -1) for a in x] + [np.stack([0 * q + .01, q], -1), np.stack([0 * q + .99, q], -1)])
    w, n = around + 1, len(x)
    F = [(i * w + k, (i + 1) * w + k, (i + 1) * w + k + 1, i * w + k + 1) for i in range(n - 1) for k in range(around)]
    F += [(n * w + k, k, k + 1) for k in range(around)] + [(n * w + around + k, (n - 1) * w + k + 1, (n - 1) * w + k) for k in range(around)]
    return V, F, U


def half(length, width, seed, share=.56, around=10, thick=.0016):
    """The larger or smaller part of an opened egg, with a broken rim and an inside."""
    r = np.random.default_rng(seed)
    f = np.arange(around + 1) / around * tau
    cut = share + .13 * r.uniform(-1, 1, around)
    cut = np.append(cut, cut[0])
    steps, parts = (.36, .72, 1.0), []
    for grow, inside in ((0, False), (-thick, True)):
        V = []
        for s in steps:
            t = np.arccos(1 - 2 * cut * s)
            x = -np.cos(t)
            V.append(np.stack([x * (length / 2 + grow), np.sin(t) * (1 - .12 * x) * (width / 2 + grow) * np.cos(f), np.sin(t) * (1 - .12 * x) * (width / 2 + grow) * np.sin(f)], -1))
        V.append(np.array([[-length / 2 - grow, 0, 0]] * around))
        V = np.vstack(V)
        w, n = around + 1, len(steps)
        F = [(i * w + k, (i + 1) * w + k, (i + 1) * w + k + 1, i * w + k + 1) for i in range(n - 1) for k in range(around)] + [(n * w + k, k, k + 1) for k in range(around)]
        q = (np.arange(around) + .5) / around
        U = np.vstack([np.stack([.05 + .5 * s * cut * 1.4, f / tau], -1) for s in steps] + [np.stack([0 * q + .01, q], -1)])
        parts.append((V, [g[::-1] for g in F] if inside else F, U))
    return parts


def fall(nest, shapes, places, seconds=6):
    """Lets the shapes fall into the nest. Returns where each comes to rest."""
    if nest.seed in AT_REST:
        return AT_REST[nest.seed]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    S = bpy.context.scene
    bpy.ops.rigidbody.world_add()
    w = S.rigidbody_world
    w.substeps_per_frame, w.solver_iterations = 20, 40
    w.point_cache.frame_end = S.frame_end = int(seconds * 24)
    w.collection = bpy.data.collections.new('bodies')

    def body(name, V, F, kind):
        me = bpy.data.meshes.new(name)
        me.from_pydata((np.asarray(V) * GROW).tolist(), [], [tuple(int(i) for i in f) for f in F])
        me.update()
        o = bpy.data.objects.new(name, me)
        S.collection.objects.link(o)
        w.collection.objects.link(o)
        o.rigid_body.type = kind
        o.rigid_body.collision_shape = 'MESH' if kind == 'PASSIVE' else 'CONVEX_HULL'
        o.rigid_body.use_margin, o.rigid_body.collision_margin = True, .012
        o.rigid_body.friction, o.rigid_body.restitution = .7, 0
        o.rigid_body.linear_damping, o.rigid_body.angular_damping = .25, .5
        return o
    body('nest', *nest.earth, 'PASSIVE')
    # while they fall, a guard round the hollow keeps them from rolling over the edge
    f = np.arange(25) / 24 * tau
    guard = np.vstack([np.stack([.64 * nest.R * np.cos(f), .64 * nest.R * np.sin(f), 0 * f + z], -1) for z in (0, 1)])
    g = body('guard', guard, [(k, k + 1, k + 26, k + 25) for k in range(24)], 'PASSIVE')
    g.rigid_body.kinematic = True       # and halfway it goes, so that they lie by themselves
    half_way = S.frame_end // 2
    for f, z in ((1, 0), (half_way, 0), (half_way + 1, 90)):
        g.location.z = z
        g.keyframe_insert('location', frame=f)
    obs = []
    for k, ((V, F), (at, turn_)) in enumerate(zip(shapes, places)):
        o = body(f'egg{k}', V, F, 'ACTIVE')
        o.matrix_world = Matrix.Translation(Vector(at) * GROW) @ Matrix(turn_).to_4x4()
        obs.append(o)
    last = None
    for f in range(1, S.frame_end + 1):
        S.frame_set(f)
        now = [np.array(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world) for o in obs]
        still = max(np.abs(a - b).max() for a, b in zip(now, last)) if last else 9
        last = now
    print('  still moving at the end by', round(still / GROW, 6), 'units a frame')
    AT_REST[nest.seed] = [(m[:3, :3], m[:3, 3] / GROW) for m in last]
    return AT_REST[nest.seed]


def about(axis, a):
    return np.array(Matrix.Rotation(a, 3, axis))


def with_eggs(nest, count, length, width, rect, seed):
    r = np.random.default_rng(seed)
    V, F, U = egg(length, width, rows=fewer(5, 3), around=fewer(11, 5))
    x0, y0, x1, y1 = rect
    ring = count - 1 if count > 4 else count
    places = []
    for k in range(count):
        f = k / ring * tau + r.normal(0, .1)
        d = 0 if k >= ring else .30 * nest.R
        places.append(((d * cos(f), d * sin(f), nest.wall[:, 1].max() + length * (.6 + 1.05 * k)), about('Z', f + r.normal(0, .25)) @ about('X', r.random() * tau) @ about('Y', r.normal(0, .15))))
    rest = fall(nest, [(V, F)] * count, places)
    for M, o in rest:
        flip = r.random() < .5
        u = np.stack([x0 + 1 + (1 - U[:, 0] if flip else U[:, 0]) * (x1 - x0 - 2), y0 + 1 + U[:, 1] * (y1 - y0 - 2)], -1)
        nest.add(V @ M.T + o, F, u)
    # how deep any egg is inside another, measured against the flat faces of the other
    planes = [(unit(np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]])), V[f[0]]) for f in F]
    planes = [(n * np.sign(n @ c), c) for n, c in planes]
    worst = max(-max(n @ ((p @ M.T + o - o2) @ M2) - n @ c for n, c in planes) for i, (M, o) in enumerate(rest) for j, (M2, o2) in enumerate(rest) if i != j for p in V)
    under = max((nest.ground(*(V @ M.T + o)[:, :2].T) - (V @ M.T + o)[:, 2]).max() for M, o in rest)
    print('  eggs reach into each other by', round(max(worst, 0), 5), 'and into the ground by', round(max(under, 0), 5))
    return rest


def with_shells(nest, length, width, seed):
    r = np.random.default_rng(seed)
    cups = [half(length, width, 10 + k, s, around=fewer(10, 5)) for k, s in enumerate((.62, .5, .42, .58, .36))]
    places = []
    for k in range(len(cups)):
        f = k / len(cups) * tau
        d = .27 * nest.R
        places.append(((d * cos(f), d * sin(f), nest.wall[:, 1].max() + length * (.6 + 1.05 * k)), about('Z', f + r.normal(0, .6)) @ about('Y', (-pi / 2 + r.normal(0, .35)) if k % 5 < 3 else r.uniform(.2, 1.2))))
    rest = fall(nest, [c[0][:2] for c in cups], places)
    for c, (M, o) in zip(cups, rest):
        for (V, F, U), (x0, y0, x1, y1) in zip(c, (EGG, INNER)):
            nest.add(V @ M.T + o, F, np.stack([x0 + 1 + U[:, 0] * (x1 - x0 - 2), y0 + 1 + U[:, 1] * (y1 - y0 - 2)], -1))
    # splinters of shell between them, each a small bent piece lying on the ground
    taken = np.vstack([c[0][0] @ M.T + o for c, (M, o) in zip(cups, rest)])
    made = 0
    for _ in range(400):
        f, d = r.random() * tau, nest.R * r.uniform(.05, .95)
        p = np.array([d * cos(f), d * sin(f)])
        s = r.uniform(.005, .011)
        if np.hypot(*(taken[:, :2] - p).T).min() < s * 1.6 or made >= 16:
            continue
        a = np.sort(r.random(5)) * tau
        rim = np.stack([np.cos(a), np.sin(a)], -1) * s * r.uniform(.6, 1.1, 5)[:, None] + p
        g = nest.grid[nest.spot(rim)].max()
        slope = np.array([nest.grid[nest.spot(p + e)] - nest.grid[nest.spot(p - e)] for e in np.eye(2) * s]) / (2 * s)
        if np.abs(slope).max() > .7:
            continue
        z = nest.grid[nest.spot(p)] + (rim - p) @ slope
        z += max(0, (nest.grid[nest.spot(rim)] - z).max()) + .0006
        V = np.vstack([np.column_stack([rim, z]), [*p, z.mean() + s * .28]])
        box = (EGG, INNER)[made % 3 == 0]
        u = np.array([box[0] + 40, box[1] + 60]) + r.uniform(0, 40, 2)
        if LEVEL[0] < 2:
            nest.add(V, [(i, (i + 1) % 5, 5) for i in range(5)], u + np.vstack([(rim - p) / s * 12, [0, 0]]))
        taken = np.vstack([taken, [[*p, 0]]])
        made += 1
    print('  splinters', made)


def nests():
    a = Nest(.17, .38, .06, 3, around=26)
    a.wreath(170, 36, wide=(.0026, .0052))
    with_eggs(a, 6, .074, .057, EGG, 5)
    b = Nest(.09, .40, .10, 8, around=22)
    b.wreath(150, 30, wide=(.0018, .0034))
    with_eggs(b, 4, .046, .032, SPECK, 2)
    c = Nest(.125, .30, .07, 12, around=24)
    c.wreath(120, 26, wide=(.0022, .0044))
    with_shells(c, .062, .046, 4)
    return pictures(), dict(a=a, b=b, c=c), dict(leaf=1., far=.09, shade=.55)
