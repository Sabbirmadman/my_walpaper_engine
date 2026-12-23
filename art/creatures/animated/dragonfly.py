"""An emperor dragonfly, made from formulas (dragonfly_shape.py), painted by dragonfly_skin.py, with the skeleton and movements of
kits/wings_kit.py. Writes dragonfly.glb and dragonfly.blend.

    D:/blender/blender.exe --background --factory-startup --python animated/dragonfly.py [-- check [fly|hover|rest]]

The painting needs the normal Python with numpy, scipy and Pillow. DRAGONFLY_SKIN=<folder> uses pictures painted before.
"""
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'kits'))
from wings_kit import *
from colours import boost_all
import dragonfly_shape as D

K = .4 / 105                                    # one millimetre; the wings span 0.4
PLACE = {}


def read_places():
    """The layout of the pictures, from the painter, which can't be imported here."""
    import ast
    tree = ast.parse(open(os.path.join(HERE, 'dragonfly_skin.py')).read())
    for n in tree.body:
        if isinstance(n, ast.Assign) and getattr(n.targets[0], 'id', '') in ('PLACE', 'ROWS', 'FAR'):
            PLACE[n.targets[0].id] = ast.literal_eval(n.value)


def spot(part, s, t):
    x0, y0, x1, y1 = PLACE['PLACE'][part]
    return (x0 + 5 + s * (x1 - x0 - 10)) / 2048, 1 - (y0 + 5 + t * (y1 - y0 - 10)) / 2048


def wing_spot(name, a, b):
    y0, y1 = PLACE['ROWS'][name]
    b0, b1 = PLACE['FAR'][name]
    return (12 + a * 2024) / 2048, 1 - (y0 + (b - b0) / (b1 - b0) * (y1 - y0)) / 2048


class Shape:
    def __init__(self):
        self.V, self.F, self.UV, self.M, self.part, self.count = [], [], [], [], {}, 0

    def add(self, name, points, faces, uvs, material=0):
        """uvs: one per corner of every face"""
        self.part.setdefault(name, []).append((self.count, self.count + len(points)))
        self.V.append(np.asarray(points, float))
        self.F += [tuple(self.count + i for i in f) for f in faces]
        self.UV += uvs
        self.M += [material] * len(faces)
        self.count += len(points)

    def sheet(self, name, fn, S, T, place, flip=False, closed=True, material=0, extra=None):
        """A grid over fn(s, t), closed around t, with its ends closed if they are points."""
        S, T = np.asarray(S), np.asarray(T)
        n = len(T) - closed
        s, t = np.meshgrid(S, T[:n], indexing='ij')
        P = fn(s, t).reshape(-1, 3)
        faces, uvs = [], []
        for i in range(len(S) - 1):
            for j in range(len(T) - 1):
                q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                if flip:
                    q = q[::-1]
                faces.append([a * n + b % n for a, b in q])
                uvs += [place(S[a], T[b]) for a, b in q]
        if extra:
            P, more, muv = extra(P, n)
            faces += more
            uvs += muv
        self.add(name, P, faces, uvs, material)


def spaced(a, b, n):
    return np.linspace(a, b, n)


