"""Turns a downloaded dinosaur into a light terrarium animal: few triangles, two small textures, the colours of
the other animals, one skeleton and only the movements the tank needs. Some get movements made here, and babies.
    D:/blender/blender.exe --background --factory-startup --python-exit-code 3 --python make_dino.py -- stegosaurus [...]
In an open Blender:  exec(open(path).read()); build('stegosaurus')   (works in its own scene, touches nothing else)
Reads found/<name>/<name>.glb (never changed), writes found/ready/<name>.glb.
Lengths are in units of 10 cm; the animals face -Y in Blender (+Z in the engine)."""
import bpy, bmesh, sys, os, math, tempfile, numpy as np
from math import sin, cos, pi, tau, radians
from mathutils import Matrix, Vector, Quaternion
from mathutils.kdtree import KDTree
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(globals().get('__file__') or r'F:\javaFx\window-demo\my_walpaper_engine\art\creatures\found\make_dino.py'))
TEX = 1024            # colour; the relief picture is half as wide
FPS = 24

def names(prefix, a, b): return [f'{prefix}{i}' for i in range(a, b)]

# size: (axis, units, clip whose first pose is measured). tris: budget. rest: 'bind' keeps the file's rest pose,
# 'ref' takes the reference clip's first pose (when the rest pose is not a standing animal).
CFG = {
    'stegosaurus': dict(size=('y', .62, 'IdleA'), tris=7000, ref='IdleA',
        clips={'idle': 'IdleA', 'walk': 'Walk', 'run': 'Run', 'eat': 'Eat', 'drink': 'Drink', 'roar': 'Roar'}),
    'raptor': dict(size=('y', .42, 'Idle_01'), tris=6000, ref='Idle_01',
        clips={'idle': 'Idle_02', 'walk': 'Walk', 'run': 'Jog', 'eat': 'Eat Prey', 'drink': 'Drink', 'roar': 'Roar_01', 'call': 'Call_Alert', 'bite': 'Bite_01'}),
    'pachy': dict(size=('y', .46, 'IdleA'), tris=6000, ref='IdleA',
        clips={'idle': 'IdleA', 'walk': 'Walk', 'run': 'Run', 'eat': 'EatLow', 'drink': 'Drink', 'roar': 'Roar', 'call': 'Bark'}),
    'trex': dict(size=('y', .66, '01_Idle'), tris=8000, ref='01_Idle', drop=['Eye_Cornea'],
        clips={'idle': '01_Idle', 'walk': '02_Walk', 'run': '03_Run', 'attack': '04_Attack'},
        rig=dict(neck=['DEF-neck.01_14', 'DEF-neck.02_13', 'DEF-neck.03_12', 'DEF-neck.04_11'], head='DEF-head_10', jaw='DEF-jaw_3',
                 body=['DEF-pelvis_87'], chest=['DEF-spine.01_36', 'DEF-spine.02_35', 'DEF-spine.03_34'],
                 tail=['DEF-tail.01_48', 'DEF-tail.02_47', 'DEF-tail.03_46', 'DEF-tail.04_45', 'DEF-tail.05_44', 'DEF-tail.06_43', 'DEF-tail.07_42'],
                 legs=[('DEF-thigh.L_66', 'DEF-shin.L_64', 'DEF-metatarsus.L_63'), ('DEF-thigh.R_84', 'DEF-shin.R_82', 'DEF-metatarsus.R_81')]),
        make=['eat', 'drink', 'roar'], reach=dict(neck=62, body=30, chest=22, head=-8)),
    'argentinosaurus': dict(skin='hide', grain=.28, size=('y', 1.15, 'Armature|ArmatureAction'), tris=10000, ref='Armature|ArmatureAction', rest='ref',
        clips={'walk': 'Armature|ArmatureAction'},
        rig=dict(neck=['Bone.001_02', 'Bone.002_03', 'Bone.003_04', 'Bone.004_05', 'Bone.005_06', 'Bone.006_07', 'Bone.007_08', 'Bone.008_09', 'Bone.009_010', 'Bone.010_011', 'Bone.011_012'],
                 head='Bone.013_013', jaw=None, body=[], chest=[],
                 tail=['Bone.012_029', 'Bone.014_030', 'Bone.015_031', 'Bone.016_032', 'Bone.017_033', 'Bone.018_034', 'Bone.019_035', 'Bone.020_036'], legs=[]),
        make=['idle', 'eat', 'drink', 'roar'], reach=dict(neck=150, body=0, chest=0, head=-45)),
    'pteranodon': dict(skin=None, size=('x', .66, '04_Flapping_Flight'), tris=7000, ref='01_Idle_Quadrupedal', air=['fly', 'glide', 'bite'],
        clips={'idle': '01_Idle_Quadrupedal', 'walk': '02_Walk_Quadrupedal', 'takeoff': '03_Takeoff_QuadLaunch', 'fly': '04_Flapping_Flight', 'glide': '05_Soaring_Glide', 'bite': '06_Aerial_Bite_Attack'}),
    'triceratops': dict(size=('y', .66, None), tris=8000, bones='TRIKE',
        rig=dict(neck=['neck'], head='head', jaw='jaw', body=['pelvis'], chest=['chest'], tail=['tail1', 'tail2', 'tail3', 'tail4', 'tail5'],
                 legs=[tuple(f'{n}.{side}' for n in names) for names in (['upperarm', 'forearm', 'hand'], ['thigh', 'shin', 'foot']) for side in 'LR'], clear=.026),
        make=['idle', 'eat', 'drink', 'roar'], gaits=['walk', 'run'], reach=dict(neck=30, body=0, chest=12, head=22)),
}

# ------------------------------------------------------------------ helpers
def only(o):
    bpy.context.view_layer.update()
    for x in bpy.context.view_layer.objects: x.select_set(False)
    o.select_set(True); bpy.context.view_layer.objects.active = o
