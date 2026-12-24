"""What the nests and prehistoric plants share: a picture of 512 points with cut-out leaves, trunks, twigs and leaves from
simple strips, soft shade in the corners, and the export with the parts "a", "b" and "c". Needs pond_kit.py beside it.
Run make_grove.py, not this. Lengths are scene units (1 is 10 cm), z is up, and every part stands on its origin.
"""
import json
import os
import struct
import tempfile

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

from pond_kit import FINE, SIZE, curve, hash3, mix, noise, ramp, smooth, soft, turn  # noqa: F401

Z = np.array([0, 0, 1.])
LEVEL = [0]     # 0 is the full plant; 1 and 2 make the same one from fewer triangles, for further away


def fewer(count, least):
    """How many pieces are left of so many."""
    return count if LEVEL[0] == 0 else max(least, round(count / (1.8 if LEVEL[0] == 1 else 3.2)))


def thinned(P, *more, least=1):
    """The same line with fewer points."""
    n = fewer(len(P) - 1, least)
    k = np.linspace(0, len(P) - 1, n + 1).round().astype(int)
    return (P[k], *(m[k] if np.ndim(m) and len(m) == len(P) else m for m in more))


def rgb(h):
    return np.array([int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)])


def unit(v):
    v = np.asarray(v, float)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


class Picture:
    def __init__(self, name, cut):
        self.name, self.cut = name, cut
        self.colour, self.alpha = np.zeros((SIZE, SIZE, 3)) + .3, np.zeros((SIZE, SIZE)) + (0 if cut else 1)
        self.normal, self.deep, self.full, self.rough, self.green = np.zeros((SIZE, SIZE, 3)) + [0, 0, 1], 1.15, 1.12, .6, None

    def paint(self, rect, size, look):
        """rect: x0, y0, x1, y1 in points. size: its length and width in units. look(x, y) gets places in units, with x
        along and y across, and gives a colour (0 to 1), how solid it is (0 or 1) and a height in units."""
        if LEVEL[0]:
            return      # it shares the picture of the full one
        x0, y0, x1, y1 = rect
        inside = (np.arange(FINE) + .5) / FINE
        gx, gy = (np.arange(x1 - x0)[:, None] + inside).ravel() / (x1 - x0), (np.arange(y1 - y0)[:, None] + inside).ravel() / (y1 - y0)
        x, y = np.meshgrid(gx * size[0], gy * size[1])
        c, a, h = look(x, y)
        c, a, h = np.broadcast_to(c, (*x.shape, 3)), np.broadcast_to(a, x.shape).astype(float), np.broadcast_to(h, x.shape).astype(float)
        low = h - soft(h, 2 * FINE)
        if low.std() > 1e-9:
            c = c * (1 + .2 * np.clip(low / (2.2 * low.std()), -1, 1))[..., None]
        n = np.stack([-np.gradient(h, gx[1] * size[0] - gx[0] * size[0], axis=1), -np.gradient(h, gy[1] * size[1] - gy[0] * size[1], axis=0), np.ones(x.shape)], -1)
        n[..., :2] = np.clip(n[..., :2], -1.2, 1.2) * (a > .5)[..., None]

        def small(q):
            return q.reshape(y1 - y0, FINE, x1 - x0, FINE, -1).mean((1, 3))
        w = small(a)
        spot = np.s_[y0:y1, x0:x1]
        solid = small(np.clip(c, 0, 1) * a[..., None]) / np.maximum(w, 1e-6)
        # the colour goes on outside the leaf, so that no dark rim shows
        have, spread = w[..., 0] > .02, solid * (w > .02)
        for _ in range(9):
            k = np.pad(have.astype(float), 1)
            s = np.pad(spread * have[..., None], ((1, 1), (1, 1), (0, 0)))
            near = sum(np.roll(k, d, (0, 1))[1:-1, 1:-1] for d in ((0, 1), (1, 0), (0, -1), (-1, 0)))
            sums = sum(np.roll(s, d, (0, 1))[1:-1, 1:-1] for d in ((0, 1), (1, 0), (0, -1), (-1, 0)))
            new = ~have & (near > 0)
            spread[new] = sums[new] / near[new][:, None]
            have = have | new
        plain = solid[w[..., 0] > .5].mean(0) if (w > .5).any() else np.array([.3, .3, .2])
        self.colour[spot] = np.where(have[..., None], spread, plain)
        self.alpha[spot], self.normal[spot] = w[..., 0], unit(small(unit(n)))

    def material(self):
        folder = tempfile.mkdtemp()
        c = np.clip(self.colour, 0, 1) ** self.deep
        c = np.clip(c.mean(-1, keepdims=True) + self.full * (c - c.mean(-1, keepdims=True)), 0, 1)

        if self.green is not None:      # the greens get the mean colour of the plants that are in the tanks already
            leafy = ramp(c[..., 1] / np.maximum(c[..., 0], 1e-3), .98, 1.14) * (self.alpha > .5)
            mean = (c * leafy[..., None]).sum((0, 1)) / leafy.sum()
            gain = np.asarray(self.green, float) / 255 / mean
            c = np.clip(c * (1 + (gain - 1) * ramp(c[..., 1] / np.maximum(c[..., 0], 1e-3), .98, 1.14)[..., None]), 0, 1)

        def picture(kind, a, plain, ending):
            im = bpy.data.images.new(self.name + '-' + kind, SIZE, SIZE, alpha=ending == 'PNG')
            im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
            im.alpha_mode = 'CHANNEL_PACKED'
            px = np.ones((SIZE, SIZE, 4), 'f')
            px[..., :a.shape[-1]] = a
            im.pixels.foreach_set(px.ravel())
            im.file_format = ending
            path = os.path.join(folder, im.name + ('.png' if ending == 'PNG' else '.jpg'))
            im.save(filepath=path, quality=93)
            bpy.data.images.remove(im)
            im = bpy.data.images.load(path)
            im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
            im.alpha_mode = 'CHANNEL_PACKED'
            im.pack()
            return im
        m = bpy.data.materials.new(self.name)
        m.use_nodes = True
        t, b = m.node_tree, m.node_tree.nodes['Principled BSDF']
        i, n, w = (t.nodes.new(k) for k in ('ShaderNodeTexImage', 'ShaderNodeTexImage', 'ShaderNodeNormalMap'))
        i.image = picture('colour', np.dstack([c, self.alpha]) if self.cut else c, False, 'PNG' if self.cut else 'JPEG')
        n.image = picture('normal', self.normal * .5 + .5, True, 'JPEG')
        t.links.new(i.outputs[0], b.inputs['Base Color'])
        if self.cut:
            t.links.new(i.outputs[1], b.inputs['Alpha'])
        t.links.new(n.outputs[0], w.inputs['Color'])
        t.links.new(w.outputs[0], b.inputs['Normal'])
        b.inputs['Metallic'].default_value, b.inputs['Roughness'].default_value = 0, self.rough
        if not self.cut:
            return [m]
        # The same picture without holes, for wood. It comes first in the file: that is how the engine knows it.
        w = m.copy()
        w.name = self.name + '-wood'
        for link in [l for l in w.node_tree.links if l.to_socket.name == 'Alpha']:
            w.node_tree.links.remove(link)
        return [w, m]


