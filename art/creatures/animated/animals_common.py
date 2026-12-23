"""What fish.py and butterfly.py share: building a skeleton with exact weights, baking a motion written
as a function of time, and exporting. Run those two, not this one:

    blender --background --factory-startup --python animated/fish.py

A motion is a function of the time in seconds that returns {bone: (rotation, offset)}. Both are given along the
axes of the model itself (x across, y towards the tail, z up), as a turn around the joint on top of the parent's.
"""
import os
from math import pi, tau, sin, cos

import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
FPS = 60


# ---- small mathematics

def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def ramp(x, a, b):
    """0 before a, 1 after b, smooth between."""
    return smooth((np.asarray(x, float) - a) / (b - a))


def turn(axis, angle):
    """Rotation matrix around an axis, angle in radians."""
    a = np.asarray(axis, float)
    a = a / np.linalg.norm(a)
    K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + sin(angle) * K + (1 - cos(angle)) * K @ K


X, Y, Z = np.eye(3)


def waves(t, period, *terms):
    """Sum of sines that all repeat after `period`. Each term is (times per period, size, phase in turns)."""
    return sum(size * sin(tau * (n * t / period + phase)) for n, size, phase in terms)


# ---- skeleton and skin

def open_source(path):
    """Open a .blend or import a .glb, without its cameras, lights and movements. Returns (meshes, skeletons)."""
    if path.lower().endswith('.blend'):
        bpy.ops.wm.open_mainfile(filepath=path)
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=path)
    bpy.context.preferences.filepaths.save_version = 0
    for act in list(bpy.data.actions):
        bpy.data.actions.remove(act)
    return [o for o in bpy.data.objects if o.type == 'MESH'], [o for o in bpy.data.objects if o.type == 'ARMATURE']