def tris(o): o.data.calc_loop_triangles(); return len(o.data.loop_triangles)
def frame(f): bpy.context.scene.frame_set(int(f // 1), subframe=f % 1); bpy.context.view_layer.update()
def points(meshes):
    dg = bpy.context.evaluated_depsgraph_get(); L = []
    for o in meshes:
        e = o.evaluated_get(dg); m = e.to_mesh(); a = np.empty(len(m.vertices) * 3, 'f'); m.vertices.foreach_get('co', a); w = np.array(e.matrix_world)
        L.append(a.reshape(-1, 3) @ w[:3, :3].T + w[:3, 3]); e.to_mesh_clear()
    return np.concatenate(L)
def base_name(n): return n[:-4] if len(n) > 4 and n[-4] == '.' and n[-3:].isdigit() else n

def work_scene(name):
    old = bpy.data.scenes.get('work ' + name)
    if old:
        for o in list(old.collection.all_objects): bpy.data.objects.remove(o)
        bpy.data.scenes.remove(old)
    sc = bpy.data.scenes.new('work ' + name); bpy.context.window.scene = sc; sc.render.fps = FPS
    return sc

# ------------------------------------------------------------------ reading the source
class Source:
    def __init__(self, name, C):
        had = set(bpy.data.actions)
        bpy.ops.import_scene.gltf(filepath=f'{HERE}/{name}/{name}.glb')
        sc = bpy.context.scene
        self.actions = {base_name(a.name): a for a in bpy.data.actions if a not in had}
        for a in bpy.data.actions:          # the file's own name wins over a renamed copy
            if a not in had: self.actions[a.name] = a
        self.new_actions = [a for a in bpy.data.actions if a not in had]
        for o in [o for o in sc.collection.all_objects if o.name.startswith('Icosphere')]: bpy.data.objects.remove(o)
        self.arm = next((o for o in sc.collection.all_objects if o.type == 'ARMATURE'), None)
        self.meshes = []
        for o in [o for o in sc.collection.all_objects if o.type == 'MESH']:
            if o.data.materials and all(any(m.name.startswith(d) for d in C.get('drop', [])) for m in o.data.materials): bpy.data.objects.remove(o)
            else: self.meshes.append(o)
        if self.arm and self.arm.animation_data:
            for t in self.arm.animation_data.nla_tracks: t.mute = True
        self.basis0 = {pb.name: pb.matrix_basis.copy() for pb in self.arm.pose.bones} if self.arm else {}
    def start(self, clip):
        if not self.arm: return (1, 1)
        a = self.actions.get(clip) or self.actions.get(clip + '.001')
        assert a, f'no clip {clip}; there are {sorted(self.actions)}'
        ad = self.arm.animation_data or self.arm.animation_data_create(); ad.action = None
        for pb in self.arm.pose.bones: pb.matrix_basis = self.basis0[pb.name]
        ad.action = a; ad.action_slot = a.slots[0]
        return a.frame_range

# ------------------------------------------------------------------ movements made here
def rotation(axis, deg): return Quaternion(Vector(axis), radians(deg)).to_matrix().to_4x4()
def about(p, m): return Matrix.Translation(p) @ m @ Matrix.Translation(-p)
def smooth(x): x = min(max(x, 0.0), 1.0); return x * x * (3 - 2 * x)

class Rig:
    """Turns bones about their own heads in the animal's axes (x sideways, -y ahead, z up), on top of a pose.
    Legs keep their feet where they were, however the body moves."""
    def __init__(self, arm, spec, probe):
        self.spec = spec; self.parent = {b.name: (b.parent.name if b.parent else None) for b in arm.data.bones}
        self.order = []
        def walk(b): self.order.append(b.name); [walk(c) for c in b.children]
        [walk(b) for b in arm.data.bones if not b.parent]
        for part in ('neck', 'body', 'chest', 'tail'):
            missing = [b for b in spec[part] if b not in self.parent]
            assert not missing, f'no bones {missing}'
        self.probe = probe          # (point in the pose the mesh was built in, its bone)
    def pose(self, base, turns, shift=(0, 0, 0), legs=None):
        """base: {bone: matrix}. turns: {bone: 4x4 rotation}. legs: {upper bone: (foot place, foot turn)}"""
        D = {}; fixed = {}
        for b in self.order:
            p = self.parent[b]; up = D[p] if p else Matrix.Translation(Vector(shift))
            if b in fixed: D[b] = fixed[b]; continue
            chain = next((l for l in self.spec['legs'] if l[0] == b), None)
            if chain:
                a, k, f = chain
                hip, knee, ankle = (base[x].translation.copy() for x in chain)
                want, tilt = (legs or {}).get(a, (ankle, Matrix()))
                root = up @ hip; l1 = (knee - hip).length; l2 = (ankle - knee).length
                d = want - root; r = min(max(d.length, abs(l1 - l2) * 1.01), (l1 + l2) * .999); u = d.normalized()
                x = (l1 * l1 - l2 * l2 + r * r) / (2 * r); h = max(l1 * l1 - x * x, 0) ** .5
                k0 = knee - (hip + ankle) / 2; side = (k0 - u * k0.dot(u)).normalized()
                nk = root + u * x + side * h; na = root + u * r
                D[a] = Matrix.Translation(root) @ (knee - hip).rotation_difference(nk - root).to_matrix().to_4x4() @ Matrix.Translation(-hip)
                fixed[k] = Matrix.Translation(nk) @ (ankle - knee).rotation_difference(na - nk).to_matrix().to_4x4() @ Matrix.Translation(-knee)
                fixed[f] = Matrix.Translation(na) @ tilt @ Matrix.Translation(-ankle)
                continue
            head = base[b].translation
            D[b] = up @ about(head, turns[b]) if b in turns else up
        return {b: D[b] @ base[b] for b in self.order}, D

    def lower(self, depth, reach, extra=None):
        """Turns that bring the head down; depth 1 is what `reach` gives."""
        s = self.spec; t = {}
        def spread(bones, deg):
            for i, b in enumerate(bones): t[b] = rotation((1, 0, 0), deg / len(bones))
        spread(s['body'], reach['body'] * depth); spread(s['chest'], reach['chest'] * depth); spread(s['neck'], reach['neck'] * depth)
        t[s['head']] = rotation((1, 0, 0), reach['head'] * depth)
        spread(s['tail'][:4], -reach['body'] * .5 * depth)      # the tail stays level
        for b, m in (extra or {}).items(): t[b] = t.get(b, Matrix()) @ m
        return t

    def depth_for(self, base, reach, height):
        """How far down the head has to go so that its front is at this height."""
        lo, hi = 0.0, 1.6
        for _ in range(24):
            mid = (lo + hi) / 2; _, D = self.pose(base, self.lower(mid, reach))
            z = (D[self.probe[1]] @ self.probe[0]).z
            lo, hi = (mid, hi) if z > height else (lo, mid)
        return (lo + hi) / 2

def made(rig, kind, idle, reach, L):
    """A movement as a list of poses, on top of the idle poses (which keep breathing)."""
    s = rig.spec; neck = s['neck']; head = s['head']; jaw = s['jaw']; tail = s['tail']
    seconds = {'idle': 6.0, 'eat': 5.0, 'drink': 5.0, 'roar': 3.0}[kind]
    N = round(seconds * FPS); out = []
    at_ground = rig.depth_for(idle[0], reach, L * .012 + s.get('clear', 0)) if kind in ('eat', 'drink') else 0
    for i in range(N + 1):
        t = i / N; w = tau * t; base = idle[i % (len(idle) - 1 or 1)]
        extra = {}
        def add(b, m):
            if b: extra[b] = extra.get(b, Matrix()) @ m
        for j, b in enumerate(tail): add(b, rotation((0, 0, 1), 3.0 * sin(w * 2 - j * .55)))
        for j, b in enumerate(neck): add(b, rotation((0, 0, 1), 6.0 / len(neck) * sin(w - j * .2)))
        depth = 0
        if kind == 'idle':
            for j, b in enumerate(neck): add(b, rotation((1, 0, 0), 14.0 / len(neck) * sin(w)))
            add(head, rotation((0, 0, 1), 16 * sin(w * 2 + 1) * smooth(sin(w) * 2)))
        elif kind == 'drink':       # down, three long sips, up again
            down = smooth(t / .22) * (1 - smooth((t - .78) / .22))
            sip = sin(pi * ((t - .25) / .5 * 3 % 1)) ** 2 if .25 < t < .75 else 0
            depth = at_ground * down - .025 * sip
            add(jaw, rotation((1, 0, 0), 9 * sip * down))
        elif kind == 'eat':         # pulls at the plants, lifts to chew, goes back down
            down = smooth(t / .18) * (1 - smooth((t - .82) / .18))
            lift = smooth((t - .46) / .1) * (1 - smooth((t - .66) / .1))
            depth = at_ground * .92 * down * (1 - .45 * lift)
            tug = sin(tau * 7 * t) * down * (1 - lift)
            add(head, rotation((0, 0, 1), 12 * sin(tau * 3 * t) * down * (1 - lift)) @ rotation((1, 0, 0), -5 * max(tug, 0)))
            add(jaw, rotation((1, 0, 0), 14 * max(0, sin(tau * 12 * t)) * down))
        else:                       # gathers, throws the head up, opens wide and shakes
            gather = smooth(t / .16) * (1 - smooth((t - .16) / .14))
            up = smooth((t - .18) / .14) * (1 - smooth((t - .76) / .24))
            shake = sin(tau * 11 * t) * up
            for b in neck: add(b, rotation((1, 0, 0), (16 * gather - 30 * up) / len(neck)))
            add(head, rotation((1, 0, 0), -14 * up) @ rotation((0, 0, 1), 4 * shake))
            add(jaw, rotation((1, 0, 0), 34 * up + 3 * shake))
            for j, b in enumerate(s['chest']): add(b, rotation((1, 0, 0), -7 * up / len(s['chest'])))
            for j, b in enumerate(tail): add(b, rotation((1, 0, 0), -10 * up / len(tail)))
        M, _ = rig.pose(base, rig.lower(depth, reach, extra))
        out.append(M)
    return out

# ------------------------------------------------------------------ the skin
def lin(c): return np.where(c <= .04045, c / 12.92, ((np.maximum(c, 0) + .055) / 1.055) ** 2.4)
def srgb(c): return np.where(c <= .0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - .055)
Yw = np.array([.2126, .7152, .0722])
def true_colours(col, used, floor=.27):
    """The maker's colours, untouched. Only a very dark animal is lifted a little (same hue), to be seen when tiny."""
    y = srgb(col @ Yw); mid = float(np.median(y[used]))
    print('COLOUR middle', round(mid, 2))
    if mid >= floor: return col
    new = lin(y ** (np.log(floor) / np.log(max(mid, .02))))
    return np.clip(col * (new / np.maximum(col @ Yw, 1e-5))[..., None], 0, 1)

def detail_nodes(m, b, skin, tile):
    """Lays a pattern of scales or folds over the animal in space, so that no seam of the layout shows.
    It adds relief to the normals and gives back the height, for shading the colour. Eyes stay smooth."""
    nt, lk = m.node_tree.nodes, m.node_tree.links
    if not skin or 'eye' in m.name.lower() or 'cornea' in m.name.lower():
        v = nt.new('ShaderNodeRGB'); v.outputs[0].default_value = (.5, .5, .5, 1); return v.outputs[0]
    img = bpy.data.images.load(f'{HERE}/skin/{skin}.png', check_existing=True); img.colorspace_settings.name = 'Non-Color'
    at = nt.new('ShaderNodeTexCoord'); place = nt.new('ShaderNodeMapping'); place.inputs['Scale'].default_value = (1 / tile,) * 3
    lk.new(at.outputs['Object'], place.inputs['Vector'])
    t = nt.new('ShaderNodeTexImage'); t.image = img; t.projection = 'BOX'; t.projection_blend = .3; lk.new(place.outputs[0], t.inputs[0])
    bump = nt.new('ShaderNodeBump'); bump.inputs['Strength'].default_value = .6; bump.inputs['Distance'].default_value = tile * .025
    lk.new(t.outputs['Color'], bump.inputs['Height'])
    if b.inputs['Normal'].is_linked: lk.new(b.inputs['Normal'].links[0].from_socket, bump.inputs['Normal'])
    lk.new(bump.outputs[0], b.inputs['Normal'])
    return t.outputs['Color']

def bake_skin(body, name, skin, tile):
    """One layout and two small pictures (colour and relief) out of however many the file had."""
    sc = bpy.context.scene; me = body.data; only(body)
    old = me.uv_layers['UVMap']
    me.uv_layers.new(name='Skin'); me.uv_layers.active = me.uv_layers['Skin']
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=radians(70), island_margin=.006, area_weight=.3)
    bpy.ops.object.mode_set(mode='OBJECT')
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 4; sc.cycles.use_denoising = False
    sc.render.bake.margin = 6; sc.render.bake.use_selected_to_active = False; sc.render.bake.use_clear = True
    mats = list({s.material for s in body.material_slots if s.material})
    feeds = {}
    size = TEX; far = max(body.dimensions)
    sc.world = bpy.data.worlds.new(name + ' shade'); sc.world.light_settings.distance = far * .09
    for m in mats:
        nt, lk = m.node_tree.nodes, m.node_tree.links
        b = next(x for x in nt if x.type == 'BSDF_PRINCIPLED')
        for x in list(nt):
            if x.type == 'TEX_IMAGE' and not x.inputs[0].is_linked: u = nt.new('ShaderNodeUVMap'); u.uv_map = 'UVMap'; lk.new(u.outputs[0], x.inputs[0])
            elif x.type == 'UVMAP': x.uv_map = 'UVMap'
            elif x.type == 'NORMAL_MAP': x.uv_map = 'UVMap'
        s = b.inputs['Base Color']
        if s.is_linked: col = s.links[0].from_socket
        else: v = nt.new('ShaderNodeRGB'); v.outputs[0].default_value = s.default_value; col = v.outputs[0]
        for slot in ('Metallic', 'Alpha'):
            for l in list(b.inputs[slot].links): lk.remove(l)
        b.inputs['Metallic'].default_value = 0; b.inputs['Alpha'].default_value = 1
        out = next(x for x in nt if x.type == 'OUTPUT_MATERIAL')
        feeds[m] = (col, b, out, detail_nodes(m, b, skin, tile))
    def bake(kind, size=size):
        img = bpy.data.images.new(f'{name} bake {kind}', size, size, alpha=False, float_buffer=True, is_data=True)
        for m in mats:
            nt, lk = m.node_tree.nodes, m.node_tree.links; col, b, out, height = feeds[m]
            if kind in ('normal', 'shade'): lk.new(b.outputs[0], out.inputs['Surface'])
            else: e = nt.new('ShaderNodeEmission'); lk.new(col if kind == 'colour' else height, e.inputs[0]); lk.new(e.outputs[0], out.inputs['Surface'])
            t = nt.new('ShaderNodeTexImage'); t.image = img; nt.active = t
        only(body); me.uv_layers.active = me.uv_layers['Skin']
        sc.cycles.samples = {'colour': 4, 'height': 4, 'normal': 12, 'shade': 32}[kind]
        bpy.ops.object.bake(type={'normal': 'NORMAL', 'shade': 'AO'}.get(kind, 'EMIT'))
        a = np.empty(size * size * 4, 'f'); img.pixels.foreach_get(a); bpy.data.images.remove(img)
        return a.reshape(size, size, 4)[:, :, :3].copy()
    col, shade, height, nrm = bake('colour'), bake('shade'), bake('height'), bake('normal', size // 2)
    used = col.sum(-1) > 1e-4
    col = true_colours(col, used)
    relief = height[..., 0]; relief = relief - relief[used].mean()
    col = np.clip(col * np.clip(1 + relief * .9, .72, 1.22)[..., None] * (1 - .45 * (1 - np.clip(shade[..., :1], 0, 1))), 0, 1)
    tmp = tempfile.mkdtemp()
    def save(kind, a, is_colour):
        size = a.shape[0]
        img = bpy.data.images.new('t', size, size, alpha=False); px = np.ones((size, size, 4), 'f'); px[:, :, :3] = srgb(a) if is_colour else a
        img.colorspace_settings.name = 'sRGB' if is_colour else 'Non-Color'; img.pixels.foreach_set(px.ravel())
        path = f'{tmp}/{name}_{kind}.jpg'; img.filepath_raw = path; img.file_format = 'JPEG'; img.save(quality=90); bpy.data.images.remove(img)
        im = bpy.data.images.load(path); im.name = f'{name}_{kind}'; im.colorspace_settings.name = 'sRGB' if is_colour else 'Non-Color'; im.pack(); return im
    pictures = save('colour', col, True), save('normal', nrm, False)
    for u in [u.name for u in me.uv_layers if u.name != 'Skin']: me.uv_layers.remove(me.uv_layers[u])
    me.uv_layers['Skin'].name = 'UVMap'
    me.materials.clear(); me.materials.append(material(name, *pictures))
    for p in me.polygons: p.material_index = 0

def material(name, colour, normal):
    m = bpy.data.materials.new(name + ' skin'); m.use_nodes = True; nt, lk = m.node_tree.nodes, m.node_tree.links
    b = next(x for x in nt if x.type == 'BSDF_PRINCIPLED'); b.inputs['Roughness'].default_value = .72
    t = nt.new('ShaderNodeTexImage'); t.image = colour; lk.new(t.outputs[0], b.inputs['Base Color'])
    u = nt.new('ShaderNodeTexImage'); u.image = normal; n = nt.new('ShaderNodeNormalMap'); lk.new(u.outputs[0], n.inputs['Color']); lk.new(n.outputs[0], b.inputs['Normal'])
    m.use_backface_culling = False; return m

# ------------------------------------------------------------------ animals that came without a skeleton
def chain(prefix, points, parent):
    return [(f'{prefix}{i + 1}', f'{prefix}{i}' if i else parent, points[i], points[i + 1]) for i in range(len(points) - 1)]

def leg(names, side, x, points, parent):
    return [(f'{n}.{side}', f'{names[i - 1]}.{side}' if i else parent, (x[i] * (1 if side == 'L' else -1), *points[i]), (x[i + 1] * (1 if side == 'L' else -1), *points[i + 1])) for i, n in enumerate(names)]

ARM, THIGH = ['upperarm', 'forearm', 'hand'], ['thigh', 'shin', 'foot']
TRIKE = [('pelvis', None, (0, .066, .181), (0, .030, .192)), ('spine', 'pelvis', (0, .030, .192), (0, -.020, .196)), ('chest', 'spine', (0, -.020, .196), (0, -.090, .178)),
         ('neck', 'chest', (0, -.090, .178), (0, -.145, .157)), ('head', 'neck', (0, -.145, .157), (0, -.255, .100)), ('jaw', 'head', (0, -.160, .120), (0, -.245, .080)),
         *chain('tail', [(0, .095, .187), (0, .140, .182), (0, .190, .170), (0, .245, .153), (0, .305, .143), (0, .372, .158)], 'pelvis'),
         *[b for side in 'LR' for b in leg(ARM, side, [.055, .068, .074, .076], [(-.053, .150), (-.031, .083), (-.058, .030), (-.084, .006)], 'chest')],
         *[b for side in 'LR' for b in leg(THIGH, side, [.050, .068, .074, .076], [(.072, .170), (.054, .094), (.075, .036), (.050, .006)], 'pelvis')]]

def trike_allowed(v):
    """Which bones may move this point of the triceratops."""
    x, y, z = v
    if y < -.158 and z < .118 + (y + .17) * .25: return ['jaw']
    if y < -.155 or (y < -.108 and z > .135): return ['head']           # the frill is part of the skull
    side = 'L' if x > 0 else 'R'
    for names, at in ((ARM, -.052), (THIGH, .066)):
        if abs(x) > .030 and abs(y - at) < .052 and z < .115: return [f'{n}.{side}' for n in names]
    body = ['pelvis', 'spine', 'chest', 'neck', 'tail1', 'tail2', 'tail3', 'tail4', 'tail5']
    if y > .12: return body[4:] + ['pelvis']
    for names, at in ((ARM, -.052), (THIGH, .066)):
        if abs(x) > .035 and abs(y - at) < .058 and z < .19: return body + [f'{names[0]}.{side}']
    return body

def own_skeleton(name, bones):
    ad = bpy.data.armatures.new(name + ' skeleton'); arm = bpy.data.objects.new(name + ' skeleton', ad); bpy.context.scene.collection.objects.link(arm); only(arm)
    bpy.ops.object.mode_set(mode='EDIT')
    for b, parent, head, tail in bones:
        e = ad.edit_bones.new(b); e.head = head; e.tail = tail
        if parent: e.parent = ad.edit_bones[parent]
    bpy.ops.object.mode_set(mode='OBJECT')
    return arm, [b[0] for b in bones], {b[0]: b[1] for b in bones}

def own_weights(body, bones, allowed, smoothing=6):
    """Each point follows the bones it is near, among those that may move it, and then the steps are smoothed out."""
    me = body.data; names = [b[0] for b in bones]; n = len(me.vertices)
    ends = {b: (Vector(h), Vector(t)) for b, _, h, t in bones}
    W = np.zeros((n, len(names)))
    for v in me.vertices:
        for b in allowed(v.co):
            h, t = ends[b]; along = t - h; u = min(max((v.co - h).dot(along) / along.length_squared, 0), 1)
            W[v.index, names.index(b)] = 1 / max((v.co - h - along * u).length, .004) ** 4
    W /= W.sum(1, keepdims=True)
    E = np.array([e.vertices for e in me.edges])
    for _ in range(smoothing):
        total = W.copy(); count = np.ones(n)
        np.add.at(total, E[:, 0], W[E[:, 1]]); np.add.at(total, E[:, 1], W[E[:, 0]]); np.add.at(count, E[:, 0], 1); np.add.at(count, E[:, 1], 1)
        W = total / count[:, None]
    for g in list(body.vertex_groups): body.vertex_groups.remove(g)
    groups = [body.vertex_groups.new(name=b) for b in names]
    for i in range(n):
        for j in np.argsort(W[i])[-4:]:
            if W[i, j] > .02: groups[j].add([i], float(W[i, j]), 'REPLACE')

def gait(rig, base, kind, L):
    """Four legs, one after the other when walking, crosswise pairs when running."""
    walk = kind == 'walk'
    seconds, duty, stride, lift = (1.5, .72, .14, .030) if walk else (.75, .48, .20, .045)
    after = {'thigh.L': 0, 'upperarm.L': .25, 'thigh.R': .5, 'upperarm.R': .75} if walk else {'thigh.L': 0, 'upperarm.R': 0, 'thigh.R': .5, 'upperarm.L': .5}
    N = round(seconds * FPS); out = []; s = rig.spec
    for i in range(N + 1):
        t = i / N; w = tau * t; legs = {}
        for a, k, f in s['legs']:
            p = (t + after[a]) % 1; ankle = base[f].translation
            if p < duty: y, z, tip = -.5 + p / duty, 0, 0
            else: q = (p - duty) / (1 - duty); y, z, tip = .5 - smooth(q), sin(pi * q), sin(pi * q)
            legs[a] = (ankle + Vector((0, y * stride * L, z * lift * L)), rotation((1, 0, 0), 22 * tip))
        turns = {}
        for j, b in enumerate(s['tail']): turns[b] = rotation((0, 0, 1), (3 if walk else 5) * sin(w - j * .6)) @ rotation((1, 0, 0), 2 * sin(2 * w - j * .5))
        for b in s['neck']: turns[b] = rotation((1, 0, 0), (2.5 if walk else 6) * sin(2 * w + .5))
        turns[s['head']] = rotation((1, 0, 0), (2 if walk else 8) * sin(2 * w + 1.6) + (0 if walk else 10))
        for b in s['body']: turns[b] = rotation((0, 1, 0), 2.0 * sin(w)) @ rotation((1, 0, 0), (.6 if walk else 3) * sin(2 * w))
        bob = L * ((.006 if walk else .016) * sin(2 * w) - (.006 if walk else .014))
        M, _ = rig.pose(base, turns, shift=(0, 0, bob), legs=legs)
        out.append(M)
    return out

# ------------------------------------------------------------------ one mesh, one skeleton, clips
def base_colour_layer(m):
    """The layout the colour picture is drawn on."""
    b = next(x for x in m.node_tree.nodes if x.type == 'BSDF_PRINCIPLED'); s = b.inputs['Base Color']
    seen = [s.links[0].from_node] if s.is_linked else []
    while seen:
        x = seen.pop()
        if x.type == 'UVMAP' and x.uv_map: return x.uv_map
        seen += [l.from_node for i in x.inputs for l in i.links]
    return None

def one_mesh(name, meshes, N, budget):
    dg = bpy.context.evaluated_depsgraph_get(); sc = bpy.context.scene; new = []
    for o in meshes:
        m = bpy.data.meshes.new_from_object(o.evaluated_get(dg), preserve_all_data_layers=True, depsgraph=dg)
        T = N @ o.matrix_world; m.transform(T)
        if T.determinant() < 0: m.flip_normals()
        c = bpy.data.objects.new(o.name + ' c', m); sc.collection.objects.link(c)
        layer = base_colour_layer(m.materials[0]) if m.materials else None
        keep = m.uv_layers.get(layer) if layer else None
        keep = (keep or m.uv_layers[0]).name
        for u in [u.name for u in m.uv_layers if u.name != keep]: m.uv_layers.remove(m.uv_layers[u])
        m.uv_layers[keep].name = 'UVMap'
        new.append(c)
    total = sum(tris(o) for o in new); big = max(new, key=tris)
    print('TRIS start', total)
    V = np.array([v.co for o in new for v in o.data.vertices]); size = float(np.ptp(V, axis=0).max())
    for o in new:       # seams are welded first: thinning a mesh that is cut along them tears it
        bm = bmesh.new(); bm.from_mesh(o.data)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=size * 2e-4)
        bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
        bm.to_mesh(o.data); bm.free()
    bpy.context.view_layer.update()
    for o in new:       # little balls such as eyes need few triangles; the rest of the budget is for the skin
        if max(o.dimensions) < size * .08 and tris(o) > 160:
            d = o.modifiers.new('d', 'DECIMATE'); d.ratio = 160 / tris(o); only(o); bpy.ops.object.modifier_apply(modifier='d')
    for o in sc.collection.all_objects: o.select_set(False)
    for o in new: o.select_set(True)
    bpy.context.view_layer.objects.active = big
    if len(new) > 1: bpy.ops.object.join()
    body = bpy.context.view_layer.objects.active; body.name = name; me = body.data; only(body)
    if me.has_custom_normals: bpy.ops.mesh.customdata_custom_splitnormals_clear()
    bound = [v for v in me.vertices if sum(g.weight for g in v.groups) > .001]
    tree = KDTree(len(bound))
    for i, v in enumerate(bound): tree.insert(v.co, i)
    tree.balance()
    for v in (me.vertices if bound else []):       # a part that hung on a bone without weights (an eye) moves with what is next to it
        if sum(g.weight for g in v.groups) <= .001:
            for g in [(g.group, g.weight) for g in bound[tree.find(v.co)[1]].groups]: body.vertex_groups[g[0]].add([v.index], g[1], 'REPLACE')
    if tris(body) > budget:
        d = body.modifiers.new('d', 'DECIMATE'); d.ratio = budget / tris(body); d.use_collapse_triangulate = True; bpy.ops.object.modifier_apply(modifier='d')
    bm = bmesh.new(); bm.from_mesh(me)      # close the slits where two parts of the source did not quite meet
    bmesh.ops.remove_doubles(bm, verts=list({v for e in bm.edges if e.is_boundary for v in e.verts}), dist=size * 4e-3)
    bmesh.ops.holes_fill(bm, edges=[e for e in bm.edges if e.is_boundary], sides=12)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
    print('OPEN', sum(1 for e in bm.edges if e.is_boundary), 'edges')
    bm.to_mesh(me); bm.free()
    only(body); bpy.ops.object.shade_smooth()
    print('TRIS end', tris(body))
    return body

def make_skeleton(name, src_arm, R0, weighted):
    """A new skeleton at the wanted size, without the end bones that move nothing."""
    bones = [b.name for b in src_arm.data.bones]; parent = {b.name: (b.parent.name if b.parent else None) for b in src_arm.data.bones}
    keep = set()
    for b in weighted:
        while b and b not in keep: keep.add(b); b = parent[b]
    order = []
    def walk(b):
        if b.name in keep: order.append(b.name); [walk(c) for c in b.children]
    [walk(b) for b in src_arm.data.bones if not b.parent]
    ad = bpy.data.armatures.new(name + ' skeleton'); arm = bpy.data.objects.new(name + ' skeleton', ad); bpy.context.scene.collection.objects.link(arm); only(arm)
    bpy.ops.object.mode_set(mode='EDIT')
    for b in order:
        e = ad.edit_bones.new(b); l, q, s = R0[b].decompose(); kids = [R0[c].translation for c in order if parent[c] == b]
        ln = max((kids[0] - l).length if kids else .012, .006); e.head = (0, 0, 0); e.tail = (0, ln, 0); e.matrix = Matrix.LocRotScale(l, q, None)
    for b in order:
        if parent[b]: ad.edit_bones[b].parent = ad.edit_bones[parent[b]]
    bpy.ops.object.mode_set(mode='OBJECT')
    print('BONES', len(bones), '->', len(order))
    return arm, order, {b: parent[b] for b in order}

def add_clips(arm, order, parent, R0, clips, loop):
    """clips: {name: [ {bone: matrix in the animal's space} ]}"""
    R1 = {b: arm.data.bones[b].matrix_local.copy() for b in order}
    fix = {b: R0[b].inverted() @ R1[b] for b in order}
    ad = arm.animation_data_create()
    for name, frames in clips.items():
        B = []
        for f in frames:
            M = {b: f[b] @ fix[b] for b in order}
            B.append({b: ((M[parent[b]] @ R1[parent[b]].inverted() @ R1[b]) if parent[b] else R1[b]).inverted() @ M[b] for b in order})
        act = bpy.data.actions.new(f'{arm.name} {name}'); act.use_fake_user = True
        slot = act.slots.new(id_type='OBJECT', name=arm.name); bag = act.layers.new('l').strips.new(type='KEYFRAME').channelbag(slot, ensure=True)
        for b in order:
            loc = np.array([f[b].to_translation() for f in B]); sca = np.array([f[b].to_scale() for f in B]); q = [f[b].to_quaternion() for f in B]
            for i in range(1, len(q)):
                if q[i].dot(q[i - 1]) < 0: q[i].negate()
            q = np.array(q)
            if name in loop:        # what is left between the last and first pose is spread over the round
                t = np.linspace(0, 1, len(q))[:, None]; end = -q[0] if q[-1] @ q[0] < 0 else q[0]
                loc = loc - (loc[-1] - loc[0]) * t; sca = sca - (sca[-1] - sca[0]) * t; q = q + (end - q[-1]) * t
            q = q / np.linalg.norm(q, axis=1)[:, None]
            for path, v in (('location', loc), ('rotation_quaternion', q), ('scale', sca)):
                for i in range(v.shape[1]):
                    fc = bag.fcurves.new(f'pose.bones["{bpy.utils.escape_identifier(b)}"].{path}', index=i); fc.keyframe_points.add(len(v))
                    fc.keyframe_points.foreach_set('co', np.stack([np.arange(len(v)), v[:, i]], 1).astype('f').ravel()); fc.keyframe_points.foreach_set('interpolation', [1] * len(v)); fc.update()
        tr = ad.nla_tracks.new(); tr.name = name; st = tr.strips.new(name, 0, act); st.action_slot = slot; tr.mute = True
        print('CLIP', name, round((len(frames) - 1) / FPS, 2), 's')

def export(name, body, arm):
    for o in bpy.context.scene.collection.all_objects: o.select_set(False)
    body.parent = arm; (body.modifiers.get('skeleton') or body.modifiers.new('skeleton', 'ARMATURE')).object = arm
    only(body); bpy.ops.object.vertex_group_limit_total(limit=4); bpy.ops.object.vertex_group_normalize_all(lock_active=False)
    arm.select_set(True)
    os.makedirs(f'{HERE}/ready', exist_ok=True); path = f'{HERE}/ready/{name}.glb'
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', use_selection=True, use_active_scene=True, export_yup=True, export_tangents=True,
        export_animations=True, export_animation_mode='NLA_TRACKS', export_force_sampling=True, export_optimize_animation_size=True,
        export_image_format='AUTO', export_def_bones=False, export_rest_position_armature=True, export_extras=False)
    print('DONE', name, round(os.path.getsize(path) / 1e6, 2), 'MB')
    return path

