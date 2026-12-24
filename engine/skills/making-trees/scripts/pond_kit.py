"""What the prehistoric pond animals and plants share: light bodies made of rings, fins, teeth and claws, two pictures of
512 points painted from formulas, one skeleton with smooth weights, movements, and the export. Run make_pond.py, not this.

Lengths are scene units (1 is 10 cm). The animals face -Y, z is up, and x > 0 is their own left side.
A motion is a function of the time in seconds that returns {bone: (rotation, offset)}, both along the axes of the model,
as a turn around the joint on top of the parent's.
"""
import os
import tempfile
from math import cos, pi, sin, tau

import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector

SIZE = 512
FINE = 4         # every point of a picture is the average of 4 x 4, so thin lines stay clean
FPS = 30
X, Y, Z = np.eye(3)


# ---- small mathematics

def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def ramp(x, a, b):
    """0 before a, 1 after b, smooth between."""
    return smooth((np.asarray(x, float) - a) / (b - a))


def mix(a, b, t):
    t = np.asarray(t, float)
    return np.asarray(a, float) * (1 - t[..., None]) + np.asarray(b, float) * t[..., None]


def turn(axis, degrees):
    a = np.asarray(axis, float)
    a = a / np.linalg.norm(a)
    r = np.radians(degrees)
    K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + sin(r) * K + (1 - cos(r)) * K @ K


def hash3(i, j, k, seed):
    h = np.sin(i * 127.1 + j * 311.7 + k * 74.7 + seed * 19.19) * 43758.5453
    return h - np.floor(h)


def noise(P, scale, seed=0, octaves=3):
    """Soft spots between 0 and 1. scale: how many of them fit in one unit."""
    out, weight = 0, 0
    for o in range(octaves):
        Q = np.asarray(P, float) * scale * 2 ** o + 37.3
        i = np.floor(Q)
        f = smooth(Q - i)
        v = 0
        for dx in (0, 1):
            for dy in (0, 1):
                for dz in (0, 1):
                    w = (f[..., 0] if dx else 1 - f[..., 0]) * (f[..., 1] if dy else 1 - f[..., 1]) * (f[..., 2] if dz else 1 - f[..., 2])
                    v = v + w * hash3(i[..., 0] + dx, i[..., 1] + dy, i[..., 2] + dz, seed + o)
        out, weight = out + v * .5 ** o, weight + .5 ** o
    return out / weight


def soft(h, r):
    """Blurred by about r points."""
    for axis in (0, 1):
        for _ in range(2):
            q = np.pad(h, [(r + 1, r) if k == axis else (0, 0) for k in (0, 1)], 'edge').cumsum(axis)
            n = h.shape[axis]
            h = (np.take(q, np.arange(2 * r + 1, n + 2 * r + 1), axis) - np.take(q, np.arange(n), axis)) / (2 * r + 1)
    return h


def ridges(P, scale, seed=0, octaves=3):
    """Thin, winding lines: 1 on the line, 0 between."""
    return 1 - 2 * np.abs(noise(P, scale, seed, octaves) - .5)


def cells(u, v, seed=0, loose=.8):
    """Uneven plates, one in each square of u, v. Returns (distance to the edge, a number for each plate)."""
    i, j = np.floor(u), np.floor(v)
    first, second, name = np.full(u.shape, 9.), np.full(u.shape, 9.), np.zeros(u.shape)
    for di in (-1, 0, 1):
        for dj in (-1, 0, 1):
            a, b = i + di, j + dj
            x, y = a + .5 + loose * (hash3(a, b, 0, seed) - .5), b + .5 + loose * (hash3(a, b, 1, seed) - .5)
            d = np.hypot(u - x, v - y)
            near = d < first
            second = np.where(near, first, np.minimum(second, d))
            name = np.where(near, hash3(a, b, 2, seed), name)
            first = np.where(near, d, first)
    return second - first, name


