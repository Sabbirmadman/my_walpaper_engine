"""A male Genji firefly, made from formulas (firefly_shape.py). Writes firefly.glb and firefly.blend.

    blender --background --factory-startup --python animated/firefly.py

Clips: idle, walk, fly (they repeat), takeoff, land, die (played once). The light under the tail is a material of its own,
"Firefly light", and tells the engine in its extras how many seconds lie between two flashes. KIT_OUT=<folder> writes elsewhere.
"""
import os
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, 'kits')]
from wings_kit import *
import firefly_shape as F

K = .0095                   # one millimetre; the body is 14 mm long without feelers
SIZE, EDGE = 2048, 5
PLACE = {   # part: left, top, right, bottom in the picture
    'cover': (0, 0, 1400, 700), 'shield': (0, 710, 1100, 1310), 'belly': (0, 1320, 1400, 2048), 'eye': (1410, 0, 2048, 440), 'skull': (1410, 450, 2048, 800),
    'chest': (1110, 810, 2048, 1310), 'leg': (1410, 1320, 2048, 1520), 'feeler': (1410, 1530, 2048, 1650), 'hip': (1410, 1660, 1700, 1800),
    'under': (1710, 1660, 2048, 1800), 'neck': (1410, 1810, 1550, 2048), 'plate': (1560, 1810, 1700, 2048), 'dark': (1710, 1810, 1870, 2048), 'hair': (1880, 1810, 2048, 2048)}


def spot(part, s, t):
    x0, y0, x1, y1 = PLACE[part]
    return (x0 + EDGE + s * (x1 - x0 - 2 * EDGE)) / SIZE, 1 - (y0 + EDGE + t * (y1 - y0 - 2 * EDGE)) / SIZE


# ---- pictures

def picture(folder, name, a, kind, plain):
    """a: rows from the top, numbers from 0 to 1"""
    h, w = a.shape[:2]
    px = np.ones((h, w, 4), np.float32)
    px[..., :a.shape[2]] = np.clip(a, 0, 1)[::-1]
    im = bpy.data.images.new(name, w, h, alpha=a.shape[2] == 4)
    im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
    im.pixels.foreach_set(px.ravel())
    im.file_format = kind
    path = os.path.join(folder, name + ('.png' if kind == 'PNG' else '.jpg'))
    im.save(filepath=path, quality=95)
    bpy.data.images.remove(im)
    im = bpy.data.images.load(path)
    im.name = name
    im.colorspace_settings.name = 'Non-Color' if plain else 'sRGB'
    im.pack()
    im.filepath_raw = os.path.basename(path)       # packed, so the file need not say which folder it came from
    for one in im.packed_files:
        one.filepath = im.filepath_raw
    return im


def bumps(h, du, dv):
    n = np.stack([-np.gradient(h, axis=1) / du, np.gradient(h, axis=0) / dv, np.ones_like(h)], -1)
    n[..., :2] = np.clip(n[..., :2], -1.1, 1.1)
    return n / np.linalg.norm(n, axis=-1, keepdims=True) * .5 + .5


def paint_part(shape, paint, w, h, seed, s01=(0, 1), t01=(0, 1)):
    s = np.clip((np.arange(w) + .5 - EDGE) / (w - 2 * EDGE), 0, 1)
    t = np.clip((np.arange(h) + .5 - EDGE) / (h - 2 * EDGE), 0, 1)
    s, t = np.meshgrid(s01[0] + s * (s01[1] - s01[0]), t01[0] + t * (t01[1] - t01[0]))
    p = shape(s, t)
    du, dv = (np.linalg.norm(np.gradient(p, axis=k), axis=-1) for k in (1, 0))
    du, dv = np.maximum(du, .25 * np.median(du) + 1e-5), np.maximum(dv, .25 * np.median(dv) + 1e-5)
    c, height, r = paint(s, t, p, F.Grain(s.shape, du, dv, seed))
    return c, bumps(height, du, dv), r, (s, t)


LAMP_S = (F.RINGS[F.LAMP[0]] / F.RINGS[-1], F.RINGS[F.LAMP[1]] / F.RINGS[-1])
LAMP_T = (-.22, .22)