# ------------------------------------------------------------------ young ones
# size: overall. parts: a bone, and how much larger or smaller it and all that hangs on it become.
BABIES = {
    'triceratops_baby': dict(of='triceratops', size=.45, parts={'head': 1.35, 'tail1': .85}, short_horns=True),
    'stegosaurus_baby': dict(of='stegosaurus', size=.45, parts={'Neck1': .85, 'Head_09': 1.6, 'TailBase': .85}),
    'argentinosaurus_baby': dict(of='argentinosaurus', size=.40, parts={'Bone.001_02': .70, 'Bone.013_013': 1.75, 'Bone.012_029': .80}),
    'pachy_baby': dict(of='pachy', size=.48, parts={'Head_09': 1.35, 'Tail1': .85}),
}

def shorten_horns(body):
    """A young triceratops has stubs over its eyes and a low frill."""
    for v in body.data.vertices:
        x, y, z = v.co
        if y < -.185 and z > .150: v.co.y = -.185 + (y + .185) * .3; v.co.z = .150 + (z - .150) * .7
        elif -.175 < y < -.09 and z > .205: v.co.z = .205 + (z - .205) * .45

def young(name, body, arm):
    """The same animal at another age: every movement is kept, the proportions are not."""
    B = BABIES[name]; bones = arm.data.bones
    order = []
    def walk(b): order.append(b.name); [walk(c) for c in b.children]
    [walk(b) for b in bones if not b.parent]
    parent = {b: (bones[b].parent.name if bones[b].parent else None) for b in order}
    named = lambda b, n: b == n or b.split('_')[0] == n
    missing = [n for n in B['parts'] if not any(named(b, n) for b in order)]
    assert not missing, f'no bones {missing}'
    k = {}
    for b in order:
        found = next((v for n, v in B['parts'].items() if named(b, n)), 1)
        k[b] = (k[parent[b]] if parent[b] else B['size']) * found
    sc = bpy.context.scene; ad = arm.animation_data; clips = {}
    for t in ad.nla_tracks:
        st = t.strips[0]; ad.action = st.action; ad.action_slot = st.action_slot; a, z = st.action.frame_range; out = []
        for i in range(round(z - a) + 1): frame(a + i); out.append({b: arm.pose.bones[b].matrix.copy() for b in order})
        clips[t.name] = out
    R = {b: bones[b].matrix_local.copy() for b in order}
    def resize(M):
        """The same turns, with the distances between joints changed."""
        W = {}
        for b in order:
            p = parent[b]
            if p:
                local = M[p].inverted() @ M[b]; local.translation = local.translation * k[p]
                W[b] = W[p] @ local
            else:
                W[b] = M[b].copy(); W[b].translation = M[b].translation * k[b]
        return W
    R1 = resize(R)
    if B.get('short_horns'): shorten_horns(body)
    groups = [g.name for g in body.vertex_groups]
    for v in body.data.vertices:
        total = sum(g.weight for g in v.groups if groups[g.group] in R)
        v.co = sum(((R1[b].translation + k[b] * (v.co - R[b].translation)) * (g.weight / total) for g in v.groups if (b := groups[g.group]) in R), Vector())
    clips = {n: [resize(f) for f in frames] for n, frames in clips.items()}
    ad.action = None
    for pb in arm.pose.bones: pb.matrix_basis = Matrix()
    old = arm; arm, order, parent = make_skeleton(name, old, R1, set(order))
    body.modifiers.clear(); body.parent = None; bpy.data.objects.remove(old)
    # feet on the ground again, as it stands and not as the file was built
    first = clips['idle' if 'idle' in clips else next(iter(clips))][0]
    W = weights_of(body, order)
    low = float(skinned(np.array([v.co for v in body.data.vertices]), W, [first[b] @ R1[b].inverted() for b in order])[:, 2].min())
    body.data.transform(Matrix.Translation((0, 0, -low)))
    R1 = {b: Matrix.Translation((0, 0, -low)) @ m for b, m in R1.items()}
    clips = {n: [{b: Matrix.Translation((0, 0, -low)) @ m for b, m in f.items()} for f in frames] for n, frames in clips.items()}
    only(arm); bpy.ops.object.mode_set(mode='EDIT')
    for e in arm.data.edit_bones: e.translate(Vector((0, 0, -low)))
    bpy.ops.object.mode_set(mode='OBJECT')
    add_clips(arm, order, parent, R1, clips, LOOPS)
    body.name = name
    export(name, body, arm)
    return body, arm