def curve(points, n):
    """n points, evenly spaced, on a smooth line through the given ones."""
    p = np.asarray(points, float)
    if len(p) == 2:
        return p[0] + (p[1] - p[0]) * np.linspace(0, 1, n)[:, None]
    q = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    out = []
    for k in range(1, len(q) - 2):
        t = np.linspace(0, 1, 24, endpoint=k == len(q) - 3)[:, None]
        a, b, c, d = q[k - 1:k + 3]
        out.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t ** 2 + (3 * b - a - 3 * c + d) * t ** 3))
    out = np.vstack(out)
    s = np.append(0, np.cumsum(np.linalg.norm(np.diff(out, axis=0), axis=1)))
    return np.stack([np.interp(np.linspace(0, s[-1], n), s, out[:, i]) for i in range(out.shape[1])], 1)


# ---- shapes

class Model:
    def __init__(self, name):
        self.name = name
        self.V, self.F, self.UV, self.W, self.N = [], [], [], [], 0
        self.colour = np.zeros((SIZE, SIZE, 3)) + .4
        self.normal = np.zeros((SIZE, SIZE, 3)) + [0, 0, 1]
        self.painted = np.zeros((SIZE, SIZE), bool)
        self.groove, self.rough, self.shade, self.deep = .16, .42, .6, 1.2
        self.bones, self.clips = {}, []

    def add(self, V, F, UV, W, out=None):
        """W: {bone: weight for each vertex}. out: where outside is, as the direction of each face; None keeps the order."""
        self.V.append(np.asarray(V, float))
        self.UV.append(np.asarray(UV, float))
        self.F += [tuple(int(i) + self.N for i in f) for f in F]
        self.W.append({b: np.broadcast_to(np.asarray(w, float), len(V)) for b, w in W.items()})
        self.N += len(V)

    @staticmethod
    def solid(V, F):
        """Turns the faces of a closed shape outside out."""
        v = 0
        for f in F:
            for i in range(1, len(f) - 1):
                v += np.dot(V[f[0]], np.cross(V[f[i]], V[f[i + 1]]))
        return [f[::-1] for f in F] if v < 0 else F

    def paint(self, rect, surface, look):
        """rect: x0, y0, x1, y1 in points of the picture. surface(s, a) gives places, look(P, s, a) a colour (as on a
        screen, 0 to 1) and a height in units."""
        x0, y0, x1, y1 = rect
        m = 3       # a little further than the edge, so that nothing shines through from next to it
        px, py = np.arange(max(0, x0 - m), min(SIZE, x1 + m)), np.arange(max(0, y0 - m), min(SIZE, y1 + m))
        inside = (np.arange(FINE) + .5) / FINE
        s, a = np.meshgrid(((px[:, None] + inside).ravel() - x0) / (x1 - x0), ((py[:, None] + inside).ravel() - y0) / (y1 - y0))
        s, a = np.clip(s, 0, 1), np.clip(a, 0, 1)
        P = surface(s, a)
        c, h = look(P, s, a)
        h = np.broadcast_to(h, s.shape)
        du = np.linalg.norm(np.gradient(P, axis=1), axis=-1)
        dv = np.linalg.norm(np.gradient(P, axis=0), axis=-1)
        small = 1e-5 + .25 * np.median(du + dv)
        n = np.stack([-np.gradient(h, axis=1) / np.maximum(du, small), -np.gradient(h, axis=0) / np.maximum(dv, small), np.ones(s.shape)], -1)
        n[..., :2] = np.clip(n[..., :2], -1.3, 1.3)
        c = np.broadcast_to(c, (*s.shape, 3))
        # dirt and shade gather in the grooves, and the high places are worn lighter
        low = h - soft(h, 2 * FINE)
        if low.std() > 1e-9:
            c = c * (1 + self.groove * np.clip(low / (2.2 * low.std()), -1, 1))[..., None]
        n = n / np.linalg.norm(n, axis=-1, keepdims=True)

        def small_(q):
            return q.reshape(len(py), FINE, len(px), FINE, 3).mean((1, 3))
        spot = np.ix_(py, px)
        self.colour[spot], self.painted[spot] = small_(np.clip(c, 0, 1)), True
        n = small_(n)
        self.normal[spot] = n / np.linalg.norm(n, axis=-1, keepdims=True)

    def place(self, rect, s, a):
        x0, y0, x1, y1 = rect
        return np.stack([(x0 + s * (x1 - x0)) / SIZE, (y0 + a * (y1 - y0)) / SIZE], -1)

    def tube(self, rows, around, rect, look, weights, along=None, side=X, both=False, rings=None, stretch=None):
        """A body from rings. rows: [place on the line (y, z) or (x, y, z), half width, height above, height below,
        roundness above, roundness below]; 2 is an oval, more is boxy, less is pointed. The same half of the picture is
        used for both sides. weights(P, s) gives {bone: weight}. both: make the mirrored one as well, then weights gets
        'L' or 'R' too. stretch: [(s, share)] gives parts of the length more room in the picture."""
        C = np.array([(0, *r[0]) if len(r[0]) == 2 else r[0] for r in rows], float)
        R = np.array([list(r[1:4]) + [r[4] if len(r) > 4 else 2, r[5] if len(r) > 5 else (r[4] if len(r) > 4 else 2)] for r in rows], float)
        if rings:       # more rings than were written down, on a smooth line
            at = np.append(0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1)))
            all_ = np.hstack([C, R])
            t = np.unique(np.concatenate([np.linspace(0, at[-1], rings)[1:-1], [0, at[-1]]]))
            slope = np.gradient(all_, at, axis=0)
            k = np.clip(np.searchsorted(at, t, 'right') - 1, 0, len(at) - 2)
            h = at[k + 1] - at[k]
            q = ((t - at[k]) / h)[:, None]
            # smooth, but never beyond the two rows on either side
            both_ = (all_[k] * (1 + 2 * q) * (1 - q) ** 2 + all_[k + 1] * q * q * (3 - 2 * q)
                     + slope[k] * h[:, None] * q * (1 - q) ** 2 - slope[k + 1] * h[:, None] * q * q * (1 - q))
            low, high = np.minimum(all_[k], all_[k + 1]), np.maximum(all_[k], all_[k + 1])
            both_ = np.clip(both_, low - .06 * (high - low), high + .06 * (high - low))
            C, R = both_[:, :3], both_[:, 3:]
        T = np.gradient(C, axis=0)
        T /= np.linalg.norm(T, axis=1, keepdims=True)
        S = np.asarray(side, float) if np.ndim(side) == 2 else np.tile(np.asarray(side, float), (len(C), 1))
        S = S - (S * T).sum(1, keepdims=True) * T
        S /= np.linalg.norm(S, axis=1, keepdims=True)
        U = np.cross(S, T)
        U *= np.where(U[:, 2:] < 0, -1, 1) if np.abs(U[:, 2]).mean() > .3 else 1
        at = np.append(0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1)))
        at /= at[-1]
        grid = np.linspace(0, 1, 400)
        room = np.append(0, np.cumsum(np.interp((grid[1:] + grid[:-1]) / 2, *zip(*stretch)) if stretch else np.ones(399)))
        room /= room[-1]

        def surface(s, a, sign=1):
            s = np.interp(s, room, grid)
            f = -pi / 2 + pi * np.asarray(a)
            c, z = np.abs(np.cos(f)), np.sin(f)
            c3 = np.stack([np.interp(s, at, C[:, i]) for i in range(3)], -1)
            s3 = np.stack([np.interp(s, at, S[:, i]) for i in range(3)], -1)
            u3 = np.stack([np.interp(s, at, U[:, i]) for i in range(3)], -1)
            w, up, low, nu, nl = (np.interp(s, at, R[:, i]) for i in range(5))
            n = np.where(z >= 0, nu, nl)
            return c3 + s3 * (sign * w * c ** (2 / n))[..., None] + u3 * (np.where(z >= 0, up, low) * np.sign(z) * np.abs(z) ** (2 / n))[..., None]
        if look:        # without a look it shares a picture that is painted already
            self.paint(rect, surface, look)
        n = around // 2
        us = np.interp(at, grid, room)
        V, UV, F = [], [], []
        for u in us:
            a = np.arange(around) / n
            a = np.where(a > 1, 2 - a, a)
            sign = np.where(np.arange(around) > n, -1, 1)
            V.append(np.stack([surface(np.array(u), q, g) for q, g in zip(a, sign)]))
            UV.append(self.place(rect, np.full(around, u), a))
        ends = len(us) * around
        V = np.vstack(V + [(V[0].mean(0) + (C[0] - C[1]) * .0)[None], V[-1].mean(0)[None]])
        UV = np.vstack(UV + [self.place(rect, np.array([0.]), np.array([.5])), self.place(rect, np.array([1.]), np.array([.5]))])
        for k in range(len(us) - 1):
            for i in range(around):
                j = (i + 1) % around
                F.append((k * around + i, (k + 1) * around + i, (k + 1) * around + j, k * around + j))
        for i in range(around):
            j = (i + 1) % around
            F += [(ends, i, j), (ends + 1, (len(us) - 1) * around + j, (len(us) - 1) * around + i)]
        F = self.solid(V, F)
        s = np.append(np.repeat(at, around), [0, 1])
        self.twice(V, F, UV, weights, s, both)
        return surface

    def twice(self, V, F, UV, weights, s, both):
        if both:
            self.add(V, F, UV, weights(V, s, 'L'))
            self.add(V * [-1, 1, 1], [f[::-1] for f in F], UV, weights(V, s, 'R'))
        else:
            self.add(V, F, UV, weights(V, s))

    def fin(self, base, tip, nu, nv, thick, rect, look, weights, both=False, bow=0.0, across=None):
        """A thin sheet with two sides from the line `base` to the line `tip`. bow: how far its middle bulges.
        weights(P, v) gives {bone: weight} with v from 0 at the base to 1 at the tip."""
        def three(q):
            return np.array([(0, *p) if len(p) == 2 else p for p in q], float)
        fine = 60
        A, B = curve(three(base), fine), curve(three(tip), fine)
        normal = np.cross(A[-1] - A[0], (B - A).mean(0)) if across is None else np.asarray(across, float)
        normal = normal / np.linalg.norm(normal)

        def surface(s, a, side=0):
            k = np.asarray(s) * (fine - 1)
            p, q = (np.stack([np.interp(k, np.arange(fine), M[:, i]) for i in range(3)], -1) for M in (A, B))
            a = np.asarray(a)
            t = side * thick * np.sin(pi * np.clip(s, 0, 1)) ** .5 * (1 - a) ** .7 + bow * np.sin(pi * a / 2) * np.sin(pi * np.asarray(s))
            return p + (q - p) * a[..., None] + normal * t[..., None]
        self.paint(rect, surface, look)
        s, a = np.meshgrid(np.linspace(0, 1, nu + 1), np.linspace(0, 1, nv + 1))
        s, a = s.ravel(), a.ravel()
        rim = (s == 0) | (s == 1) | (a == 1)
        one, other = surface(s, a, 1), surface(s, a, -1)
        number = np.where(rim, np.arange(len(s)), 0)
        number[~rim] = len(s) + np.arange((~rim).sum())
        V, UV = np.vstack([one, other[~rim]]), self.place(rect, np.append(s, s[~rim]), np.append(a, a[~rim]))
        F = []
        for j in range(nv):
            for i in range(nu):
                q = (j * (nu + 1) + i, j * (nu + 1) + i + 1, (j + 1) * (nu + 1) + i + 1, (j + 1) * (nu + 1) + i)
                F += [q, tuple(number[k] for k in q[::-1])]
        n = np.cross(one[1] - one[0], one[nu + 1] - one[0])
        if np.dot(n, normal) < 0:
            F = [f[::-1] for f in F]
        F = [g for f in F for g in [tuple(dict.fromkeys(f))] if len(g) > 2]
        self.twice(V, F, UV, weights, np.append(a, a[~rim]), both)
        return surface

    def cone(self, base, tip, radius, rect, weights, sides=3, both=True):
        """A tooth, claw or spike. Its picture is one flat colour, painted with `flat`."""
        base, tip = np.asarray(base, float), np.asarray(tip, float)
        d = tip - base
        a = np.cross(d, X if abs(d[0]) < .8 * np.linalg.norm(d) else Z)
        a /= np.linalg.norm(a)
        b = np.cross(d, a) / np.linalg.norm(d)
        r = np.broadcast_to(radius, 2)
        V = np.vstack([[base + r[0] * a * cos(tau * i / sides) + r[1] * b * sin(tau * i / sides) for i in range(sides)], tip])
        UV = np.vstack([self.place(rect, np.full(sides, .2), np.linspace(.2, .8, sides)), self.place(rect, np.array([.85]), np.array([.5]))])
        F = self.solid(V - V.mean(0), [(i, (i + 1) % sides, sides) for i in range(sides)] + [tuple(range(sides))[::-1]])[:-1]
        self.twice(V, F, UV, (lambda P, s, side=None: weights(side) if callable(weights) else weights), None, both)

    def flat(self, rect, root, tip):
        def look(P, s, a):
            return mix(root, tip, ramp(s, .2, .8)), 0
        self.paint(rect, lambda s, a: np.stack([s, a, 0 * s], -1), look)

    def eye(self, surface, y, z, radius, rect, look, weights, bulge=.4, sink=.12, out=None):
        """An eye on both sides, lying in the skin at the place (y, z) seen from the side. look(r, x, y) gives its colour,
        with r from 0 in the middle to 1 at the rim, x to the front and y up."""
        s, a = np.meshgrid(np.linspace(0, 1, 700), np.linspace(.02, .98, 300))
        P = surface(s, a)
        k = np.unravel_index(np.hypot(P[..., 1] - y, P[..., 2] - z).argmin(), s.shape)
        at = P[k]
        d = 6
        n = np.cross(P[k[0], min(k[1] + d, 699)] - P[k[0], max(k[1] - d, 0)], P[min(k[0] + d, 299), k[1]] - P[max(k[0] - d, 0), k[1]])
        n = n / np.linalg.norm(n) * (1 if n[0] > 0 else -1)
        if out is not None:
            n = n + np.asarray(out, float)
            n /= np.linalg.norm(n)
        f = np.cross(n, Z)      # to the front
        f /= np.linalg.norm(f)
        f = f if f[1] < 0 else -f
        u = np.cross(f, n)
        u = u if u[2] > 0 else -u
        at = at - n * radius * sink
        V, UV, F = [at + n * radius * bulge], [(.5, .5)], []
        c = 12
        for r, h in ((.5, .87), (.85, .5), (1.08, -.1)):
            for i in range(c):
                q = tau * i / c
                V.append(at + radius * (r * (f * cos(q) + u * sin(q)) + n * h * bulge))
                UV.append((.5 + .45 * r * cos(q), .5 + .45 * r * sin(q)))
        for i in range(c):
            j = (i + 1) % c
            F += [(0, 1 + i, 1 + j)] + [(1 + c * e + i, 1 + c * e + c + i, 1 + c * e + c + j, 1 + c * e + j) for e in (0, 1)]
        V, UV = np.array(V), np.array(UV)
        if np.dot(np.cross(V[1] - V[0], V[2] - V[0]), n) < 0:
            F = [q[::-1] for q in F]
        self.twice(V, F, self.place(rect, UV[:, 0], UV[:, 1]), (lambda P, s, side=None: weights), None, True)

        def paint(P, s, a):
            x, y = (s - .5) / .45, (a - .5) / .45
            return look(np.hypot(x, y), x, y), 0
        self.paint(rect, lambda s, a: np.stack([s, a, 0 * s], -1), paint)
        return at

    # ---- skeleton and movements

    def bone(self, name, parent, head, tail):
        self.bones[name] = (parent, np.array(head, float), np.array(tail, float))

    def clip(self, name, seconds, motion):
        self.clips.append((name, seconds, motion))

    def world(self, pose):
        out = {}
        for n, (parent, head, _) in self.bones.items():
            R, o = pose.get(n, (None, None))
            R = np.eye(3) if R is None else R
            o = np.zeros(3) if o is None else np.asarray(o, float)
            A, a = out[parent] if parent else (np.eye(3), np.zeros(3))
            out[n] = (A @ R, A @ (head + o - R @ head) + a)
        return out

    def skin(self, pose):
        w = self.world(pose)
        R, o = np.stack([w[n][0] for n in self.bones]), np.stack([w[n][1] for n in self.bones])
        return np.einsum('vb,bij,vj->vi', self.weight, R, self.co) + self.weight @ o

    def finish(self, folder, origin=(0, 0, 0)):
        """Everything into one .glb. Prints what a careful eye would want to know."""
        bpy.ops.wm.read_factory_settings(use_empty=True)
        scene = bpy.context.scene
        scene.render.fps, scene.render.fps_base = FPS, 1
        shift = np.asarray(origin, float)
        self.co = np.vstack(self.V) - shift
        self.bones = {n: (p, h - shift, t - shift) for n, (p, h, t) in self.bones.items()}
        self.colour[~self.painted] = self.colour[self.painted].mean(0)
        ob = mesh(self.name, self.co, self.F, np.vstack(self.UV), None)
        shadow = bake_shadow(ob, .35 * np.ptp(self.co, axis=0).min())
        self.colour *= (1 - self.shade + self.shade * shadow)[..., None]
        # the lamps in a tank are bright: deeper and a little fuller colours look right there
        c = self.colour ** self.deep
        self.colour = np.clip(c.mean(-1, keepdims=True) + 1.10 * (c - c.mean(-1, keepdims=True)), 0, 1)
        ob.data.materials.append(material(self.name, self.colour, self.normal, self.rough))
        names = list(self.bones)
        W = np.zeros((self.N, len(names)))
        k = 0
        for V, w in zip(self.V, self.W):
            for b, q in w.items():
                W[k:k + len(V), names.index(b)] += q
            k += len(V)
        np.put_along_axis(W, np.argsort(W, 1)[:, :-4], 0, 1)
        assert W.sum(1).min() > 1e-6, 'a vertex without a bone'
        self.weight = W / W.sum(1, keepdims=True)
        ar = bpy.data.armatures.new(self.name)
        rig = bpy.data.objects.new(self.name + '-rig', ar)
        scene.collection.objects.link(rig)
        bpy.context.view_layer.objects.active = rig
        bpy.ops.object.mode_set(mode='EDIT')
        for n, (parent, head, tail) in self.bones.items():
            e = ar.edit_bones.new(n)
            e.head, e.tail = head, tail
            e.align_roll(Vector((0, 0, 1)) if abs((e.tail - e.head).normalized().z) < .9 else Vector((0, 1, 0)))
            if parent:
                e.parent = ar.edit_bones[parent]
        bpy.ops.object.mode_set(mode='OBJECT')
        for b, n in enumerate(names):
            g = ob.vertex_groups.new(name=n)
            for i in np.nonzero(self.weight[:, b] > 1e-3)[0]:
                g.add([int(i)], float(self.weight[i, b]), 'REPLACE')
        ob.parent = rig
        ob.modifiers.new('Skeleton', 'ARMATURE').object = rig
        for q in rig.pose.bones:
            q.rotation_mode = 'QUATERNION'
        self.report(ob)
        self.bake(rig, {n: np.array(ar.bones[n].matrix_local.to_3x3()) for n in names})
        export(os.path.join(folder, self.name + '.glb'), True)

    def report(self, ob):
        e = np.empty(len(ob.data.edges) * 2, int)
        ob.data.edges.foreach_get('vertices', e)
        a, b = e.reshape(-1, 2).T
        rest = np.linalg.norm(self.co[a] - self.co[b], axis=1)
        size = np.ptp(self.co, axis=0)
        ok = rest > .01 * size.max()
        print('MODEL', self.name, sum(len(f) - 2 for f in self.F), 'triangles', len(self.bones), 'bones, size', size.round(3), 'lowest', self.co.min(0).round(3))
        for name, seconds, motion in self.clips:
            gap = np.abs(self.skin(motion(0)) - self.skin(motion(seconds))).max()
            worst, least, where = 1, 1, None
            for t in np.linspace(0, seconds, 25):
                p = self.skin(motion(t))
                r = np.linalg.norm(p[a] - p[b], axis=1)[ok] / rest[ok]
                if r.max() > worst:
                    worst, where = r.max(), self.co[a[ok][r.argmax()]].round(3).tolist()
                least = min(least, r.min())
            step = np.abs(self.skin(motion(seconds)) - self.skin(motion(seconds - 1 / FPS))).max(), np.abs(self.skin(motion(1 / FPS)) - self.skin(motion(0))).max()
            print(f'  CLIP {name} {seconds}s loop gap {gap:.1e} steps {step[0]:.4f}/{step[1]:.4f} stretch {least:.2f}..{worst:.2f} at {where}')

    def bake(self, rig, rest):
        from bpy_extras import anim_utils
        ad = rig.animation_data_create()
        for name, seconds, motion in self.clips:
            count = round(seconds * FPS)
            poses = [motion(k / FPS) for k in range(count)]
            poses.append(poses[0])
            act = bpy.data.actions.new(name)
            act.use_fake_user = True
            slot = act.slots.new('OBJECT', rig.name)
            bag = anim_utils.action_ensure_channelbag_for_slot(act, slot)
            frames = np.arange(count + 1, dtype=float)
            for n, M in rest.items():
                quats, spots, last = [], [], None
                for p in poses:
                    R, o = p.get(n, (None, None))
                    q = Quaternion() if R is None else Matrix(M.T @ R @ M).to_quaternion()
                    if last and last.dot(q) < 0:
                        q.negate()
                    last = q
                    quats.append(q[:])
                    spots.append(np.zeros(3) if o is None else M.T @ np.asarray(o, float))
                for what, values in (('rotation_quaternion', np.array(quats)), ('location', np.array(spots))):
                    for i in range(values.shape[1]):
                        fc = bag.fcurves.new(f'pose.bones["{n}"].{what}', index=i, group_name=n)
                        fc.keyframe_points.add(count + 1)
                        fc.keyframe_points.foreach_set('co', np.stack([frames, values[:, i]], 1).ravel())
                        fc.keyframe_points.foreach_set('interpolation', np.ones(count + 1, int))
                        fc.update()
        first = bpy.data.actions[self.clips[0][0]]
        ad.action, ad.action_slot = first, first.slots[0]
        bpy.context.scene.frame_set(0)