def model(folder, path):
    """All parts in one mesh, saved to path. Returns which vertices belong to what."""
    read_places()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    m = Shape()
    on = lambda part: lambda s, t: spot(part, s, t)
    left = lambda fn: lambda s, t: fn(s, t)
    right = lambda fn: lambda s, t: fn(s, t) * [-1, 1, 1]
    around = lambda n: spaced(0, 1, n + 1)
    m.sheet('thorax', D.thorax, spaced(0, 1, 74), around(72), on('thorax'))
    # rows of the abdomen crowd together at the joints
    rows = []
    for i in range(10):
        q = np.array([0, .10, .24, .5, 1.2, .35 * D.LONG[i], .6 * D.LONG[i], D.LONG[i] - .55, D.LONG[i] - .22, D.LONG[i] - .08])
        rows += list((D.RINGS[i] + np.sort(q)) / D.RINGS[-1])
    m.sheet('abdomen', D.abdomen, rows + [1], around(44), on('abdomen'))
    m.sheet('neck', D.neck, spaced(0, 1, 14), around(24), on('neck'))
    m.sheet('head', D.skull, spaced(0, 1, 16), around(26), on('skull'))
    m.sheet('head', D.face, spaced(0, 1, 60), around(44), on('face'))
    m.sheet('head', left(D.eye), spaced(0, 1, 40), around(44), on('eye'))
    m.sheet('head', right(D.eye), spaced(0, 1, 40), around(44), on('eye'), flip=True)

    def cord(name, points, radii, n, part, flat=1.0, steps=5):
        P = np.array(points, float)
        k = np.linspace(0, 1, len(P))

        def fn(s, t):
            c = np.stack([D.curve(s, k, P[:, i]) for i in range(3)], -1)
            d = np.stack([D.curve(np.clip(s + .02, 0, 1), k, P[:, i]) - D.curve(np.clip(s - .02, 0, 1), k, P[:, i]) for i in range(3)], -1)
            d /= np.linalg.norm(d, axis=-1, keepdims=True)
            e = np.cross(d, [0, 0, 1.])
            e /= np.linalg.norm(e, axis=-1, keepdims=True)
            r = D.curve(s, k, radii)[..., None]
            return c + r * (np.cos(tau * t)[..., None] * e + flat * np.sin(tau * t)[..., None] * np.cross(e, d))
        m.sheet(name, fn, spaced(0, 1, (len(P) - 1) * steps + 1), around(n), on(part), flip=False)
    # forehead: a small knob with three simple eyes, and the bristles
    ball = lambda c, r: lambda s, t: np.array(c) + D.ball(s, t, (0, 0, 1)) * r
    m.sheet('head', ball((0, -12.45, 1.75), (.62, .50, .42)), spaced(0, 1, 12), around(18), on('dark'))
    for c, r in (((0, -12.88, 1.78), .20), ((.44, -12.66, 1.92), .16), ((-.44, -12.66, 1.92), .16)):
        m.sheet('head', ball(c, r), spaced(0, 1, 9), around(12), on('ocelli'))
    for s in (1, -1):
        cord('feeler', [(s * .95, -12.6, 1.1), (s * 1.12, -13.25, 1.40), (s * 1.3, -13.9, 1.7), (s * 1.75, -15.0, 2.4), (s * 2.2, -16.1, 2.9)], [.26, .20, .10, .055, .02], 7, 'dark', steps=4)
        # claspers at the end: two blades, waisted at their start
        y = D.BACK + D.RINGS[-1]
        z = float(D.middle(y))
        cord('claspers', [(s * .55, y - .7, z + .35), (s * .75, y + .5, z + .45), (s * 1.0, y + 2.0, z + .50), (s * 1.15, y + 3.6, z + .40), (s * 1.0, y + 5.2, z + .15)],
             [.36, .33, .78, .82, .10], 14, 'claspers', flat=.30, steps=6)
    y = D.BACK + D.RINGS[-1]
    cord('claspers', [(0, y - .6, float(D.middle(y)) - .3), (0, y + .8, float(D.middle(y)) - .25), (0, y + 1.7, float(D.middle(y)) - .1)], [.6, .55, .12], 12, 'claspers', flat=.35, steps=5)
    rng = np.random.default_rng(5)
    for i in range(3):
        rows = np.concatenate([spaced(0, .10, 6)[:-1], spaced(.10, D.KNEE - .03, 12), spaced(D.KNEE - .018, D.KNEE + .025, 6), spaced(D.KNEE + .04, D.ANKLE - .02, 22),
                               spaced(D.ANKLE - .008, D.ANKLE + .012, 3), spaced(D.ANKLE + .03, 1, 15)])
        for s, side in SIDES:
            fn = lambda q, t, i=i: D.hip(i, q, t)
            m.sheet('hip', fn if s > 0 else right(fn), spaced(0, 1, 13), around(18), lambda q, t: spot('leg', .06 + .10 * abs(q - .5), t), flip=s < 0)

            def spines(P, n, i=i, s=s):
                """Bristles in two rows, grown out of the skin of the leg, and two claws."""
                more, muv, P = [], [], list(P)
                hip, knee, ankle, toe = D.LEGS[i] * [s, 1, 1]
                bend = np.cross(knee - hip, ankle - knee)
                for r in range(len(rows) - 1):
                    if not (.17 < rows[r] < D.KNEE - .04 or D.KNEE + .035 < rows[r] < D.ANKLE - .03) or (rows[r] < D.KNEE and r % 2):
                        continue
                    shin = rows[r] > D.KNEE
                    way = (ankle - knee if shin else knee - hip)
                    way = way / np.linalg.norm(way)
                    ringc = np.mean(P[r * n:(r + 1) * n], 0)
                    inner = np.cross(bend, way) * (1 if shin else 1)
                    inner /= np.linalg.norm(inner)
                    for lean in (1, -1):
                        out = inner * .55 + lean * bend / np.linalg.norm(bend) * .8
                        j = int(np.argmax([(P[r * n + q] - ringc) @ out for q in range(n)]))
                        a = r * n + j
                        long = (1.05 if shin else .55) * (1 - .35 * (rows[r] - .1)) * rng.uniform(.8, 1.15)
                        # a thin thorn; one corner of its foot is a point of the leg, which ties it to the leg
                        out = out / np.linalg.norm(out)
                        a, across = P[a] - out * 0, np.cross(out, way)
                        P += [a, a + way * .075 - out * .03, a + across * .045 - out * .03 + way * .03, a + (out * .8 + way * .6) * long]
                        e = len(P) - 1
                        a, b, c = e - 3, e - 2, e - 1
                        q = spot('dark', .5, .5), spot('dark', .6, .5), spot('dark', .5, .7)
                        for f in ((a, b, e), (b, c, e), (c, a, e)):
                            more.append(f if s > 0 else f[::-1])
                            muv += list(q)
                last = len(rows) - 2
                way = (toe - ankle) / np.linalg.norm(toe - ankle)
                for lean in (1, -1):
                    ringc = np.mean(P[last * n:(last + 1) * n], 0)
                    out = np.cross(way, Z) * lean
                    j = int(np.argmax([(P[last * n + q] - ringc) @ out for q in range(n)]))
                    a, b, c = last * n + j, last * n + (j + 1) % n, last * n + (j - 1) % n
                    P.append(P[a] + way * .75 + out * .28 - Z * .16)
                    e = len(P) - 1
                    for f in ((a, b, e), (c, a, e), (b, c, e)):
                        more.append(f if s > 0 else f[::-1])
                        muv += [spot('dark', .5, .5), spot('dark', .6, .5), spot('dark', .5, .7)]
                return np.array(P), more, muv
            fn = lambda q, t, i=i: D.leg(i, q, t)
            m.sheet(f'leg{i}.{side}', fn if s > 0 else right(fn), rows, around(10), on('leg'), flip=s < 0, extra=spines)
    A = np.concatenate([spaced(0, .12, 10)[:-1], spaced(.12, .84, 42)[:-1], 1 - .16 * (1 - np.linspace(0, 1, 22)) ** 2.4])
    B = np.concatenate([spaced(0, .24, 9)[:-1], spaced(.24, 1, 12)])
    for k, name in enumerate(('fore', 'hind')):
        for s, side in SIDES:
            fn = lambda a, v, name=name: D.wing(name, a, v)

            def place(a, v, name=name):
                f, r = D.edges(name, np.array([a]))
                return wing_spot(name, a, float(f[0] + (r[0] - f[0]) * v))
            m.sheet(f'{name}.{side}', fn if s > 0 else right(fn), A, B, place, flip=s < 0, closed=False, material=1 + k)
            # the front edge and the main vein are real rods; on the paint alone they would be flat
            a = np.concatenate([spaced(0, .86, 32), 1 - .14 * (1 - np.linspace(0, 1, 14)[1:-1]) ** 2.2])
            f, r = D.edges(name, a)
            lines = D.veins(name, a)
            for b, thick, part in ((f, .17, 'costa'), (lines[2][1], .125, 'dark')):
                last = len(a) if part == 'costa' else 35
                v = np.clip((b - f) / (r - f), 0, 1)
                mid = np.diagonal(D.wing(name, a[:, None] * np.ones(len(a)), np.ones(len(a))[:, None] * v)).T[:last] * [s, 1, 1]
                P, faces, uvs = [], [], []
                for j in range(last):
                    q = thick * (1 - .6 * a[j]) * (1 + 1.2 * (1 - D.ramp(a[j], 0, .06)))
                    P += [mid[j] + q * np.array([0, np.cos(w), np.sin(w)]) for w in (0, tau / 5, 2 * tau / 5, 3 * tau / 5, 4 * tau / 5)]
                    if j:
                        for w in range(5):
                            g = [(j - 1) * 5 + w, j * 5 + w, j * 5 + (w + 1) % 5, (j - 1) * 5 + (w + 1) % 5]
                            faces.append(g if s < 0 else g[::-1])
                            uvs += [spot(part, a[j - 1], w / 5), spot(part, a[j], w / 5), spot(part, a[j], (w + 1) / 5), spot(part, a[j - 1], (w + 1) / 5)][::1 if s < 0 else -1]
                m.add(f'{name}.{side}', P, faces, uvs)
            # hinge: a small lump of muscle that the wing grows out of
            root = (D.WING[name]['root'] + [-.35, 1.0 if name == 'fore' else 1.5, -.25]) * [s, 1, 1]
            m.sheet('hinge', ball(root, (.75, 1.5 if name == 'fore' else 2.1, .42)), spaced(0, 1, 9), around(14), lambda q, t: spot('thorax', .43 + .1 * q, .44 + .02 * t))
    # soft short hair on the chest
    P, faces, uvs = [], [], []
    for _ in range(2600):
        s, t = rng.uniform(.06, .93), rng.uniform(0, 1)
        if rng.random() > .35 + .65 * (s < .4) or (abs(t - .5) < .12 and .38 < s < .9 and rng.random() < .6):
            continue
        q, du, dv = (D.thorax(np.array(s + a), np.array(t + b)) for a, b in ((0, 0), (.004, 0), (0, .004)))
        n = np.cross(du - q, dv - q)
        n /= np.linalg.norm(n)
        if n @ (q - [0, 0, .2]) < 0:
            n = -n
        way = n + np.array([0, .45, -.15]) + rng.normal(0, .22, 3)
        way /= np.linalg.norm(way)
        side = np.cross(way, rng.normal(0, 1, 3))
        side = side / np.linalg.norm(side) * .022
        k = len(P)
        P += [q - side - n * .03, q + side - n * .03, q + way * rng.uniform(.45, 1.15)]
        faces.append((k, k + 1, k + 2))
        h = rng.uniform(.1, .9)
        uvs += [spot('hair', .4, h), spot('hair', .6, h), spot('hair', .5, h)]
    m.add('hair', P, faces, uvs, 3)

    me = bpy.data.meshes.new('dragonfly')
    me.from_pydata((np.concatenate(m.V) * K).tolist(), [], m.F)
    me.polygons.foreach_set('material_index', m.M)
    me.polygons.foreach_set('use_smooth', [True] * len(m.F))
    me.uv_layers.new().data.foreach_set('uv', np.array(m.UV, 'f').ravel())

    def picture(name, plain):
        im = bpy.data.images.load(os.path.join(folder, name), check_existing=True)
        if plain:
            im.colorspace_settings.name = 'Non-Color'
        im.pack()
        return im

    def material(name, kind, ending, clear=False, thin=False):
        q = bpy.data.materials.new(name)
        q.use_nodes = True
        t, b = q.node_tree, q.node_tree.nodes['Principled BSDF']
        c, n, r = (t.nodes.new('ShaderNodeTexImage') for _ in range(3))
        c.image, n.image, r.image = picture(f'{kind}-color.{ending}', 0), picture(f'{kind}-normal.jpg', 1), picture(f'{kind}-rough.jpg', 1)
        t.links.new(c.outputs[0], b.inputs['Base Color'])
        w, split = t.nodes.new('ShaderNodeNormalMap'), t.nodes.new('ShaderNodeSeparateColor')
        t.links.new(n.outputs[0], w.inputs['Color'])
        t.links.new(w.outputs[0], b.inputs['Normal'])
        t.links.new(r.outputs[0], split.inputs[0])
        t.links.new(split.outputs[1], b.inputs['Roughness'])
        t.links.new(split.outputs[2], b.inputs['Metallic'])
        if clear:
            t.links.new(c.outputs[1], b.inputs['Alpha'])
            q.surface_render_method = 'BLENDED'
        q.use_backface_culling = not (clear or thin)
        me.materials.append(q)
    material('Body', 'body', 'jpg')
    material('Forewing', 'wing', 'png', True)
    material('Hindwing', 'wing', 'png', True)
    material('Hair', 'body', 'jpg', thin=True)
    assert not me.validate(), 'broken faces'
    ob = bpy.data.objects.new('dragonfly', me)
    bpy.context.scene.collection.objects.link(ob)
    # outside out, for every closed part
    bpy.ops.wm.save_as_mainfile(filepath=path)
    print('MODEL', m.count, 'vertices', sum(len(f) - 2 for f in m.F), 'triangles')
    return m.part