# ------------------------------------------------------------------ the one that did not get away
def weights_of(body, order):
    """How much each bone moves each point, adding up to 1."""
    groups = [g.name for g in body.vertex_groups]; at = {b: i for i, b in enumerate(order)}
    W = np.zeros((len(body.data.vertices), len(order)))
    for v in body.data.vertices:
        for g in v.groups:
            if groups[g.group] in at: W[v.index, at[groups[g.group]]] = g.weight
    return W / np.maximum(W.sum(1, keepdims=True), 1e-9)

def skinned(V, W, D):
    """Where the points go when each bone does what D says."""
    return np.einsum('vb,bij,vj->vi', W, np.array(D)[:, :3, :], np.c_[V, np.ones(len(V))], optimize=True)

def settle(V, W, faces, order, parent, heads, D, joints, floor, passes=120):
    """Lets what is dead weight sag: each joint in turn gives a little to gravity, until it lies on the
    ground or on the animal itself. Nothing is let through either. joints: {bone: (most degrees, size)}."""
    below = {b: [i for i, c in enumerate(order) if c == b] for b in order}
    for c in reversed(order):
        if parent[c]: below[parent[c]] += below[c]
    faces = np.array(faces)
    def move(b, turn):
        out = dict(D)
        for i in below[b]: out[order[i]] = turn @ D[order[i]]
        return out
    given = {b: 0.0 for b in joints}; folded = {}
    P = skinned(V, W, [D[b] for b in order])
    for _ in range(passes):
        moved = False
        for b, (most, size) in joints.items():
            if given[b] >= most: continue
            m = W[:, below[b]].sum(1); mine = m > .5
            if not mine.any(): continue
            joint = np.array(D[b] @ heads[b]); far = np.linalg.norm(P - joint, axis=1)
            free = mine & (far > size)
            if free.sum() < 3: continue
            r = Vector(P[mine].mean(0) - joint); axis = r.cross(Vector((0, 0, -1)))
            if axis.length < .04 * r.length: continue          # it hangs straight down already
            rest = (m < .2); keep = faces[rest[faces].all(1)]
            keep = keep[np.linalg.norm(P[keep].mean(1) - joint, axis=1) > size]
            tree = BVHTree.FromPolygons([tuple(x) for x in P], [tuple(int(i) for i in f) for f in keep])
            part = np.nonzero(m > .02)[0]
            if b not in folded:     # skin that already lay against skin, as in an armpit, stops nothing
                folded[b] = {i for i in np.nonzero(free)[0] if tree.find_nearest(Vector(P[i]), .006)[0] is not None}
            test = np.array([i for i in np.nonzero(free)[0] if i not in folded[b]])
            if len(test) < 3: continue
            for step in (3.0, 1.0):
                new = move(b, about(Vector(joint), Matrix.Rotation(radians(step), 4, axis.normalized())))
                Q = P.copy(); Q[part] = skinned(V[part], W[part], [new[c] for c in order])
                if (Q[test, 2] < np.minimum(floor, P[test, 2]) - 1e-5).any(): continue
                hit = False
                for i in test:
                    way = Vector(Q[i] - P[i]); length = way.length
                    if length > 1e-6 and tree.ray_cast(Vector(P[i]), way / length, length + .0015)[0] is not None: hit = True; break
                if hit: continue
                D = new; P = Q; given[b] += step; moved = True
                break
        if not moved: break
    return D, P, given