class Animal:
    def __init__(self, file, source=None, out=None, name=None, length=None, spin=0):
        """file: name of the result. source: the model, a .blend or .glb; ../source/<file>.blend if left out.
        spin: degrees to turn it so that it faces -Y. length: size along y to scale it to. Several meshes are joined."""
        self.file, self.out = file, out or os.environ.get('KIT_OUT') or HERE
        meshes, rigs = open_source(source or os.path.join(HERE, '..', 'source', file + '.blend'))
        self.name = name or (rigs[0].name if rigs else file)
        if source:
            shapes = [m for m in meshes if not (m.parent is None and rigs and not m.vertex_groups)]     # leaves out bone pictures
            self.mesh = self.tidy(shapes or meshes, length, spin)
        else:
            self.mesh = meshes[0]
        self.mesh.parent = None
        for m in list(self.mesh.modifiers):
            self.mesh.modifiers.remove(m)
        self.mesh.vertex_groups.clear()
        for old in rigs:
            data = old.data
            bpy.data.objects.remove(old)
            bpy.data.armatures.remove(data)
        me = self.mesh.data
        self.co = np.empty(len(me.vertices) * 3)
        me.vertices.foreach_get('co', self.co)
        self.co = self.co.reshape(-1, 3)
        self.bones = {}
        self.clips = []
        self.once = set()    # clips that are played once, so they needn't end as they began

    @staticmethod
    def tidy(meshes, length, spin):
        """One mesh, in its pose without skeleton, facing -Y, at the wanted size, with its origin where it was."""
        for o in list(bpy.data.objects):
            if o not in meshes and o.type != 'ARMATURE':
                bpy.data.objects.remove(o)
        for o in meshes:
            place = o.matrix_world.copy()
            o.data = o.data.copy()
            if o.data.shape_keys:
                o.shape_key_clear()
            o.data.transform(place)
            if place.determinant() < 0:
                o.data.flip_normals()
            o.parent = None
            o.matrix_world = Matrix()
        bpy.ops.object.select_all(action='DESELECT')
        for o in meshes:
            o.hide_set(False)
            o.select_set(True)
        bpy.context.view_layer.objects.active = meshes[0]
        if len(meshes) > 1:
            bpy.ops.object.join()
        ob = bpy.context.view_layer.objects.active
        ob.data.transform(Matrix.Rotation(np.radians(spin), 4, 'Z'))
        if length:
            ys = [v.co.y for v in ob.data.vertices]
            ob.data.transform(Matrix.Scale(length / (max(ys) - min(ys)), 4))
        return ob

    def links(self):
        """same: a number for each vertex, equal for vertices in the same place. a, b: the ends of every edge, so numbered."""
        me = self.mesh.data
        _, same = np.unique(np.round(self.co / max(np.ptp(self.co, axis=0)) * 2e5).astype(np.int64), axis=0, return_inverse=True)
        same = same.ravel()
        e = np.empty(len(me.edges) * 2, int)
        me.edges.foreach_get('vertices', e)
        a, b = same[e.reshape(-1, 2)].T
        return same, a, b

    def parts(self):
        """A number for each vertex: the loose part it belongs to. Vertices in the same place count as one."""
        same, a, b = self.links()
        label = np.arange(same.max() + 1)
        while True:
            low = np.minimum(label[a], label[b])
            new = label.copy()
            np.minimum.at(new, label[a], low)
            np.minimum.at(new, label[b], low)
            new = new[new]
            if (new == label).all():
                break
            label = new
        return np.unique(label[same], return_inverse=True)[1].ravel()

    def soften(self, weights, pick, times):
        """Even out the weights along the skin, at the vertices of pick only."""
        same, a, b = self.links()
        count = np.bincount(same)
        many = np.bincount(a, minlength=len(count)) + np.bincount(b, minlength=len(count))
        names = list(weights)
        w = np.stack([np.bincount(same, weights[n]) / count for n in names], 1)
        at = np.zeros(len(count), bool)
        at[same[pick]] = True
        use = at[a] | at[b]
        a, b = a[use], b[use]
        used = [k for k in range(len(names)) if w[np.unique([a, b]), k].any()]
        for _ in range(times):
            total = np.stack([np.bincount(a, w[b, k], len(count)) + np.bincount(b, w[a, k], len(count)) for k in used], 1)
            w[np.ix_(at, used)] = .5 * w[np.ix_(at, used)] + .5 * (total / np.maximum(many, 1)[:, None])[at]
        for k in used:
            weights[names[k]] = np.where(at[same], w[same, k], weights[names[k]])

    def bone(self, name, parent, head, tail):
        self.bones[name] = (parent, np.array(head, float), np.array(tail, float))
        return name

    def build(self, weights):
        """weights: {bone: one number per vertex}"""
        self.order = list(self.bones)
        W = np.stack([np.broadcast_to(weights.get(n, 0.0), len(self.co)) for n in self.order], 1).astype(float)
        # The file format allows four bones for each vertex.
        small = np.argsort(W, 1)[:, :-4]
        lost = np.take_along_axis(W, small, 1).sum(1)
        np.put_along_axis(W, small, 0, 1)
        total = W.sum(1)
        assert total.min() > 1e-6, ('vertices without a bone', int((total < 1e-6).sum()))
        self.W = W / total[:, None]
        print('largest weight dropped', lost.max().round(4))

        ar = bpy.data.armatures.new(self.name)
        rig = self.rig = bpy.data.objects.new(self.name, ar)
        bpy.context.scene.collection.objects.link(rig)
        bpy.context.view_layer.objects.active = rig
        bpy.ops.object.mode_set(mode='EDIT')
        for n, (parent, head, tail) in self.bones.items():
            e = ar.edit_bones.new(n)
            e.head, e.tail = head, tail
            e.align_roll(Vector((0, 0, 1)) if abs((e.tail - e.head).normalized().z) < .9 else Vector((0, 1, 0)))
            if parent:
                e.parent = ar.edit_bones[parent]
        bpy.ops.object.mode_set(mode='OBJECT')
        ob = self.mesh
        for k, n in enumerate(self.order):
            g = ob.vertex_groups.new(name=n)
            for i in np.nonzero(self.W[:, k] > 1e-4)[0]:
                g.add([int(i)], float(self.W[i, k]), 'REPLACE')
        ob.parent = rig
        ob.modifiers.new('Skeleton', 'ARMATURE').object = rig
        self.rest = {n: np.array(ar.bones[n].matrix_local.to_3x3()) for n in self.order}
        for q in rig.pose.bones:
            q.rotation_mode = 'QUATERNION'

    def world(self, pose):
        """For every bone the rotation and offset that takes the rest pose to this pose."""
        out = {}
        for n in self.order:
            parent, head, _ = self.bones[n]
            R, o = pose.get(n, (None, None))
            R = np.eye(3) if R is None else R
            o = np.zeros(3) if o is None else np.asarray(o, float)
            A, a = out[parent] if parent else (np.eye(3), np.zeros(3))
            out[n] = (A @ R, A @ (head + o - R @ head) + a)
        return out

    def skin(self, pose, pick=slice(None)):
        w = self.world(pose)
        R = np.stack([w[n][0] for n in self.order])
        o = np.stack([w[n][1] for n in self.order])
        co, W = self.co[pick], self.W[pick]
        return np.einsum('vb,bij,vj->vi', W, R, co, optimize=True) + W @ o

    def clip(self, name, seconds, motion):
        self.clips.append((name, seconds, motion))

    def bake(self):
        from bpy_extras import anim_utils
        S = bpy.context.scene
        S.render.fps, S.render.fps_base = FPS, 1
        rig = self.rig
        ad = rig.animation_data_create()
        for name, seconds, motion in self.clips:
            count = round(seconds * FPS)
            poses = [motion(k / FPS) for k in range(count)]
            poses.append(poses[0] if self.loops(name) else motion(count / FPS))
            act = bpy.data.actions.new(name)
            act.use_fake_user = True
            slot = act.slots.new('OBJECT', rig.name)
            bag = anim_utils.action_ensure_channelbag_for_slot(act, slot)
            frames = np.arange(count + 1, dtype=float)
            for n in self.order:
                M = self.rest[n]
                quats, spots, last = [], [], None
                for p in poses:
                    R, o = p.get(n, (None, None))
                    q = Quaternion() if R is None else Matrix(M.T @ R @ M).to_quaternion()
                    if last and last.dot(q) < 0:
                        q.negate()
                    last = q
                    quats.append(q[:])
                    spots.append(np.zeros(3) if o is None else M.T @ np.asarray(o, float))
                path = f'pose.bones["{n}"].'
                for what, values in (('rotation_quaternion', np.array(quats)), ('location', np.array(spots))):
                    for i in range(values.shape[1]):
                        fc = bag.fcurves.new(path + what, index=i, group_name=n)
                        fc.keyframe_points.add(count + 1)
                        fc.keyframe_points.foreach_set('co', np.stack([frames, values[:, i]], 1).ravel())
                        fc.keyframe_points.foreach_set('interpolation', np.ones(count + 1, int))
                        fc.update()
        first = bpy.data.actions[self.clips[0][0]]
        ad.action = first
        ad.action_slot = first.slots[0]
        S.frame_start, S.frame_end = 0, round(self.clips[0][1] * FPS)
        S.frame_set(0)

    def loops(self, name):
        return name not in self.once

    def report(self):
        """Numbers that show creases, jumps and drift, from the same skinning the engine does."""
        me = self.mesh.data
        e = np.empty(len(me.edges) * 2, int)
        me.edges.foreach_get('vertices', e)
        e = e.reshape(-1, 2)
        rest = np.linalg.norm(self.co[e[:, 0]] - self.co[e[:, 1]], axis=1)
        ok = rest > 2e-4
        where = ''
        for name, seconds, motion in self.clips:
            n = round(seconds * FPS)
            a, b = self.skin(motion(0)), self.skin(motion(seconds))
            before, after = self.skin(motion(seconds - 1 / FPS)), self.skin(motion(1 / FPS))
            worst, shortest, middle = 1, 1, []
            for k in range(0, n, max(1, n // 60)):
                p = self.skin(motion(k / FPS))
                r = np.linalg.norm(p[e[:, 0]] - p[e[:, 1]], axis=1)[ok] / rest[ok]
                if r.max() > worst:
                    where = self.co[e[ok][r.argmax()]].round(3).tolist()
                worst, shortest = max(worst, r.max()), min(shortest, r.min())
                middle.append((p.min(0) + p.max(0)) / 2)
            step = np.linalg.norm(after - a, axis=1).max(), np.linalg.norm(b - before, axis=1).max()
            if not self.loops(name):
                print(f'CLIP {name} {seconds}s  played once  edges stretch {shortest:.2f}..{worst:.2f}')
                continue
            print(f'CLIP {name} {seconds}s  loop gap {np.linalg.norm(a - b, axis=1).max():.2e}  '
                  f'step before/after loop {step[1]:.4f}/{step[0]:.4f}  edges stretch {shortest:.2f}..{worst:.2f} at {where}')

    def save(self):
        self.report()
        self.bake()
        out = os.path.join(self.out, self.file)
        os.makedirs(self.out, exist_ok=True)
        bpy.ops.outliner.orphans_purge(do_recursive=True)
        bpy.ops.wm.save_as_mainfile(filepath=out + '.blend')
        bpy.ops.export_scene.gltf(
            filepath=out + '.glb', export_format='GLB', export_yup=True, export_tangents=True,
            export_cameras=False, export_lights=False, export_image_format='AUTO', export_jpeg_quality=95,
            export_animation_mode='ACTIONS', export_force_sampling=True, export_frame_step=1,
            export_optimize_animation_size=True, export_optimize_animation_keep_anim_armature=True,
            export_influence_nb=4)
        print('SAVED', out, os.path.getsize(out + '.glb') // 1000, 'kB')


def blend(p, q, part):
    """The pose between p and q. part: one number, or a function of the bone's name."""
    out = {}
    for n in sorted(k for k in set(p) | set(q) if isinstance(k, str)):
        w = float(part(n) if callable(part) else part)
        (R, a), (T, b) = (((np.eye(3) if r is None else r), (np.zeros(3) if o is None else o)) for r, o in (p.get(n, (None, None)), q.get(n, (None, None))))
        between = Matrix(R).to_quaternion().slerp(Matrix(T).to_quaternion(), w)
        out[n] = (np.array(between.to_matrix()), a * (1 - w) + b * w)
    return out


def chain(at, joints):
    """Weights along a row of bones that start at `joints`, for vertices at `at`. Each hand-over is spread
    from the middle of one bone to the middle of the next, so the skin bends in a curve, not at a hinge."""
    joints = np.asarray(joints, float)
    ends = np.append(joints, 2 * joints[-1] - joints[-2] if len(joints) > 1 else joints[-1] + 1)
    mid = (ends[:-1] + ends[1:]) / 2
    on = [np.ones(len(at))] + [ramp(at, mid[i - 1], mid[i]) for i in range(1, len(joints))] + [np.zeros(len(at))]
    return [on[i] - on[i + 1] for i in range(len(joints))]


# ---- signals that repeat

GRID = 2048


class Track:
    """A value that repeats after `period` seconds."""
    def __init__(self, period, values):
        self.period, self.values = period, np.asarray(values, float)

    def __call__(self, t):
        x = (t / self.period % 1) * GRID
        i = int(x)
        a, b = self.values[i % GRID], self.values[(i + 1) % GRID]
        return a + (b - a) * (x - i)

    def spring(self, hertz, damping=.7):
        """What a springy part does that is dragged along: late, softer, and swinging on a little."""
        f = np.fft.rfftfreq(GRID, self.period / GRID) / hertz
        H = 1 / (1 - f * f + 2j * damping * f)
        return Track(self.period, np.fft.irfft(np.fft.rfft(self.values) * H, GRID))

    def speed(self):
        f = np.fft.rfftfreq(GRID, self.period / GRID)
        return Track(self.period, np.fft.irfft(np.fft.rfft(self.values) * 2j * pi * f, GRID))


def keys(period, spots):
    """Smooth way through (seconds, value), standing still for an instant at each."""
    spots = spots + [(spots[0][0] + period, spots[0][1])]
    out = []
    for t in np.arange(GRID) * period / GRID:
        t = t if t >= spots[0][0] else t + period
        for (a, u), (b, v) in zip(spots, spots[1:]):
            if a <= t <= b:
                out.append(u + (v - u) * (.5 - .5 * cos(pi * (t - a) / (b - a))))
                break
    return Track(period, out)


def noise(period, *terms):
    return Track(period, [waves(t, period, *terms) for t in np.arange(GRID) * period / GRID])


def pulse(t, middle, width):
    """A soft bump of height 1."""
    x = (t - middle) / width
    return np.where(np.abs(x) < 1, (1 - x * x) ** 2, 0)


# ---- shapes: where a vertex lies on a limb or fin

def on_line(p, line):
    """Nearest place on a line of points: how far along it (in the unit of the model) and how far off."""
    line = np.asarray(line, float)
    best, along, run = np.full(len(p), np.inf), np.zeros(len(p)), 0
    for i, (a, b) in enumerate(zip(line, line[1:])):
        d = b - a
        size = np.linalg.norm(d)
        t = (p - a) @ d / size ** 2
        t = np.clip(t, 0, np.inf if i == len(line) - 2 else 1)
        off = np.linalg.norm(p - a - np.minimum(t, 1)[:, None] * d, axis=1)
        near = off < best
        best[near], along[near] = off[near], run + t[near] * size
        run += size
    return along, best


def on_sheet(p, front, back, tip_front, tip_back):
    """Place on a fin or wing with these four corners. a: 0 at its front edge, 1 at its back edge. v: 0 at its base,
    1 at its outer edge. off: distance from the sheet."""
    F, B, f, b = (np.asarray(q, float) for q in (front, back, tip_front, tip_back))
    a, v = np.full(len(p), .5), np.full(len(p), .5)
    for _ in range(25):
        out = np.outer(1 - a, f - F) + np.outer(a, b - B)
        r = F + np.outer(a, B - F) + v[:, None] * out - p
        da, dv = (B - F) + v[:, None] * ((b - B) - (f - F)), out
        A, D, C = (da * da).sum(1), (dv * dv).sum(1), (da * dv).sum(1)
        g, h = (da * r).sum(1), (dv * r).sum(1)
        det = np.maximum(A * D - C * C, 1e-3 * A * D + 1e-30)
        a = np.clip(a - np.clip((D * g - C * h) / det, -.5, .5), -1.5, 2.5)
        v = np.clip(v - np.clip((A * h - C * g) / det, -.5, .5), -1.5, 4)
    out = np.outer(1 - a, f - F) + np.outer(a, b - B)
    return a, v, np.linalg.norm(F + np.outer(a, B - F) + v[:, None] * out - p, axis=1)