def paint_all(folder):
    color, normal, rough = np.tile(F.BLACK, (SIZE, SIZE, 1)), np.tile([.5, .5, 1.], (SIZE, SIZE, 1)), np.full((SIZE, SIZE), .5)
    flat = lambda s, t: np.stack([s * 2, t * 2, 0 * s], -1)
    jobs = {'cover': (F.cover, F.paint_cover), 'shield': (F.shield, F.paint_shield), 'belly': (F.belly, F.paint_belly), 'eye': (F.eye, F.paint_eye),
            'skull': (F.skull, F.paint_plain(F.BLACK, F.INK, .42)), 'chest': (F.chest, F.paint_plain(F.BLACK, F.BARK, .5)),
            'leg': (lambda s, t: F.leg(1, s, t), F.paint_leg), 'feeler': (F.feeler, F.paint_plain(F.BLACK, F.INK, .55, .05, .004)),
            'hip': (lambda s, t: F.hip(1, s, t), F.paint_plain(F.BARK, F.srgb(.55, .32, .20), .5)), 'under': (flat, F.paint_plain(F.INK, F.BARK, .5)),
            'neck': (F.neck, F.paint_plain(F.srgb(.62, .27, .22), F.BARK, .55, .08)), 'plate': (flat, F.paint_plain(F.BLACK, F.INK, .42)), 'dark': (flat, F.paint_plain(F.INK, F.BARK, .5)),
            'hair': (flat, F.paint_plain(F.srgb(.58, .48, .38), F.srgb(.38, .31, .26), .6))}
    for k, (part, (shape, paint)) in enumerate(jobs.items()):
        x0, y0, x1, y1 = PLACE[part]
        c, n, r, _ = paint_part(shape, paint, x1 - x0, y1 - y0, 100 * k + 7)
        box = np.s_[y0:y1, x0:x1]
        color[box], normal[box], rough[box] = c, n, r
    metal = lambda r: np.stack([np.ones_like(r), r, 0 * r], -1)
    out = {'body': (picture(folder, 'firefly-color', color, 'JPEG', 0), picture(folder, 'firefly-normal', normal, 'JPEG', 1), picture(folder, 'firefly-rough', metal(rough), 'JPEG', 1))}
    # the light: a small set of its own over the same formulas, so that its edge fits the rest of the belly
    c, n, r, (s, t) = paint_part(lambda s, t: F.belly(s, t % 1), lambda s, t, p, g: F.paint_belly(s, t % 1, p, g), 512, 512, 207, LAMP_S, LAMP_T)
    on = F.lamp(s, t % 1)
    i, q = F.ring(s)
    middle = np.exp(-(np.abs(np.where(t > .5, t - 1, t)) / .16) ** 4) * (.72 + .28 * np.sin(np.pi * np.clip(q, 0, 1)))
    grain = F.soft(np.random.default_rng(3).standard_normal(on.shape), 1.6, 1.6)
    light = on * middle * (1 + .10 * grain / grain.std())
    glow = F.mix(F.srgb(.56, .95, .10), F.srgb(.86, 1.0, .42), np.clip(light, 0, 1) ** 2) * np.clip(light, 0, 1)[..., None] ** .6
    out['light'] = (picture(folder, 'light-color', c, 'JPEG', 0), picture(folder, 'light-normal', n, 'JPEG', 1), picture(folder, 'light-rough', metal(r), 'JPEG', 1),
                    picture(folder, 'light-glow', glow, 'JPEG', 0))
    u, v = np.meshgrid(np.linspace(0, F.SPREAD, 1024), np.linspace(0, 1, 512))
    f, r = F.edges(u)
    c, a, h, rr = F.paint_wing(u, v, np.maximum(r - f, .3))
    out['wing'] = (picture(folder, 'wing-color', np.dstack([c, a]), 'PNG', 0), picture(folder, 'wing-normal', bumps(h, F.SPREAD / 1024, np.maximum(r - f, .3) / 512), 'JPEG', 1),
                   picture(folder, 'wing-rough', metal(rr), 'JPEG', 1))
    return out


# ---- model

class Shape:
    def __init__(self):
        self.V, self.F, self.UV, self.M, self.W, self.count = [], [], [], [], {}, 0

    def sheet(self, fn, S, T, place, bones, closed=True, material=0, mirrored=False):
        """A grid over fn(s, t). bones: a name, or a function of (s, t) that gives {bone: weight}.
        material: a number, or a function of the middle of a face that gives (number, place)."""
        S, T = np.asarray(S, float), np.asarray(T, float)
        n = len(T) - closed
        s, t = np.meshgrid(S, T[:n], indexing='ij')
        P = fn(s, t).reshape(-1, 3) * ([-1, 1, 1] if mirrored else [1, 1, 1])
        faces, where, use = [], [], []
        for i in range(len(S) - 1):
            for j in range(len(T) - 1):
                faces.append([(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)])
        tri = np.array([[a * n + b % n for a, b in f] for f in faces])
        if closed:                      # outside out
            a, b, c, d = (P[tri[:, k]] - P.mean(0) for k in range(4))
            turned = (np.einsum('ij,ij->i', a, np.cross(b, c)) + np.einsum('ij,ij->i', a, np.cross(c, d))).sum() < 0
        else:
            turned = mirrored
        for f in faces:
            m, put = material((S[f[0][0]] + S[f[1][0]]) / 2, (T[f[0][1]] + T[f[2][1]]) / 2) if callable(material) else (material, place)
            q = f[::-1] if turned else f
            self.F.append(tuple(self.count + a * n + b % n for a, b in q))
            self.UV += [put(S[a], T[b]) for a, b in q]
            self.M.append(m)
        self.put(P, bones(s.ravel(), t.ravel()) if callable(bones) else {bones: np.ones(len(P))})
        return P

    def put(self, P, weights):
        for b, w in weights.items():
            self.W.setdefault(b, []).append((self.count, np.asarray(w, float)))
        self.V.append(P)
        self.count += len(P)

    def weights(self):
        out = {}
        for b, runs in self.W.items():
            out[b] = np.zeros(self.count)
            for a, w in runs:
                out[b][a:a + len(w)] = w
        return out


BACK = [f'abdomen{i}' for i in range(1, 5)]
BACK_AT = [F.WAIST, .9, 3.0, 5.0]               # where these bones start, in mm


def folded(P, side):
    """From the wing spread flat to the wing under its cover. The end lies folded below, and one wing lies over the other."""
    u, b, z = P[..., 0], P[..., 1], P[..., 2]
    low = z - F.flat_wing(np.array(F.CREASE), np.array(.5))[2]
    out = u > F.CREASE
    a = np.radians(179)
    du, dz = u - F.CREASE, low
    u2 = F.CREASE + np.where(out, du * np.cos(a) + dz * np.sin(a), du)
    z2 = np.where(out, -du * np.sin(a) + dz * np.cos(a), dz) + F.flat_wing(np.array(F.CREASE), np.array(.5))[2]
    return F.ROOT + np.stack([-b, u2, z2 - (.10 if side == 'R' else 0)], -1)