def atlas(body, name):
    """The hide, the flesh and the bone on one surface and one set of pictures, so that the engine takes it
    for one solid thing."""
    sc = bpy.context.scene; me = body.data; only(body)
    me.uv_layers.new(name='Atlas'); me.uv_layers.active = me.uv_layers['Atlas']
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=radians(70), island_margin=.006, area_weight=.3)
    bpy.ops.object.mode_set(mode='OBJECT')
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
    sc.render.bake.margin = 6; sc.render.bake.use_selected_to_active = False; sc.render.bake.use_clear = True
    feeds = []
    for m in me.materials:
        nt, lk = m.node_tree.nodes, m.node_tree.links
        b = next(x for x in nt if x.type == 'BSDF_PRINCIPLED'); out = next(x for x in nt if x.type == 'OUTPUT_MATERIAL')
        for x in list(nt):
            if x.type == 'TEX_IMAGE' and not x.inputs[0].is_linked: u = nt.new('ShaderNodeUVMap'); u.uv_map = 'UVMap'; lk.new(u.outputs[0], x.inputs[0])
            elif x.type == 'NORMAL_MAP': x.uv_map = 'UVMap'
        s = b.inputs['Base Color']
        if s.is_linked: col = s.links[0].from_socket
        else: v = nt.new('ShaderNodeRGB'); v.outputs[0].default_value = s.default_value; col = v.outputs[0]
        paint = nt.new('ShaderNodeAttribute'); paint.attribute_name = 'Col'
        mix = nt.new('ShaderNodeVectorMath'); mix.operation = 'MULTIPLY'; lk.new(col, mix.inputs[0]); lk.new(paint.outputs['Color'], mix.inputs[1])
        rough = nt.new('ShaderNodeValue'); rough.outputs[0].default_value = b.inputs['Roughness'].default_value
        feeds.append((m, b, out, {'colour': mix.outputs[0], 'rough': rough.outputs[0]}))
    def bake(kind, size):
        img = bpy.data.images.new(f'{name} bake {kind}', size, size, alpha=False, float_buffer=True, is_data=True)
        for m, b, out, feed in feeds:
            nt, lk = m.node_tree.nodes, m.node_tree.links
            if kind == 'normal': lk.new(b.outputs[0], out.inputs['Surface'])
            else: e = nt.new('ShaderNodeEmission'); lk.new(feed[kind], e.inputs[0]); lk.new(e.outputs[0], out.inputs['Surface'])
            t = nt.new('ShaderNodeTexImage'); t.image = img; nt.active = t
        only(body); me.uv_layers.active = me.uv_layers['Atlas']
        sc.cycles.samples = 12 if kind == 'normal' else 4
        bpy.ops.object.bake(type='NORMAL' if kind == 'normal' else 'EMIT')
        a = np.empty(size * size * 4, 'f'); img.pixels.foreach_get(a); bpy.data.images.remove(img)
        return a.reshape(size, size, 4)
    tmp = tempfile.mkdtemp()
    def save(kind, a, is_colour):
        size = a.shape[0]; px = a.copy(); px[:, :, 3] = 1
        if is_colour: px[:, :, :3] = srgb(px[:, :, :3])
        img = bpy.data.images.new('t', size, size, alpha=False); img.colorspace_settings.name = 'sRGB' if is_colour else 'Non-Color'; img.pixels.foreach_set(px.astype('f').ravel())
        path = f'{tmp}/{name}_{kind}.jpg'; img.filepath_raw = path; img.file_format = 'JPEG'; img.save(quality=90); bpy.data.images.remove(img)
        im = bpy.data.images.load(path); im.name = f'{name}_{kind}'; im.colorspace_settings.name = 'sRGB' if is_colour else 'Non-Color'; im.pack(); return im
    colour = save('colour', bake('colour', TEX), True)
    normal = save('normal', bake('normal', TEX // 2), False)
    rough = save('rough', bake('rough', TEX // 4), False)
    for u in [u.name for u in me.uv_layers if u.name != 'Atlas']: me.uv_layers.remove(me.uv_layers[u])
    me.uv_layers['Atlas'].name = 'UVMap'
    for a in [a.name for a in me.color_attributes]: me.color_attributes.remove(me.color_attributes[a])
    m = material(name, colour, normal); nt = m.node_tree
    t = nt.nodes.new('ShaderNodeTexImage'); t.image = rough; sep = nt.nodes.new('ShaderNodeSeparateColor')
    nt.links.new(t.outputs[0], sep.inputs[0]); nt.links.new(sep.outputs['Green'], next(x for x in nt.nodes if x.type == 'BSDF_PRINCIPLED').inputs['Roughness'])
    me.materials.clear(); me.materials.append(m)
    for p in me.polygons: p.material_index = 0

def surface(name, image, rough):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt, lk = m.node_tree.nodes, m.node_tree.links
    b = next(x for x in nt if x.type == 'BSDF_PRINCIPLED'); b.inputs['Roughness'].default_value = rough
    if image:
        img = bpy.data.images.load(f'{HERE}/skin/{image}', check_existing=True); img.pack()
        t = nt.new('ShaderNodeTexImage'); t.image = img; lk.new(t.outputs['Color'], b.inputs['Base Color'])
    return m, b

def mesh_object(name, verts, faces, uvs, material):
    me = bpy.data.meshes.new(name); me.from_pydata(verts, [], faces); me.update()
    uv = me.uv_layers.new(name='UVMap')
    for p in me.polygons:
        p.use_smooth = True
        for li in p.loop_indices: uv.data[li].uv = uvs[me.loops[li].vertex_index]
    me.materials.append(material); o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def export_still(name, o):
    for x in bpy.context.scene.collection.all_objects: x.select_set(False)
    o.select_set(True); bpy.context.view_layer.objects.active = o
    path = f'{HERE}/ready/{name}.glb'
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', use_selection=True, use_active_scene=True, export_yup=True, export_tangents=True,
        export_animations=False, export_image_format='AUTO', export_extras=False)
    print('DONE', name, round(os.path.getsize(path) / 1e6, 2), 'MB', tris(o), 'triangles')

def carcass():
    """A triceratops on its side, opened along one flank, on the blood it lost."""
    body, arm = build('triceratops')
    bones = arm.data.bones; order = []
    def walk(b): order.append(b.name); [walk(c) for c in b.children]
    [walk(b) for b in bones if not b.parent]
    parent = {b: (bones[b].parent.name if bones[b].parent else None) for b in order}
    R = {b: bones[b].matrix_local.copy() for b in order}
    heads = {b: R[b].translation.copy() for b in order}
    for pb in arm.pose.bones: pb.matrix_basis = Matrix()
    arm.animation_data_clear()
    body.modifiers.clear(); body.parent = None; bpy.data.objects.remove(arm)
    me = body.data; body.name = 'carcass'
    # ---- the wound, in the upper flank
    middle = Vector((.085, .012, .165)); radii = Vector((.075, .062, .058))
    far = lambda co: Vector(((co.x - middle.x) / radii.x, (co.y - middle.y) / radii.y, (co.z - middle.z) / radii.z)).length
    bm = bmesh.new(); bm.from_mesh(me)
    near = [f for f in bm.faces if far(f.calc_center_median()) < 1.35]
    bmesh.ops.subdivide_edges(bm, edges=list({e for f in near for e in f.edges}), cuts=1, use_grid_fill=True)
    bmesh.ops.triangulate(bm, faces=bm.faces[:]); bm.normal_update()
    ragged = lambda co: 1 + .22 * sin(co.y * 260) * sin(co.z * 210) + .1 * sin(co.y * 510 + co.z * 430)
    wound = [f for f in bm.faces if far(f.calc_center_median()) < ragged(f.calc_center_median()) and f.normal.x > .15]
    hide = BVHTree.FromBMesh(bm)         # where the skin was
    moved = {}
    for f in wound:
        for v in f.verts:
            if v not in moved: moved[v] = v.co.copy()
    rim = {v for v in moved if any(g not in wound for g in v.link_faces)}
    for v, was in moved.items():
        if v not in rim: v.co.x -= .030 * max(0, 1 - far(was) ** 2) + .004
    uv = bm.loops.layers.uv.active
    for f in wound:
        f.material_index = 1
        for l in f.loops: l[uv].uv = (l.vert.co.y / .11, l.vert.co.z / .11)
    bm.to_mesh(me); bm.free()
    flesh, _ = surface('flesh', 'flesh.jpg', .36); me.materials.append(flesh)
    mouth = Vector((0, -.245, .095))
    paint = me.color_attributes.new('Col', 'FLOAT_COLOR', 'POINT')
    for v in me.vertices:
        d = min(far(v.co) - 1, (v.co - mouth).length / .035 - 1)
        w = max(0, 1 - max(d, 0) / .55) * (.75 + .25 * sin(v.co.y * 340 + v.co.z * 290))
        paint.data[v.index].color = (1 - .45 * w, 1 - .88 * w, 1 - .9 * w, 1)
    for p in me.polygons:
        if p.material_index == 1:
            for i in p.vertices: paint.data[i].color = (1, 1, 1, 1)
    # ---- ribs: under the skin, and bare where it is gone
    bone, b = surface('bone', None, .5); b.inputs['Base Color'].default_value = (.30, .21, .12, 1)
    groups = [g.name for g in body.vertex_groups]
    limb = {i for i, g in enumerate(groups) if g.split('.')[0] in ('upperarm', 'forearm', 'hand', 'thigh', 'shin', 'foot')}
    near_of = KDTree(len(me.vertices))       # ribs move with the trunk, never with a leg that happens to be near
    for v in me.vertices:
        if sum(g.weight for g in v.groups if g.group in limb) < .1: near_of.insert(v.co, v.index)
    near_of.balance()
    ribs = []
    for n, y in enumerate((-.026, -.004, .019, .042)):
        path = []
        for i in range(17):
            z = middle.z + radii.z * (1.1 - 2.2 * i / 16); yy = y + .012 * sin(pi * i / 16)
            hit = hide.ray_cast(Vector((.3, yy, z)), Vector((-1, 0, 0)))
            if hit[0] and far(hit[0]) < 1.6 and hit[1].x > .25: path.append(Vector((hit[0].x - .008, yy, z)))
        if len(path) < 3: continue
        verts, faces, uvs = [], [], []
        for i, p in enumerate(path):
            along = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized(); side = along.orthogonal().normalized(); up = along.cross(side)
            r = .0034 * (.6 + .4 * sin(pi * (i + .5) / len(path)))
            for j in range(6): verts.append(p + (side * cos(tau * j / 6) + up * sin(tau * j / 6)) * r); uvs.append((j / 6, i / 16))
        for i in range(len(path) - 1):
            for j in range(6):
                a, c = i * 6 + j, i * 6 + (j + 1) % 6; faces.append((a, c, c + 6, a + 6))
        rib = mesh_object(f'rib{n}', verts, faces, uvs, bone)
        gs = [rib.vertex_groups.new(name=g) for g in groups]
        for v in rib.data.vertices:
            for g in me.vertices[near_of.find(v.co)[1]].groups: gs[g.group].add([v.index], g.weight, 'REPLACE')
        col = rib.data.color_attributes.new('Col', 'FLOAT_COLOR', 'POINT')
        for d in col.data: d.color = (1, 1, 1, 1)
        ribs.append(rib)
    for o in bpy.context.scene.collection.all_objects: o.select_set(False)
    for o in [body] + ribs: o.select_set(True)
    bpy.context.view_layer.objects.active = body; bpy.ops.object.join(); me = body.data
    # ---- as it fell: on its side, the joints slack
    X, Z = (1, 0, 0), (0, 0, 1)
    slack = {'neck': rotation(X, 8), 'head': rotation(X, 6), 'jaw': rotation(X, 14), 'tail2': rotation(Z, -8), 'tail3': rotation(Z, -10), 'tail4': rotation(Z, -12), 'tail5': rotation(Z, -12),
             # elbows bend forward and knees back, as they do in life; the upper pair lies clear of the lower
             'upperarm.L': rotation(X, -30), 'forearm.L': rotation(X, -12), 'hand.L': rotation(X, 14), 'thigh.L': rotation(X, 30), 'shin.L': rotation(X, 16), 'foot.L': rotation(X, 12),
             'upperarm.R': rotation(X, 6), 'forearm.R': rotation(X, -18), 'thigh.R': rotation(X, -8), 'shin.R': rotation(X, 20)}
    D = {}
    for b in order:
        up = D[parent[b]] if parent[b] else Matrix()
        D[b] = up @ about(heads[b], slack[b]) if b in slack else up
    roll = Matrix.Rotation(radians(-86), 4, 'Y')
    D = {b: roll @ m for b, m in D.items()}
    V = np.array([v.co for v in me.vertices]); W = weights_of(body, order)
    P = skinned(V, W, [D[b] for b in order])
    trunk = W[:, [order.index(b) for b in ('pelvis', 'spine', 'chest')]].sum(1) > .6
    lift = Matrix.Translation((-float(np.median(P[:, 0])), -float(np.median(P[:, 1])), -.005 - float(P[trunk, 2].min())))
    D = {b: lift @ m for b, m in D.items()}
    floor = -.005
    legs = [f'{n}.{side}' for names in (['upperarm', 'forearm', 'hand'], ['thigh', 'shin', 'foot']) for side in 'LR' for n in names]
    joints = {'neck': (60, .055), 'head': (55, .05), 'tail1': (25, .035)}
    joints.update({f'tail{i}': (30, .022) for i in range(2, 6)})
    joints.update({f'{n}.{side}': size for side in 'LR' for n, size in (('upperarm', (95, .055)), ('forearm', (60, .032)), ('hand', (35, .016)),
                                                                      ('thigh', (95, .064)), ('shin', (60, .034)), ('foot', (35, .016)))})
    # what starts under the ground, mostly the legs it lies on, is eased up out of it
    for b, (_, size) in joints.items():
        i = order.index(b)
        below = {b}
        for c in order:
            if parent[c] in below: below.add(c)
        for _ in range(20):
            P = skinned(V, W, [D[c] for c in order]); joint = D[b] @ heads[b]
            mine = (W[:, i] > .5) & (np.linalg.norm(P - np.array(joint), axis=1) > size)
            if mine.sum() < 3 or P[mine, 2].min() >= floor: break
            r = Vector(P[mine].mean(0)) - joint; axis = r.cross(Vector((0, 0, 1)))
            turn = about(joint, Matrix.Rotation(radians(2), 4, axis.normalized()))
            D = {c: (turn @ m if c in below else m) for c, m in D.items()}
    faces = []
    me.calc_loop_triangles()
    faces = [tuple(t.vertices) for t in me.loop_triangles]
    D, P, given = settle(V, W, faces, order, parent, heads, D, joints, floor)
    for v, co in zip(me.vertices, P): v.co = co
    body.vertex_groups.clear(); me.update()
    lowest = {b: round(float(P[W[:, i] > .5, 2].min()), 4) for i, b in enumerate(order) if (W[:, i] > .5).any()}
    print('LOWEST', lowest); print('GIVEN', given)
    atlas(body, 'carcass')
    export_still('carcass', body)
    # ---- the pool, a model of its own, in the same place and the same turn
    under = lambda b: P[W[:, order.index(b)] > .25][:, :2].mean(0)
    pool = blood_pool([(under('spine') * .6 + under('chest') * .4, .21), (np.array((D['head'] @ mouth)[:2]), .085), (under('pelvis'), .12)])
    export_still('blood', pool)
    return body, pool

def blood_pool(spots):
    """Flat ground the shape of spilt blood: real edges rather than a see-through picture."""
    img = bpy.data.images.load(f'{HERE}/skin/blood.png', check_existing=True)
    w, h = img.size; a = np.empty(w * h * 4, 'f'); img.pixels.foreach_get(a); alpha = a.reshape(h, w, 4)[:, :, 3]
    ys, xs = np.nonzero(alpha > .5); cy, cx = ys.mean(), xs.mean()
    N = 96; edge = []
    for i in range(N):
        d = np.array((cos(tau * i / N), sin(tau * i / N)))
        reach = 0
        for r in range(0, int(w * .75), 3):
            x, y = int(cx + d[0] * r), int(cy + d[1] * r)
            if 0 <= x < w and 0 <= y < h and alpha[y, x] > .5: reach = r
        edge.append(reach)
    edge = np.array(edge, float); edge = np.minimum(edge, np.median(edge) * 1.15); edge = (np.roll(edge, 2) + np.roll(edge, 1) + 2 * edge + np.roll(edge, -1) + np.roll(edge, -2)) / 6; edge /= edge.max()
    rng = np.random.default_rng(7)
    verts, faces, uvs = [], [], []
    def disc(at, size, turn, z, outline):
        start = len(verts); n = len(outline)
        verts.append(Vector((at[0], at[1], z + .0012))); uvs.append((.5, .5))
        for ring, up in ((.55, .001), (.9, .0006), (1.0, -.0008)):
            for i, r in enumerate(outline):
                t = tau * i / n + turn; reach = size * r * ring
                verts.append(Vector((at[0] + reach * cos(t), at[1] + reach * sin(t), z + up)))
                uvs.append((.5 + .42 * r * ring * cos(tau * i / n), .5 + .42 * r * ring * sin(tau * i / n)))
        for i in range(n):
            j = (i + 1) % n
            faces.append((start, start + 1 + i, start + 1 + j))
            for k in (0, 1): faces.append((start + 1 + k * n + i, start + 1 + (k + 1) * n + i, start + 1 + (k + 1) * n + j, start + 1 + k * n + j))
    for s, (at, size) in enumerate(spots):
        disc(at, size, s * 2.1, .0016 + s * .0003, edge)
        for _ in range(int(size * 70)):
            t = rng.uniform(0, tau); d = size * rng.uniform(.85, 1.2)
            disc((at[0] + d * cos(t), at[1] + d * sin(t)), size * rng.uniform(.025, .07), t, .001, rng.uniform(.6, 1.0, 9))
    m, b = surface('blood', None, .22)
    pic = bpy.data.images.new('blood colour', 512, 512, alpha=False)
    px = a.reshape(h, w, 4).copy(); solid = px[:, :, 3] > .5
    px[~solid, :3] = np.median(px[solid, :3], axis=0)
    px[:, :, :3] *= .8; px[:, :, 3] = 1
    pic.pixels.foreach_set(px.ravel()); tmp = tempfile.mkdtemp(); pic.filepath_raw = f'{tmp}/blood.jpg'; pic.file_format = 'JPEG'; pic.save(quality=88); bpy.data.images.remove(pic)
    pic = bpy.data.images.load(f'{tmp}/blood.jpg'); pic.pack()
    nt = m.node_tree; t = nt.nodes.new('ShaderNodeTexImage'); t.image = pic; nt.links.new(t.outputs['Color'], b.inputs['Base Color'])
    return mesh_object('blood', verts, faces, uvs, m)

LOOPS = ('idle', 'walk', 'run', 'eat', 'drink', 'roar', 'fly', 'glide', 'call')

def build(name):
    if name == 'carcass': work_scene('carcass'); return carcass()
    if name in BABIES: return young(name, *build(BABIES[name]['of']))
    C = CFG[name]
    work_scene(name)
    src = Source(name, C); arm0 = src.arm
    # size and place, from the measured pose
    axis, length, clip = C['size']
    f0, _ = src.start(clip); frame(f0); P = points(src.meshes); k = length / np.ptp(P[:, 'xyz'.index(axis)])
    f0, _ = src.start(C.get('ref')); frame(f0); P = points(src.meshes); lo, hi = P.min(0), P.max(0)
    feet = P[P[:, 2] < lo[2] + .06 * (hi[2] - lo[2])]; q = (feet.min(0) + feet.max(0)) / 2; q[0] = 0; q[2] = lo[2]
    N = Matrix.Scale(k, 4) @ Matrix.Translation(Vector((-float(q[0]), -float(q[1]), -float(q[2]))))
    if C.get('bones'): return build_unrigged(name, C, src, N, length)
    bones = [b.name for b in arm0.data.bones]
    def posed(): W = arm0.matrix_world; return {b: N @ W @ arm0.pose.bones[b].matrix for b in bones}
    raw = {}
    for new, old in C['clips'].items():
        a, b = src.start(old); n = max(1, round(b - a)); out = []
        for i in range(n + 1): frame(a + (b - a) * i / n); out.append(posed())
        root = lambda f: sum((f[x].translation for x in bones), Vector()) / len(bones)
        d = root(out[-1]) - root(out[0]); d.z = 0
        if d.length > length * .02: out = [{x: Matrix.Translation(-d * i / n) @ m for x, m in f.items()} for i, f in enumerate(out)]; print('TRAVEL removed', new, round(d.length, 3))
        if new in C.get('air', []):     # the engine places a flier by the middle of its body
            mid = sum((root(f) for f in out), Vector()) / len(out)
            out = [{x: Matrix.Translation(-mid) @ m for x, m in f.items()} for f in out]
        raw[new] = out
    # the mesh, in the file's rest pose or in the reference pose
    if C.get('rest') == 'ref':
        a, _ = src.start(C['ref']); frame(a); R0 = posed()
    else:
        arm0.animation_data.action = None; arm0.data.pose_position = 'REST'; frame(0)
        W = arm0.matrix_world; R0 = {b: N @ W @ arm0.data.bones[b].matrix_local for b in bones}
    body = one_mesh(name, src.meshes, N, C['tris'])
    weighted = set()
    groups = [g.name for g in body.vertex_groups]
    for v in body.data.vertices:
        for g in v.groups:
            if g.weight > .001 and groups[g.group] in R0: weighted.add(groups[g.group])
    if C.get('rig'):
        r = C['rig']; weighted |= {b for l in r['legs'] for b in l} | set(r['neck']) | set(r['tail']) | {r['head']}
        if r['jaw']: weighted.add(r['jaw'])
    bake_skin(body, name, C.get('skin', 'scales'), length * C.get('grain', .34))
    arm, order, parent = make_skeleton(name, arm0, R0, weighted)
    for o in list(bpy.context.scene.collection.all_objects):
        if o not in (body, arm): bpy.data.objects.remove(o)
    for a in src.new_actions: bpy.data.actions.remove(a)
    clips = dict(raw)
    if C.get('make'):
        r = C['rig']; rig = Rig(arm, r, head_front(body, r, arm))
        # poses are turned where the source put the bones; the mesh was built at R0
        idle = raw.get('idle') or [raw['walk'][0]] * 49
        idle = [{b: f[b] for b in order} for f in idle]
        point, on = rig.probe; rig.probe = (idle[0][on] @ R0[on].inverted() @ point, on)     # where it is when idle
        for kind in C['make']: clips[kind] = made(rig, kind, idle, C['reach'], length)
    add_clips(arm, order, parent, R0, clips, LOOPS)
    export(name, body, arm)
    return body, arm

def build_unrigged(name, C, src, N, length):
    body = one_mesh(name, src.meshes, N, C['tris'])
    bake_skin(body, name, C.get('skin', 'scales'), length * C.get('grain', .34))
    for o in list(bpy.context.scene.collection.all_objects):
        if o != body: bpy.data.objects.remove(o)
    bones = globals()[C['bones']]
    own_weights(body, bones, trike_allowed)
    arm, order, parent = own_skeleton(name, bones)
    R0 = {b: arm.data.bones[b].matrix_local.copy() for b in order}
    rig = Rig(arm, C['rig'], head_front(body, C['rig'], arm))
    idle = [R0] * 49
    clips = {kind: made(rig, kind, idle, C['reach'], length) for kind in C['make']}
    for kind in C['gaits']: clips[kind] = gait(rig, R0, kind, length)
    add_clips(arm, order, parent, R0, clips, LOOPS)
    export(name, body, arm)
    return body, arm

def head_front(body, spec, arm):
    """The front-most point of the head or jaw, and the bone it hangs on."""
    mine = {spec['head']}
    def under(b): mine.add(b.name); [under(c) for c in b.children]
    under(arm.data.bones[spec['head']])
    groups = [g.name for g in body.vertex_groups]; best = None
    for v in body.data.vertices:
        g = max(v.groups, key=lambda g: g.weight, default=None)
        if g and groups[g.group] in mine and (best is None or v.co.y < best[0].y): best = (v.co.copy(), groups[g.group])
    assert best, 'no vertex on the head'
    return best

if '--' in sys.argv:
    for n in sys.argv[sys.argv.index('--') + 1:]:
        bpy.ops.wm.read_factory_settings(use_empty=True); build(n)