def mesh(name, V, F, UV, mat):
    me = bpy.data.meshes.new(name)
    me.from_pydata(V.tolist(), [], F)
    me.uv_layers.new(name='UVMap')
    at = np.empty(len(me.loops), int)
    me.loops.foreach_get('vertex_index', at)
    me.uv_layers[0].data.foreach_set('uv', UV[at].astype('f').ravel())
    me.polygons.foreach_set('use_smooth', np.ones(len(me.polygons), bool))
    if mat:
        me.materials.append(mat)
    assert not me.validate(verbose=True), 'broken faces'
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    return ob


def bake_shadow(ob, far):
    """How much light reaches each point of the picture: 1 in the open, less in folds and under the body."""
    scene = bpy.context.scene
    scene.render.engine, scene.cycles.samples, scene.cycles.device = 'CYCLES', 48, 'CPU'
    scene.world = scene.world or bpy.data.worlds.new('w')
    scene.world.light_settings.distance = far
    m = bpy.data.materials.new('shadow')
    m.use_nodes = True
    im = bpy.data.images.new('shadow', SIZE, SIZE, alpha=False, float_buffer=True)
    im.colorspace_settings.name = 'Non-Color'
    node = m.node_tree.nodes.new('ShaderNodeTexImage')
    node.image = im
    m.node_tree.nodes.active = node
    ob.data.materials.append(m)
    bpy.ops.object.select_all(action='DESELECT')
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    im.pixels.foreach_set(np.ones(SIZE * SIZE * 4, 'f'))
    bpy.ops.object.bake(type='AO', margin=4, use_clear=False)
    a = np.empty(SIZE * SIZE * 4, 'f')
    im.pixels.foreach_get(a)
    ob.data.materials.clear()
    bpy.data.materials.remove(m)
    bpy.data.images.remove(im)
    a = a.reshape(SIZE, SIZE, 4)[..., 0]
    return np.clip(soft(a.astype(float), 1) * 1.08, 0, 1)