def model(folder, path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    pics = paint_all(folder)
    m = Shape()
    on = lambda part: lambda s, t: spot(part, s, t)
    even = lambda n: np.linspace(0, 1, n + 1)
    ends = lambda n: .5 - .5 * np.cos(np.pi * even(n))              # crowded at both ends
    m.sheet(F.shield, ends(44), even(72), on('shield'), 'thorax')
    m.sheet(F.chest, ends(26), even(40), on('chest'), 'thorax')
    m.sheet(F.neck, even(22), even(32), on('neck'), lambda q, t: {'head': 1 - ramp(q, .05, .75), 'thorax': ramp(q, .05, .75)})
    m.sheet(F.skull, ends(30), even(40), on('skull'), 'head')
    rows = []
    for i in range(8):
        rows += list((F.RINGS[i] + np.array([0, .05, .12, .3, .55, .8, .93]) * F.LONG[i]) / F.RINGS[-1])
    rows = np.array(rows + [1])
    lamp_t = LAMP_T[1]
    around = np.concatenate([np.linspace(0, lamp_t, 11), np.linspace(lamp_t, 1 - lamp_t, 27)[1:-1], np.linspace(1 - lamp_t, 1, 11)])

    def lit(s, t):
        """The faces of the two shining rings get the pictures of the light."""
        x = t - 1 if t > .5 else t
        if not (LAMP_S[0] < s < LAMP_S[1] and abs(x) < lamp_t):
            return 0, on('belly')

        def put(a, b):
            b = b - 1 if x < 0 else b
            q = [(EDGE + (k - k0) / (k1 - k0) * (512 - 2 * EDGE)) / 512 for k, (k0, k1) in ((a, LAMP_S), (b, LAMP_T))]
            return q[0], 1 - q[1]
        return 1, put
    spine = lambda s, t: dict(zip(['thorax'] + BACK, chain(F.WAIST + s * F.RINGS[-1], [-3.4] + BACK_AT)))
    m.sheet(F.belly, rows, around, on('belly'), spine, material=lit)
    m.sheet(lambda s, t: np.array([0, -3.40, 3.40]) + ball_(s, t) * np.stack([.52 * (1 - .55 * even_(s, t)), .62 + 0 * s, .15 + 0 * s], -1), ends(14), even(20), on('plate'), 'thorax')
    for s, side in SIDES:
        r = s < 0
        # wing cover: outside, then back along the inside
        T = np.concatenate([.5 * np.concatenate([[0, .008, .02, .035, .05, .075], np.linspace(.11, .80, 30), [.83, .855, .88, .905, .925, .945, .965, .985, 1]]), 1 - .5 * np.linspace(1, 0, 12)])
        fn = lambda q, t: np.where((t <= .5)[..., None], F.cover(q, np.clip(2 * t, 0, 1)), F.cover(q, np.clip(2 - 2 * t, 0, 1), True))
        put = lambda q, t: spot('cover', q, 2 * t) if t <= .5 else spot('under', q, 2 - 2 * t)

        def side_of(q, t):
            return 0, (lambda a, b: spot('cover', a, 2 * b)) if t < .5 else (lambda a, b: spot('under', a, 2 - 2 * b))
        S = np.concatenate([[0, .006, .015, .03], np.linspace(.05, .90, 46), 1 - .1 * (1 - np.linspace(0, 1, 13)[1:]) ** 1.8])
        m.sheet(fn, S, T, put, 'cover.' + side, material=side_of, mirrored=r)
        m.sheet(F.eye, ends(26), even(34), on('eye'), 'head', mirrored=r)
        m.sheet(F.feeler, np.sort(np.concatenate([(k + np.array([0, .25, .6, .86, .97])) / 11 for k in range(11)] + [[1.0]])), even(9), on('feeler'),
                lambda q, t: {f'feeler{i + 1}.{side}': w for i, w in enumerate(chain(q, [0, .20, .47, .73]))}, mirrored=r)
        # jaws and two pairs of short feelers at the mouth
        for a, b, c, d, th in (((.20, -7.45, 1.72), (.34, -7.95, 1.55), (.22, -8.18, 1.50), (.03, -8.24, 1.52), .10),
                               ((.42, -7.25, 1.66), (.60, -7.62, 1.30), (.62, -7.80, 1.10), (.60, -8.02, .98), .085),
                               ((.20, -7.25, 1.56), (.26, -7.55, 1.22), (.28, -7.66, 1.10), (.28, -7.84, 1.02), .065)):
            line = np.array([a, b, c, d], float)

            def cord(q, t, line=line, th=th):
                k = np.linspace(0, 1, 4)
                at = lambda x: np.stack([F.curve(np.clip(x, 0, 1), k, line[:, i]) for i in range(3)], -1)
                way = at(q + .05) - at(q - .05)
                way /= np.linalg.norm(way, axis=-1, keepdims=True)
                e = np.cross(way, [.3, .2, 1.])
                e /= np.linalg.norm(e, axis=-1, keepdims=True)
                w = th * F.curve(q, [0, .3, .45, .6, .92, 1], [.8, 1, .75, 1, .55, .05])
                return at(q) + w[..., None] * (np.cos(tau * t)[..., None] * e + np.sin(tau * t)[..., None] * np.cross(e, way))
            m.sheet(cord, even(12), even(8), on('dark'), 'head', mirrored=r)
        for i in range(3):
            m.sheet(lambda q, t, i=i: F.hip(i, q, t), ends(10), even(14), on('hip'), 'thorax', mirrored=r)
            S = np.concatenate([np.linspace(0, F.KNEE - .04, 11), np.linspace(F.KNEE - .025, F.KNEE + .03, 6), np.linspace(F.KNEE + .05, F.ANKLE - .012, 11)]
                               + [F.ANKLE + (1 - F.ANKLE) * (k + np.array([0, .2, .5, .8, .96])) / 5 for k in range(5)] + [[1]])

            def limb(q, t, i=i):
                k, a = ramp(q, F.KNEE - .025, F.KNEE + .025), ramp(q, F.ANKLE - .015, F.ANKLE + .015)
                return {f'thigh{i + 1}.{side}': 1 - k, f'shin{i + 1}.{side}': k * (1 - a), f'foot{i + 1}.{side}': k * a}
            m.sheet(lambda q, t, i=i: F.leg(i, q, t), S, even(10), on('leg'), limb, mirrored=r)
            J = F.LEGS[i]
            way = (J[3] - J[2]) / np.linalg.norm(J[3] - J[2])
            for lean in (1, -1):                         # two claws
                out = np.cross(way, Z) * lean
                line = np.array([J[3] - way * .06, J[3] + way * .13 + out * .10, J[3] + way * .24 + out * .13 - Z * .07])

                def claw(q, t, line=line):
                    at = np.stack([F.curve(q, [0, .5, 1], line[:, k]) for k in range(3)], -1)
                    w = .045 * (1 - q) + .004
                    return at + w[..., None] * (np.cos(tau * t)[..., None] * np.array([1., 0, 0]) + np.sin(tau * t)[..., None] * Z)
                m.sheet(claw, even(4), even(5), on('dark'), f'foot{i + 1}.{side}', mirrored=r)
        # flying wing, folded
        U = np.concatenate([np.linspace(0, F.CREASE, 26), [F.CREASE + .02], np.linspace(F.CREASE, F.SPREAD - .5, 13)[1:], F.SPREAD - .5 * (1 - np.linspace(0, 1, 8)[1:]) ** 2])
        m.sheet(lambda q, v: folded(F.flat_wing(q, v), side), U, even(12), lambda q, v: (.5 / 1024 + q / F.SPREAD * 1023 / 1024, 1 - .5 / 512 - v * 511 / 512),
                lambda q, v: {f'wing1.{side}': q <= F.CREASE + 1e-6, f'wing2.{side}': q > F.CREASE + 1e-6}, closed=False, material=2, mirrored=r)
    # short down on the shield and the wing covers
    rng = np.random.default_rng(8)
    for kind, many, bone, long in (('cover', 1500, 'cover.L', .22), ('cover', 1500, 'cover.R', .22), ('shield', 500, 'thorax', .17)):
        P, k0 = [], m.count
        for _ in range(many):
            a, b = rng.uniform(.03, .985), rng.uniform(.05, .97) if kind == 'cover' else rng.uniform(.27, .73)
            fn = F.cover if kind == 'cover' else F.shield
            q, du, dv = (fn(np.array(a + x), np.array(b + y)) for x, y in ((0, 0), (.004, 0), (0, .004)))
            n = np.cross(du - q, dv - q)
            n *= np.sign(n @ (q - [0, q[1], 2.0])) / np.linalg.norm(n)
            way = .55 * n + [0, .9, 0] + rng.normal(0, .16, 3)
            way /= np.linalg.norm(way)
            across = np.cross(way, n + rng.normal(0, .4, 3))
            across *= .0075 / np.linalg.norm(across)
            tri = np.array([q - across - n * .01, q + across - n * .01, q + way * long * rng.uniform(.6, 1.2)])
            if bone == 'cover.R':
                tri = tri * [-1, 1, 1]
            i, h = k0 + len(P), rng.uniform(.1, .9)
            P += list(tri)
            m.F.append((i, i + 1, i + 2))
            m.UV += [spot('hair', .4, h), spot('hair', .6, h), spot('hair', .5, h)]
            m.M.append(3)
        m.put(np.array(P), {bone: np.ones(len(P))})

    me = bpy.data.meshes.new('firefly')
    me.from_pydata((np.concatenate(m.V) * K).tolist(), [], m.F)
    me.polygons.foreach_set('material_index', m.M)
    me.polygons.foreach_set('use_smooth', [True] * len(m.F))
    me.uv_layers.new().data.foreach_set('uv', np.array(m.UV, 'f').ravel())

    def material(name, kind, clear=False, thin=False):
        q = bpy.data.materials.new(name)
        q.use_nodes = True
        t, b = q.node_tree, q.node_tree.nodes['Principled BSDF']
        c, n, r = (t.nodes.new('ShaderNodeTexImage') for _ in range(3))
        c.image, n.image, r.image = pics[kind][:3]
        t.links.new(c.outputs[0], b.inputs['Base Color'])
        w, split = t.nodes.new('ShaderNodeNormalMap'), t.nodes.new('ShaderNodeSeparateColor')
        t.links.new(n.outputs[0], w.inputs['Color'])
        t.links.new(w.outputs[0], b.inputs['Normal'])
        t.links.new(r.outputs[0], split.inputs[0])
        t.links.new(split.outputs[1], b.inputs['Roughness'])
        t.links.new(split.outputs[2], b.inputs['Metallic'])
        if len(pics[kind]) > 3:
            e = t.nodes.new('ShaderNodeTexImage')
            e.image = pics[kind][3]
            t.links.new(e.outputs[0], b.inputs['Emission Color'])
            b.inputs['Emission Strength'].default_value = 1
            q['flash'] = FLASH
        if clear:
            t.links.new(c.outputs[1], b.inputs['Alpha'])
            q.surface_render_method = 'BLENDED'
        q.use_backface_culling = not (clear or thin)
        me.materials.append(q)
    material('Firefly', 'body')
    material('Firefly light', 'light')
    material('Firefly wing', 'wing', clear=True)
    material('Firefly down', 'body', thin=True)
    assert not me.validate(), 'broken faces'
    ob = bpy.data.objects.new('firefly', me)
    bpy.context.scene.collection.objects.link(ob)
    bpy.ops.wm.save_as_mainfile(filepath=path)
    print('MODEL', m.count, 'vertices', sum(len(f) - 2 for f in m.F), 'triangles')
    return m.weights()


ball_ = lambda s, t: F.ball(s, t, (0, 0, 1))
even_ = lambda s, t: np.clip(.5 + .5 * ball_(s, t)[..., 1], 0, 1)        # the plate narrows towards the back


# ---- movements

FLY, WALK, IDLE = 2.0, .7, 6.0
BEATS = 11                      # wing beats a second. Real ones make about 100, which a screen can't show
CENTRE = np.array([0, -1.0, 2.5]) * K
HANG = [np.array(q, float) for q in (       # legs in the air, seen from the body: thigh, shin, foot
    [(.62, -.70, -.10), (-.10, -.35, -.93), (.10, .25, -.96)], [(.85, .12, -.35), (-.12, .45, -.88), (.0, .62, -.78)], [(.62, .66, -.40), (-.08, .80, -.60), (.0, .85, -.52)])]
CURL = [np.array(q, float) for q in (       # and drawn in when it is dead
    [(.55, -.45, -.62), (-.70, .30, -.45), (-.40, .75, .15)], [(.60, .05, -.75), (-.85, .10, -.32), (-.45, .15, .70)], [(.55, .40, -.70), (-.75, -.35, -.40), (-.35, -.75, .30)])]


class Firefly:
    def __init__(self, animal, weights):
        self.a = a = animal
        mm = lambda *q: np.array(q, float) * K
        a.bone('root', None, CENTRE, CENTRE + mm(0, 1, 0))
        a.bone('thorax', 'root', mm(0, -1.6, 2.4), mm(0, -4.4, 2.6))
        a.bone('head', 'thorax', mm(0, -5.9, 2.3), mm(0, -7.7, 2.2))
        at = BACK_AT + [6.6]
        for i, n in enumerate(BACK):
            a.bone(n, BACK[i - 1] if i else 'thorax', *(mm(0, y, F.middle(y)) for y in at[i:i + 2]))
        k = np.linspace(0, 1, len(F.FEELER))
        self.legs, self.axis = {}, {}
        for s, side in SIDES:
            flip = np.array([s, 1, 1])
            a.bone('cover.' + side, 'thorax', mm(1.25, -3.55, 3.0) * flip, mm(1.25, 1.5, 3.2) * flip)
            low = .10 if s < 0 else 0
            c = folded(F.flat_wing(np.full(2, F.CREASE), np.array([0., 1.])), side) * flip * K
            a.bone('wing1.' + side, 'thorax', (F.ROOT - [0, 0, low]) * flip * K, c.mean(0))
            a.bone('wing2.' + side, 'wing1.' + side, c.mean(0), c.mean(0) - mm(0, 3, 0))
            self.axis[side] = c[0] - c[1]
            P = [np.array([F.curve(np.array(q), k, F.FEELER[:, i]) for i in range(3)]) * flip * K for q in (0, .20, .47, .73, 1)]
            for i in range(4):
                a.bone(f'feeler{i + 1}.{side}', f'feeler{i}.{side}' if i else 'head', P[i], P[i + 1])
            for i, J in enumerate(F.LEGS):
                self.legs[i, side] = J = [q * flip * K for q in J]
                for j, part in enumerate(PARTS):
                    a.bone(f'{part}{i + 1}.{side}', f'{PARTS[j - 1]}{i + 1}.{side}' if j else 'thorax', J[j], J[j + 1])
        a.build(weights)
        T = FLY
        self.beat = Track(T, [cos(tau * BEATS * t / T * T + .25 * sin(tau * BEATS * t)) * (1 + waves(t, T, (1, .08, .1), (3, .05, .4))) for t in np.arange(GRID) * T / GRID])
        self.rate = Track(T, self.beat.speed().values / (tau * BEATS))
        self.feels = {side: [noise(IDLE, (1, .5, o), (3, .6, o + .3), (5, .35, 2 * o), (9, .18, 3 * o)) for o in q] for side, q in (('L', (0, .21, .43)), ('R', (.57, .78, .11)))}
        self.look = keys(IDLE, [(0, 0), (1.2, 0), (1.5, 7), (2.9, 6), (3.2, -6), (4.6, -5), (5.1, 0)])
        a.clip('idle', IDLE, self.idle)
        a.clip('walk', WALK, self.walk)
        a.clip('fly', FLY, self.fly)
        a.clip('takeoff', 1.6, self.takeoff)
        a.clip('land', 1.6, self.land)
        a.clip('die', 3.2, self.die)
        a.once = {'takeoff', 'land', 'die'}

    # ---- parts

    def wings(self, p, t, cover, open, beat):
        """cover: wing covers 0 shut, 1 raised. open: wings 0 folded, 1 spread. beat: how strong the strokes are."""
        for s, side in SIDES:
            late = t - (0 if s > 0 else .0015)
            x, v, w = self.beat(late), self.rate(late), self.rate(late - .010)
            # first a little up, so that the covers don't scrape over each other, then out to the side
            out, up = float(ramp(cover, .12, 1)), float(ramp(cover, 0, .75))
            way = turn(Z, -s * rad(64 * out)) @ Y
            shake = beat * cover * 2.2 * v
            p['cover.' + side] = (turn(np.cross(way, Z), rad(34 * up + shake)) @ turn(way, -s * rad(24 * out)) @ turn(Z, -s * rad(64 * out)), None)
            # the wing swings out, and its end unfolds on the way
            swing_, end = float(ramp(open, 0, .85)), float(ramp(open, .30, 1))
            p['wing2.' + side] = (turn(self.axis[side], s * rad(179) * end), None)
            line = turn(Z, -s * rad(90 * swing_ - 4 * swing_)) @ Y
            up = 58 * beat * x + 8 * swing_
            p['wing1.' + side] = (turn(Y, -s * rad(up)) @ turn(Z, -s * rad(-15 * beat * x)) @ turn(line, s * rad(-26 * beat * v - 6 * beat * w)) @ turn(Z, -s * rad(86 * swing_)), None)

    def feelers(self, p, t, much=1.0, back=0.0, droop=0.0):
        for s, side in SIDES:
            f = self.feels[side]
            p['feeler1.' + side] = (turn(Z, s * rad(9 * much * f[0](t) + 18 * back)) @ turn(X, rad(-8 * much * f[1](t) + 6 * back + 25 * droop)), None)
            for i in (2, 3, 4):
                late = f[(i + 1) % 3](t - .06 * i)
                p[f'feeler{i}.{side}'] = (turn(Z, s * rad(4.5 * much * late + 5 * back)) @ turn(X, rad(-4 * much * f[i - 2](t - .05 * i) + 14 * droop)), None)

    def belly(self, p, angle):
        for i, n in enumerate(BACK):
            p[n] = (turn(X, rad(angle[i])), None)

    def aim(self, p, i, side, ways, before):
        J = self.legs[i, side]
        for k, part in enumerate(PARTS):
            R = swing(J[k + 1] - J[k], np.asarray(ways[k], float))
            p[f'{part}{i + 1}.{side}'] = (before.T @ R, None)
            before = R

    def stand(self, p, i, side, ankle, tip=0.0):
        """Bend the leg so that its ankle is there. tip: degrees the foot points down."""
        A, a = self.a.world(p)['thorax']
        J = self.legs[i, side]
        hip = A @ J[0] + a
        m, n = np.linalg.norm(J[1] - J[0]), np.linalg.norm(J[2] - J[1])
        d = ankle - hip
        r = min(np.linalg.norm(d), (m + n) * .999)
        d = d / np.linalg.norm(d)
        x = (m * m - n * n + r * r) / (2 * r)
        high = (J[1] - J[0]) - ((J[1] - J[0]) @ d) * d
        knee = hip + d * x + high / np.linalg.norm(high) * np.sqrt(max(m * m - x * x, 0))
        foot = J[3] - J[2]
        self.aim(p, i, side, (knee - hip, ankle - knee, turn(np.cross(foot, Z), -rad(tip)) @ foot), A)

    def loose(self, p, shape, wag=lambda i, side: 0.0):
        A = self.a.world(p)['thorax'][0]
        for s, side in SIDES:
            for i in range(3):
                g = wag(i, side)
                self.aim(p, i, side, [A @ (mirror(w, s) + [0, g * k * .5, g * k]) for k, w in enumerate(shape[i])], A)

    def feet(self, p):
        for i, side in self.legs:
            self.stand(p, i, side, self.legs[i, side][2])

    def mix_legs(self, p, a, b, w):
        names = [n for n in self.a.order if n.startswith(PARTS)]
        p.update(blend({n: a[n] for n in names}, {n: b[n] for n in names}, w))

    # ---- clips

    def idle(self, t, still=1.0, feet=True):
        p = {}
        breath = sin(tau * 4 * t / IDLE)
        p['root'] = (turn(Z, rad(still * waves(t, IDLE, (1, .9, .2), (2, .5, .6)))) @ turn(X, rad(still * waves(t, IDLE, (1, .7, .1), (3, .4, .5)))),
                     K * still * np.array([.05 * waves(t, IDLE, (1, 1, .3)), .05 * waves(t, IDLE, (2, 1, .1)), .035 * breath - .03]))
        p['head'] = (turn(Z, rad(still * self.look(t))) @ turn(X, rad(still * waves(t, IDLE, (2, 2, .2), (3, 1.2, .7)))), None)
        self.belly(p, [still * q * breath - q2 for q, q2 in ((.5, 0), (.7, .3), (.9, .6), (1.1, .8))])
        self.wings(p, 0, 0, 0, 0)
        self.feelers(p, t)
        if feet:
            self.feet(p)
        return p

    def walk(self, t):
        """Three feet carry while the other three step: front and hind of one side with the middle one of the other."""
        p, q = {}, t / WALK
        p['root'] = (turn(Z, rad(1.6 * sin(tau * q))) @ turn(Y, rad(1.0 * sin(tau * q + .6))), K * np.array([.07 * sin(tau * q), 0, .05 * cos(2 * tau * q) - .03]))
        p['head'] = (turn(Z, rad(-1.6 * sin(tau * q))) @ turn(X, rad(1.2 * sin(2 * tau * q))), None)
        self.belly(p, [.3 * sin(2 * tau * q), .4 * sin(2 * tau * q - .4), .5 * sin(2 * tau * q - .8), .5 * sin(2 * tau * q - 1.2)])
        self.wings(p, 0, 0, 0, 0)
        for s, side in SIDES:
            for i in (1, 2, 3, 4):
                a = [7, 3, 3, 2][i - 1]
                p[f'feeler{i}.{side}'] = (turn(Z, s * rad(a * .6 * sin(tau * q - .5 * i + (0 if s > 0 else 2.6)))) @ turn(X, rad(a * sin(tau * q - .4 * i + (0 if s > 0 else pi)))), None)
        for i, side in self.legs:
            phase = (q + (.5 if (i % 2 == 0) == (side == 'L') else 0) + (0, .02, .05)[i]) % 1
            down = .56
            if phase < down:
                y, up = -.5 + phase / down, 0
            else:
                k = (phase - down) / (1 - down)
                y, up = .5 - float(ramp(k, 0, 1)), sin(pi * k) ** 1.3
            self.stand(p, i, side, self.legs[i, side][2] + K * np.array([0, STRIDE * y, .55 * up]), tip=14 * up)
        return p

    def fly(self, t, cover=1.0, open=1.0, beat=1.0, air=1.0):
        p, T = {}, FLY
        lean = waves(t, T, (1, 4, .1), (2, 2, .5)) * air
        lift = self.beat(t - .02) * beat
        p['root'] = (turn(Z, rad(air * waves(t, T, (1, 3, .8)))) @ turn(Y, rad(lean)) @ turn(X, rad(-air * (36 + waves(t, T, (1, 3, .3), (2, 1.5, .7))))),
                     K * air * np.array([.5 * waves(t, T, (1, 1, .35)), 0, .5 * waves(t, T, (1, 1, .6), (2, .5, .2)) - .12 * lift]))
        p['head'] = (turn(X, rad(20 * air + waves(t, T, (2, 1, .4)))), None)
        self.belly(p, [air * (a + b * waves(t, T, (1, 1, .2 - .04 * i), (2, .5, .5))) for i, (a, b) in enumerate(((-3, .8), (-4, 1.2), (-4, 1.6), (-3, 1.8)))])
        self.wings(p, t, cover, open, beat)
        for s, side in SIDES:
            f = .8 * waves(t, T, (2, 1, .1 if s > 0 else .6), (3, .6, .3)) * air
            p['feeler1.' + side] = (turn(Z, -s * rad(10 * air + 2 * f)) @ turn(X, rad(-6 * air + 2 * f)), None)
            for i in (2, 3, 4):
                p[f'feeler{i}.{side}'] = (turn(Z, -s * rad(3 * air)) @ turn(X, rad(5 * air + 2 * f)), None)
        self.loose(p, HANG, lambda i, side: .05 * waves(t, T, (2, 1, .17 * i + (.3 if side == 'L' else 0)), (3, .5, .4)))
        return p

    def between(self, t, still, air_t, cover, open, beat, air, off):
        """Standing at rest (air 0) up to flying (air 1). off: 0 feet on the ground, 1 legs hanging."""
        p, q = self.fly(air_t, cover, open, beat, air), self.idle(still)
        for n in ['root', 'head', *BACK] + [f'feeler{i}.{side}' for i in (1, 2, 3, 4) for side in 'LR']:
            p[n] = blend({n: q[n]}, {n: p[n]}, air)[n] if air < 1 else p[n]
        hang = dict(p)
        self.feet(p)
        self.mix_legs(p, dict(p), hang, off)
        return p

    def takeoff(self, t):
        T = 1.6
        push = float(pulse(t, 1.12, .20))
        p = self.between(t, 0, t - T + FLY, float(ramp(t, .05, .62)), float(ramp(t, .42, .90)), float(ramp(t, .74, 1.15)), float(ramp(t, .98, 1.6)), float(ramp(t, 1.18, 1.5)))
        if push:
            R, o = p['root']
            p['root'] = (R, o - K * np.array([0, 0, .35 * push]))
            if t < 1.18:
                self.feet(p)
        return p

    def land(self, t):
        dip = float(pulse(t, .50, .22))
        p = self.between(t, 0, t, float(1 - ramp(t, .95, 1.45)), float(1 - ramp(t, .62, 1.12)), float(1 - ramp(t, .36, .66)), float(1 - ramp(t, .0, .55)), float(1 - ramp(t, .08, .40)))
        if dip and t >= .40:
            R, o = p['root']
            p['root'] = (R, o - K * np.array([0, 0, .40 * dip]))
            self.feet(p)
        return p

    def die(self, t):
        """It sinks down, rolls onto its back and draws in its legs. The last picture is held."""
        p = self.idle(0, still=1 - float(ramp(t, 0, .5)), feet=False)
        sink, roll, curl = float(ramp(t, .15, .85)), float(ramp(t, .95, 1.75)), float(ramp(t, .85, 2.7))
        rock = 9 * sin(tau * (t - 1.75) / .62) * np.exp(-(t - 1.75) / .35) * float(ramp(t, 1.70, 1.85)) if t > 1.7 else 0
        a = 172 * roll + rock
        # lying on the round back; on the way over it rests on the edge of a wing cover
        low = -.75 * sink * (1 - roll) - LIE * roll + 1.0 * sin(pi * roll) ** 2
        p['root'] = (turn(Y, rad(a)) @ turn(X, rad(2 * sink)), K * np.array([2.2 * roll, 0, low]))
        p['head'] = (turn(X, rad(14 * curl)), None)
        self.belly(p, [2 * curl, 3 * curl, 4 * curl, 4 * curl])
        self.feelers(p, 0, 1 - curl, back=.8 * curl, droop=.35 * curl)
        drawn = dict(p)
        twitch = float(pulse(t, 2.15, .10)) + .6 * float(pulse(t, 2.42, .08))
        self.loose(drawn, CURL, lambda i, side: .22 * twitch * (1 if side == 'L' else -.6))
        self.feet(p)
        self.mix_legs(p, dict(p), drawn, float(ramp(t, .55, 1.45)))
        return p


GLOW = 14                       # how bright the light is at its peak. The engine does not dim it with the camera, so 1 is already white


def engine_version(animal):
    """firefly-engine.glb, for engine/assets/firefly.glb: smaller pictures, and simpler shapes for further away. The engine
    knows those by their names, and shows them where what they have lost ("loss", in units) can't be seen."""
    from mathutils.bvhtree import BVHTree
    full, rig = animal.mesh, animal.rig
    hairy = {v for f in full.data.polygons if f.material_index == 3 for v in f.vertices}
    points = [v.co.copy() for v in full.data.vertices if v.index not in hairy]
    for level, share, down in ((1, .22, False), (2, .07, False), (0, .52, True)):       # the full one last, as the others start from it
        ob = full if level == 0 else full.copy()
        if level:
            ob.data = full.data.copy()
            bpy.context.scene.collection.objects.link(ob)
        ob.name = 'firefly' + (f'-{level}' if level else '')
        if not down:
            import bmesh
            q = bmesh.new()
            q.from_mesh(ob.data)
            bmesh.ops.delete(q, geom=[f for f in q.faces if f.material_index == 3], context='FACES')
            q.to_mesh(ob.data)
            q.free()
        for o in bpy.context.selected_objects:
            o.select_set(False)
        bpy.context.view_layer.objects.active = ob
        m = ob.modifiers.new('Simpler', 'DECIMATE')
        m.ratio = share
        if down:                                        # each hair is one triangle, which must stay
            hairs = {v for f in ob.data.polygons if f.material_index == 3 for v in f.vertices}
            g = ob.vertex_groups.new(name='simplify')
            g.add([v.index for v in ob.data.vertices if v.index not in hairs], 1, 'REPLACE')
            m.vertex_group = g.name
        bpy.ops.object.modifier_move_to_index(modifier='Simpler', index=0)
        bpy.ops.object.modifier_apply(modifier='Simpler')
        if down:
            ob.vertex_groups.remove(ob.vertex_groups['simplify'])
        tree = BVHTree.FromPolygons([v.co for v in ob.data.vertices], [f.vertices for f in ob.data.polygons])
        far = np.array([tree.find_nearest(c)[3] for c in points[::7]])
        if level:
            ob['loss'] = round(max(float(np.quantile(far, .995)), .0008), 6)        # the hairs are gone too, and they are about that thick a coat
        ob.data.calc_loop_triangles()
        print('ENGINE', ob.name, len(ob.data.loop_triangles), 'triangles, off by', far.max().round(5), 'loss', ob.get('loss'))
    for im in bpy.data.images:
        if im.size[0] > 256:
            im.scale(im.size[0] // 2, im.size[1] // 2)
            im.pack()
    for m in bpy.data.materials:
        e = m.node_tree.nodes['Principled BSDF'].inputs
        if e['Emission Color'].is_linked:
            e['Emission Strength'].default_value = GLOW
    out = os.path.join(animal.out, 'firefly-engine.glb')
    bpy.ops.export_scene.gltf(
        filepath=out, export_format='GLB', export_yup=True, export_tangents=False, export_extras=True, export_cameras=False, export_lights=False,
        export_image_format='AUTO', export_jpeg_quality=90, export_animation_mode='ACTIONS', export_force_sampling=True, export_frame_step=2,
        export_optimize_animation_size=True, export_optimize_animation_keep_anim_armature=False, export_influence_nb=4)
    print('ENGINE saved', os.path.getsize(out) // 1000, 'kB')


FLASH = 3.0                     # seconds: they flash every 2 in western Japan, every 4 in the north, and every 3 in between
STRIDE = 1.5                    # mm a foot goes back while it carries
LIE = 1.34                      # mm the middle of the body comes down when it lies on its back

if __name__ == '__main__':
    work = tempfile.mkdtemp()
    path = os.path.join(work, 'firefly.blend')
    weights = model(work, path)
    animal = Animal('firefly', source=path, name='Firefly', out=os.environ.get('KIT_OUT', HERE))
    Firefly(animal, weights)
    print('WALK suits', round(STRIDE * K / (.56 * WALK), 4), 'units a second')
    for panel in (s for screen in bpy.data.screens for area in screen.areas for s in area.spaces):
        if panel.type == 'FILE_BROWSER' and panel.params:
            # Blender would write down the home folder of whoever ran this. Only what is written over is gone.
            panel.params.directory = b'/' * 500
            panel.params.directory = b'//'
    animal.save()
    engine_version(animal)