class Part:
    """One plant or nest, from tubes, strips and closed shapes."""
    def __init__(self, seed=0):
        self.V, self.F, self.UV, self.B, self.C, self.N = [], [], [], [], [], 0
        self.W = []      # for every face whether it is wood
        self.tint = np.ones(3)      # the colour of what is added next
        self.r = np.random.default_rng(seed)

    def add(self, V, F, UV, lean=None, wood=False):
        """wood: trunks and thick branches, which stay firm and stop animals; the rest are leaves, which move in the breeze.
        lean: a direction towards which the light on it is bent, as leaves in a crown are lit like the crown."""
        self.V.append(np.asarray(V, float))
        self.UV.append(np.asarray(UV, float) / SIZE)
        self.B.append(np.broadcast_to(np.zeros(3) if lean is None else np.asarray(lean, float), (len(V), 3)))
        self.C.append(np.broadcast_to(self.tint, (len(V), 3)))
        self.F += [tuple(int(i) + self.N for i in f) for f in F]
        self.W += [wood] * len(F)
        self.N += len(V)

    def leaf_tint(self, old=0., wide=.13):
        """Every leaf its own green; old ones turn yellow and darker."""
        r = self.r
        k = r.normal(0, 1, 2)
        self.tint = np.array([.86 + .10 * k[1] + .22 * old, .86, .80 - .06 * k[1] - .1 * old]) * np.clip(1 + wide * k[0] - .10 * old, .6, 1.25)

    @property
    def triangles(self):
        return sum(len(f) - 2 for f in self.F)

    def tube(self, line, radius, sides, rect, repeat=1, wrap=1, lump=None, caps=False, start=0., first=None, lean=None, exact=False, wood=False):
        """repeat: how often the picture comes along the line. lump(i, angle) makes the radius uneven."""
        P = np.asarray(line, float)
        if not exact:
            if repeat == 1 and lump is None:
                P, radius = thinned(P, np.asarray(radius, float) if np.ndim(radius) else radius)
            sides = fewer(sides, 3 if sides < 7 else 5)
        n = len(P)
        R = np.broadcast_to(np.asarray(radius, float), n)
        T = unit(np.gradient(P, axis=0))
        side = np.cross(T[0], first if first is not None else (Z if abs(T[0][2]) < .8 else [0, 1., 0]))
        x0, y0, x1, y1 = rect
        at = np.append(0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1)))
        u = start + at / at[-1] * repeat
        if repeat != 1:
            u = np.where(np.abs(u - np.round(u)) < .06, np.round(u), u)
        V, UV, F, rows = [], [], [], []
        for i in range(n):
            side = unit(side - T[i] * np.dot(side, T[i]))
            up = np.cross(T[i], side)
            f = np.arange(sides + 1) / sides * 2 * np.pi
            r = R[i] * (1 if lump is None else lump(i, f % (2 * np.pi - 1e-9)))
            ring = P[i] + (side * np.cos(f)[:, None] + up * np.sin(f)[:, None]) * np.reshape(r, (-1, 1))
            here = [u[i] % 1] if i in (0, n - 1) or u[i] % 1 > 1e-6 else []
            if i == n - 1 and here[0] < 1e-6:
                here = [1.]
            # where the picture starts again, the ring is there twice
            if i and int(np.floor(u[i] - 1e-6)) != int(np.floor(u[i - 1] + 1e-6)):
                raise ValueError('a ring is needed where the picture starts again')
            here = here or [1., 0.]
            rows.append([])
            for h in here:
                rows[-1].append(len(V) * (sides + 1))
                V.append(ring)
                a = (np.arange(sides + 1) / sides * wrap) % 1.0000001
                UV.append(np.stack([np.full(sides + 1, x0 + h * (x1 - x0)), y0 + a * (y1 - y0)], -1))
        for i in range(n - 1):
            p, q = rows[i][-1], rows[i + 1][0]
            F += [(p + k, p + k + 1, q + k + 1, q + k) for k in range(sides)]
        V, UV = np.vstack(V), np.vstack(UV)
        if caps:
            for row, turned in ((rows[0][0], True), (rows[-1][-1], False)):
                f = tuple(range(row, row + sides))
                F.append(f[::-1] if turned else f)
        self.add(V, F, UV, lean, wood)

    def strip(self, line, side, width, rect, across=2, sag=0., lean=None, tip=1., flip=False, root=None, blend=.24):
        """A leaf along a line. side: its direction to the side. sag: how far its edges hang, as a share of the width.
        tip: how wide it still is at the end. root: (direction, colour) of what it grows on. Over the first part of the leaf,
        `blend` of its length, its light and colour go over into that, so that it looks grown on and not put there."""
        P = np.asarray(line, float)
        if np.ndim(side) == 1:
            P, width = thinned(P, width)
            across = fewer(across, 2 if LEVEL[0] == 1 and across > 1 else 1)
        n = len(P)
        T = unit(np.gradient(P, axis=0))
        S = np.broadcast_to(np.asarray(side, float), (n, 3))
        S = unit(S - T * (S * T).sum(1, keepdims=True))
        U = np.cross(S, T)
        U = U * np.where((U @ Z).sum() < 0, -1, 1)
        x0, y0, x1, y1 = rect
        a = np.linspace(-1, 1, across + 1)
        w = np.broadcast_to(np.asarray(width, float), n) * np.linspace(1, tip, n)
        V = P[:, None] + S[:, None] * (a[None, :, None] * w[:, None, None] / 2) - U[:, None] * (np.abs(a)[None, :, None] ** 1.3 * w[:, None, None] * sag)
        V[1:, :, 2] = np.maximum(V[1:, :, 2], .004 + .012 * self.r.random())       # what would reach into the ground lies on it
        s = np.append(0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1)))
        s /= s[-1]
        UV = np.stack(np.broadcast_arrays(x0 + s[:, None] * (x1 - x0), (y0 + y1) / 2 + a[None] * (-1 if flip else 1) * (y1 - y0) / 2), -1)
        k = across + 1
        F = [(i * k + j, i * k + j + 1, (i + 1) * k + j + 1, (i + 1) * k + j) for i in range(n - 1) for j in range(across)]
        V = V.reshape(-1, 3)
        if np.dot(np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][3]] - V[F[0][0]]), U[0]) < 0:
            F = [f[::-1] for f in F]
        if root is None:
            return self.add(V, F, UV.reshape(-1, 2), lean)
        w = np.repeat(1 - ramp(s, 0, blend), k)[:, None]
        own = self.tint
        self.tint = own * (1 - w) + np.asarray(root[1], float) * w
        self.add(V, F, UV.reshape(-1, 2), (0 if lean is None else np.asarray(lean, float)) * (1 - w) + 2.2 * unit(root[0]) * w)
        self.tint = own

    def build(self, name, mat, shade=.6, far=.3, leaf=.45, rays=48):
        """leaf: how much light one leaf holds back."""
        V, UV, B = np.vstack(self.V), np.vstack(self.UV), np.vstack(self.B)
        me = bpy.data.meshes.new(name)
        me.from_pydata(V.tolist(), [], self.F)
        me.uv_layers.new(name='UVMap')
        at = np.empty(len(me.loops), int)
        me.loops.foreach_get('vertex_index', at)
        me.uv_layers[0].data.foreach_set('uv', UV[at].astype('f').ravel())
        me.polygons.foreach_set('use_smooth', np.ones(len(me.polygons), bool))
        mat = mat if any(self.W) else mat[-1:]      # nobody wants an empty one
        for one in mat:
            me.materials.append(one)
        if len(mat) > 1:
            me.polygons.foreach_set('material_index', [0 if wood else 1 for wood in self.W])
        assert not me.validate(verbose=True), 'broken faces'
        # vertices on the same spot (seams) share their light
        N = np.zeros((len(V), 3))
        for f in self.F:
            p = V[list(f)]
            c = np.cross(p[1] - p[0], p[2] - p[0]) + (np.cross(p[2] - p[0], p[3] - p[0]) if len(f) > 3 else 0)
            for i in f:
                N[i] += c
        _, same = np.unique(np.round(V, 6), axis=0, return_inverse=True)
        total = np.zeros((same.max() + 1, 3))
        np.add.at(total, same.ravel(), N)
        joined = total[same.ravel()]
        N = unit(np.where((joined * N).sum(1, keepdims=True) > 0, joined, N))
        light = B - N * np.minimum((B * N).sum(1, keepdims=True), 0)     # never behind the leaf
        N = unit(N + light)
        # how open each corner stands to the sky
        tree = BVHTree.FromPolygons(V.tolist(), self.F)
        k = np.arange(rays) + .5
        z, t = 1 - 1.35 * k / rays, k * 2.399963
        rim = np.sqrt(np.maximum(0, 1 - z * z))
        D = np.stack([rim * np.cos(t), rim * np.sin(t), z], -1)
        open_ = np.zeros(len(V))
        for i, p in enumerate(V):
            for d in D:
                go, left, o = 1., far, Vector(p + N[i] * 2e-3 + d * 3e-3)
                while left > 0 and go > .1:
                    hit = tree.ray_cast(o, Vector(d), left)
                    if hit[0] is None:
                        break
                    go *= 1 - leaf
                    left -= hit[3] + 1e-3
                    o = hit[0] + Vector(d) * 1e-3
                open_[i] += go
        open_ /= rays
        s = np.clip(1 - shade + shade * open_ / np.quantile(open_, .93), 0, 1) ** 1.7       # they multiply light, not paint
        s = s[:, None] * np.vstack(self.C)
        s = s / max(1, s.max())
        c = me.color_attributes.new('Shade', 'FLOAT_COLOR', 'POINT')
        c.data.foreach_set('color', np.column_stack([s, np.ones(len(s))]).astype('f').ravel())
        me.color_attributes.active_color = c
        me.normals_split_custom_set_from_vertices(N.tolist())
        ob = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(ob)
        size = np.ptp(V, axis=0)
        print(f'PART {name}: {self.triangles} triangles, {len(V)} corners, size {size.round(3)}, from {V.min(0).round(3)}')
        return ob