def material(name, colour, normal, rough=.48):
    folder = tempfile.mkdtemp()

    def picture(kind, a, plain):
        im = bpy.data.images.new(name + '-' + kind, SIZE, SIZE, alpha=False)
        im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
        px = np.ones((SIZE, SIZE, 4), 'f')
        px[..., :3] = a
        im.pixels.foreach_set(px.ravel())
        im.file_format = 'JPEG'
        path = os.path.join(folder, im.name + '.jpg')
        im.save(filepath=path, quality=94)
        bpy.data.images.remove(im)
        im = bpy.data.images.load(path)
        im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
        im.pack()
        return im
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    t, b = m.node_tree, m.node_tree.nodes['Principled BSDF']
    c, n = t.nodes.new('ShaderNodeTexImage'), t.nodes.new('ShaderNodeTexImage')
    c.image, n.image = picture('colour', colour, False), picture('normal', normal * .5 + .5, True)
    w = t.nodes.new('ShaderNodeNormalMap')
    t.links.new(c.outputs[0], b.inputs['Base Color'])
    t.links.new(n.outputs[0], w.inputs['Color'])
    t.links.new(w.outputs[0], b.inputs['Normal'])
    b.inputs['Metallic'].default_value, b.inputs['Roughness'].default_value = 0, rough
    return m