def points():
    k = lambda *q: tuple(float(c) * K for c in q)
    y = D.BACK + D.RINGS
    at = lambda q: k(q, D.middle(q))
    tip = {n: D.wing(n, np.array([1.0]), np.array([.5]))[0] for n in ('fore', 'hind')}
    root = {n: D.WING[n]['root'] + [0, .9, 0] for n in ('fore', 'hind')}
    return {
        'nose': k(-13.8, -1), 'neck': k(-7.2, .1), 'chest': k(-1.5, 0),
        'abdomen': [at(y[i]) for i in (1, 2, 3, 4, 5, 6, 7)], 'tail': at(y[-1]),
        'fore': {'root': k(*root['fore']), 'tip': k(*tip['fore'])}, 'hind': {'root': k(*root['hind']), 'tip': k(*tip['hind'])},
        'feeler': [k(.95, -12.75, 1.05), k(1.3, -13.9, 1.7), k(2.2, -16.1, 2.9)],
        'legs': [[k(*q) for q in l] for l in D.LEGS],
    }


if __name__ == '__main__':
    folder = os.environ.get('DRAGONFLY_SKIN')
    if not folder:
        folder = tempfile.mkdtemp()
        subprocess.run(['python', os.path.join(HERE, 'dragonfly_skin.py'), folder], check=True)
    path = os.path.join(tempfile.mkdtemp(), 'dragonfly.blend')
    parts = model(folder, path)

    def weights(kit):
        """What the kit makes of it, but the hard parts of head and chest stay stiff."""
        W = kit.weights()
        for name, bone in (('thorax', 'thorax'), ('hair', 'thorax'), ('hinge', 'thorax'), ('hip', 'thorax'), ('head', 'head'), ('claspers', kit.back[-1])):
            for a, b in parts[name]:
                for n in W:
                    W[n][a:b] = n == bone
        return W
    animal = Animal('dragonfly', source=path, name='Dragonfly', out=os.environ.get('KIT_OUT', HERE))
    boost_all('dragonfly')
    Insect(animal, points(), 'dragonfly', weights=weights).finish()