def lost(full, simple):
    """How far the corners of the full plant are from the simpler one on average, which says from where it will do."""
    tree = BVHTree.FromPolygons(np.vstack(simple.V).tolist(), simple.F)
    d = [tree.find_nearest(Vector(p))[3] for p in np.vstack(full.V)[::2]]
    return float(np.sqrt(np.mean(np.square(d))))


def save(folder, name, picture, parts, how):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    mat = picture.material()
    for part, p in parts.items():
        ob = p.build(part, mat, **how)
        if '-' in part:
            ob['loss'] = round(lost(parts[part.split('-')[0]], p), 5)
            print('  loss', ob['loss'])
    path = os.path.join(folder, name + '.glb')
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', export_yup=True, export_tangents=True, export_cameras=False, export_lights=False,
                              export_animations=False, export_extras=True, export_image_format='AUTO', export_vertex_color='ACTIVE')
    b = open(path, 'rb').read()
    n = struct.unpack('<I', b[12:16])[0]
    j = json.loads(b[20:20 + n])
    for m in j['materials']:
        wood = m['name'].endswith('-wood')
        m['doubleSided'] = not wood
        m.pop('alphaMode', None)
        if picture.cut and not wood:
            m['alphaMode'], m['alphaCutoff'] = 'MASK', .4
    text = json.dumps(j, separators=(',', ':')).encode()
    text += b' ' * (-len(text) % 4)
    rest = b[20 + n:]
    open(path, 'wb').write(b'glTF' + struct.pack('<III', 2, 20 + len(text) + len(rest), len(text)) + b'JSON' + text + rest)
    print('SAVED', name + '.glb', os.path.getsize(path) // 1000, 'kB')