def export(path, moving):
    more = dict(export_animation_mode='ACTIONS', export_force_sampling=True, export_frame_step=1, export_optimize_animation_size=True,
                export_optimize_animation_keep_anim_armature=False, export_influence_nb=4) if moving else dict(export_animations=False)
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', export_yup=True, export_tangents=True, export_cameras=False, export_lights=False,
                              export_extras=True, export_image_format='AUTO', **more)
    print('SAVED', os.path.basename(path), os.path.getsize(path) // 1000, 'kB')


def chain(at, joints, names):
    """Smooth weights along a row of bones that start at `joints`, for vertices at `at`."""
    joints = np.asarray(joints, float)
    ends = np.append(joints, 2 * joints[-1] - joints[-2])
    mid = (ends[:-1] + ends[1:]) / 2
    on = [np.ones(len(at))] + [ramp(at, mid[i - 1], mid[i]) for i in range(1, len(joints))] + [np.zeros(len(at))]
    return {n: on[i] - on[i + 1] if i + 1 < len(joints) else on[i] for i, n in enumerate(names)}


def over(weights, part, bones):
    """Hand `part` of the weight over to other bones."""
    out = {b: w * (1 - part) for b, w in weights.items()}
    for b, w in bones.items():
        out[b] = out.get(b, 0) + part * w
    return out


def sway(joints, end, wide, turns, phase):
    """Turns of a row of bones, in degrees about z, each on top of the one before, for a wave that runs to the tail.
    wide(s): how far each place swings to the side, as a part of the length, with s from 0 at the snout to 1 at the end."""
    y = np.append(joints, end)
    s = (y - y[0]) / (y[-1] - y[0])
    x = wide(s) * np.sin(tau * (phase - turns * s))
    yaw = -np.degrees(np.arctan2(np.diff(x), np.diff(s)))
    return np.append(yaw[0], np.diff(yaw))
