"""Bring one found animal to the shared look: one skeleton, one skin, terrarium colours, right size and facing.
D:/blender/blender.exe --background --factory-startup --python make_ready.py -- ant
Reads found/<animal>/<animal>.glb (never changed), writes found/ready/<animal>.glb and .blend"""
import bpy, sys, os, math, tempfile, numpy as np
from mathutils import Matrix, Vector
HERE = os.path.dirname(os.path.abspath(__file__))
NAME = sys.argv[sys.argv.index('--') + 1]
SIZE = 2048
# turn: degrees about Z so that it faces -Y. size: (axis or 'max', length in units). mid: target middle brightness.
C = {
 'ant': dict(turn=0, size=('y', .126), tris=22000, mid=.44, hi=.76, ref='idle', drop=['Material.001'], eyes=['Eye.001'], sat=.78, tint=(1.10, .96, .80),
    clips={'walk': 'Walk', 'idle': 'idle', 'grab': 'grab/heavy bite', 'bite': 'bite', 'dig': 'dig', 'eat': 'eat', 'drink': 'drink', 'jump': 'Jump'}, loop=['walk', 'idle', 'dig'], lift={'walk': .0061, 'carry': .0061, 'bite': .0059, 'jump': .0071, 'eat': .0019, 'drink': .0019},
    mix={'carry': ('Walk', 'grab/heavy bite', ('Head', 'zange', 'F', 'mund'))}),
 'spider': dict(turn=180, size=('max', .35), sub=1, mid=.52, hi=.84, ref='Wolf Spider Armature|Spider walking', sat=.70,
    clips={'walk': 'Wolf Spider Armature|Spider walking', 'walk_fast': 'Wolf Spider Armature|Spider walking fast', 'run': 'Wolf Spider Armature|Spider running', 'walk_back': 'Wolf Spider Armature|Spider walking backword'}, loop=['walk', 'walk_fast', 'run', 'walk_back']),
 'beetle': dict(turn=0, size=('y', .27), tris=60000, mid=.47, hi=.78, ref='01_Idle_Sensing', eyes=['Cotinis_Eye'], wings=['Cotinis_HindWing_Membrane'], sat=.80,
    clips={'idle': '01_Idle_Sensing', 'walk': '02_Walk_Tripod', 'run': '03_Run_Tripod', 'groom': '04_Groom_Antennae', 'eat': '05_Feed_Galea', 'takeoff': '06_TakeOff', 'fly': '07_Fly', 'land': '08_Land_WingFold'}, loop=['idle', 'walk', 'run', 'groom', 'eat', 'fly']),
 'worm': dict(turn=-90, size=('y', .25), sub=1, mid=.62, hi=.86, ref='stand', sat=.60, clips={'crawl': 'walk', 'idle': 'stand'}, loop=['crawl', 'idle'], inplace=['crawl']),
 'fly': dict(turn=0, size=('y', .12), mid=.40, hi=.78, drop=['Material_175', 'Material #175'], wings=['MultiMat_0d', 'MultiMat_0h'], sat=.37, eyegain=3.2, eyes_by_rough=.30),
 'shrimp': dict(turn=90, size=('y', .338), tris=48000, mid=.54, hi=.86, drop=['Material.001'], sat=.68, scan=True, origin='middle'),
}[NAME]
TMP = tempfile.mkdtemp()
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=f'{HERE}/{NAME}/{NAME}.glb')
sc = bpy.context.scene; FPS = sc.render.fps; vl = bpy.context.view_layer
def is_mat(m, names): return m and any(m.name.replace(' ', '_').startswith(n.replace(' ', '_')) for n in names)
hidden = {o.name for c in bpy.data.collections if 'not_exported' in c.name for o in c.objects}
arm = next((o for o in sc.objects if o.type == 'ARMATURE'), None)
meshes = [o for o in sc.objects if o.type == 'MESH' and o.name not in hidden]
for o in list(meshes):
    if o.data.materials and all(is_mat(m, C.get('drop', [])) for m in o.data.materials): meshes.remove(o)

# ---- clips: sample the deformation of every bone, whatever the file keyed
basis0 = {pb.name: pb.matrix_basis.copy() for pb in arm.pose.bones} if arm else {}
strips, holders = {}, []
for o in sc.objects:
    ad = o.animation_data
    if ad:
        holders.append(o)
        for t in ad.nla_tracks: strips.setdefault(t.name, []).append((o, t.strips[0].action, t.strips[0].action_slot))
        for t in ad.nla_tracks: t.mute = True
        ad.action = None
def start(clip):
    for o in holders: o.animation_data.action = None
    for pb in (arm.pose.bones if arm else []): pb.matrix_basis = basis0[pb.name]
    a0, a1 = 1e9, -1e9
    for o, a, s in strips[clip]:
        o.animation_data.action = a; o.animation_data.action_slot = s; a0 = min(a0, a.frame_range[0]); a1 = max(a1, a.frame_range[1])
    return a0, a1
def at(f): sc.frame_set(int(math.floor(f)), subframe=f - math.floor(f)); vl.update()
def points():
    dg = bpy.context.evaluated_depsgraph_get(); L = []
    for o in meshes:
        e = o.evaluated_get(dg); m = e.to_mesh(); a = np.empty(len(m.vertices) * 3, 'f'); m.vertices.foreach_get('co', a); w = np.array(e.matrix_world); L.append(a.reshape(-1, 3) @ w[:3, :3].T + w[:3, 3]); e.to_mesh_clear()
    return np.concatenate(L)
if arm: a0, a1 = start(C['ref']); at(a0)
else: vl.update()
P = points(); T = Matrix.Rotation(math.radians(C['turn']), 4, 'Z'); P = P @ np.array(T)[:3, :3].T
lo, hi = P.min(0), P.max(0); ext = hi - lo; k = C['size'][1] / (ext.max() if C['size'][0] == 'max' else ext['xyz'.index(C['size'][0])])
if C.get('origin') == 'middle': q = np.median(P, 0)
else:
    feet = P[P[:, 2] < lo[2] + .08 * ext[2]]; q = (feet.min(0) + feet.max(0)) / 2; q[2] = lo[2]
N = Matrix.Scale(k, 4) @ Matrix.Translation(Vector((-float(q[0]), -float(q[1]), -float(q[2])))) @ T
print('SIZE', (ext * k).round(4), 'factor', round(k, 5))
data = {}
if arm:
    bones = [b.name for b in arm.data.bones]; A = arm.matrix_world
    rest = {}
    def sample(clip):
        f0, f1 = start(clip); n = max(1, round(f1 - f0)); out = []
        for i in range(n + 1):
            at(f0 + (f1 - f0) * i / n); W = arm.matrix_world
            out.append({b: N @ W @ arm.pose.bones[b].matrix for b in bones})
        return out
    names = dict(C['clips']); raw = {}
    for new, old in names.items(): raw[new] = sample(old)
    for new, (body, head, parts) in C.get('mix', {}).items():
        a = sample(body); h = sample(head)[-1]
        data_mix = (a, h, parts); raw[new] = data_mix
    for o in holders: o.animation_data.action = None
    arm.data.pose_position = 'REST'; vl.update(); W0 = arm.matrix_world.copy()
    R0 = {b: N @ W0 @ arm.data.bones[b].matrix_local for b in bones}
    parent = {b.name: (b.parent.name if b.parent else None) for b in arm.data.bones}

# ---- one clean mesh in the rest pose
dg = bpy.context.evaluated_depsgraph_get(); new = []
for o in meshes:
    m = bpy.data.meshes.new_from_object(o.evaluated_get(dg), preserve_all_data_layers=True, depsgraph=dg); m.transform(N @ o.matrix_world)
    if (N @ o.matrix_world).determinant() < 0: m.flip_normals()
    c = bpy.data.objects.new(o.name + '_c', m); sc.collection.objects.link(c)
    if arm and not any(v.groups for v in m.vertices):   # a stiff part that hangs on one bone
        h = o
        while h and not (h.parent_type == 'BONE' and h.parent == arm): h = h.parent
        if not h: raise SystemExit(f'{o.name} belongs to no bone')
        c.vertex_groups.clear(); c.vertex_groups.new(name=h.parent_bone).add(range(len(m.vertices)), 1.0, 'REPLACE')
    if m.uv_layers: m.uv_layers[0].name = 'UVMap'
    else: m.uv_layers.new(name='UVMap')
    new.append(c)
def only(o):
    for x in sc.objects: x.select_set(False)
    o.select_set(True); vl.objects.active = o
for o in sc.objects: o.select_set(False)
for o in new: o.select_set(True)
vl.objects.active = new[0]
if len(new) > 1: bpy.ops.object.join()
body = vl.objects.active; body.name = NAME; me = body.data
bad = [i for i, m in enumerate(me.materials) if is_mat(m, C.get('drop', []))]
if bad:
    import bmesh
    b = bmesh.new(); b.from_mesh(me); bmesh.ops.delete(b, geom=[f for f in b.faces if f.material_index in bad], context='FACES'); b.to_mesh(me); b.free()
def tris(o): o.data.calc_loop_triangles(); return len(o.data.loop_triangles)
print('TRIS start', tris(body))
only(body)
if me.has_custom_normals: bpy.ops.mesh.customdata_custom_splitnormals_clear()
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.remove_doubles(threshold=C['size'][1] * 2e-5); bpy.ops.mesh.delete_loose(); bpy.ops.object.mode_set(mode='OBJECT')
high = None
if C.get('scan'): high = body.copy(); high.data = me.copy(); sc.collection.objects.link(high)
if C.get('sub'):
    s = body.modifiers.new('s', 'SUBSURF'); s.levels = C['sub']; s.uv_smooth = 'PRESERVE_BOUNDARIES'; bpy.ops.object.modifier_apply(modifier='s')
n = tris(body)
if C.get('tris') and n > C['tris']:
    s = body.modifiers.new('d', 'DECIMATE'); s.ratio = C['tris'] / n; s.use_collapse_triangulate = True; bpy.ops.object.modifier_apply(modifier='d')
bpy.ops.object.shade_smooth(); me = body.data
if high: only(high); bpy.ops.object.shade_smooth(); only(body)
print('TRIS end', tris(body))

# ---- a new layout for one skin; wings keep their own
wing = [i for i, m in enumerate(me.materials) if is_mat(m, C.get('wings', []))]
def uvs(name): a = np.empty(len(me.loops) * 2, 'f'); me.uv_layers[name].data.foreach_get('uv', a); return a.reshape(-1, 2)
UV0 = uvs('UVMap'); print('LAYERS', [u.name for u in me.uv_layers], UV0.min(0), UV0.max(0), UV0.std(0))
at_uv = me.uv_layers.new(name='Skin'); me.uv_layers.active = at_uv
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.object.mode_set(mode='OBJECT')
for p in me.polygons: p.select = p.material_index not in wing
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.uv.smart_project(angle_limit=math.radians(70), island_margin=.0025, area_weight=.3, scale_to_bounds=False); bpy.ops.object.mode_set(mode='OBJECT')
NEW = uvs('Skin'); now = uvs('UVMap'); print('UV kept', float(np.abs(now - UV0).max()), 'new spread', NEW.std(0), 'active', me.uv_layers.active.name)
for p in me.polygons:   # wings must not be painted into the shared skin
    if p.material_index in wing:
        for l in p.loop_indices: NEW[l] = (-5, -5)
me.uv_layers['Skin'].data.foreach_set('uv', NEW.ravel())
me.uv_layers['UVMap'].data.foreach_set('uv', UV0.ravel()); me.uv_layers['UVMap'].active_render = True

# ---- bake colour, roughness, eye mask and normals
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 4; sc.cycles.use_denoising = False
sc.render.threads_mode = 'FIXED'; sc.render.threads = 6
sc.render.bake.margin = 12; sc.render.bake.use_selected_to_active = bool(high); sc.render.bake.use_clear = True
if high: sc.render.bake.cage_extrusion = C['size'][1] * .006; sc.render.bake.max_ray_distance = C['size'][1] * .02
src = high or body; L = C['size'][1]
def nodes(m): return m.node_tree.nodes, m.node_tree.links
def skin_nodes(m):
    """returns sockets for colour and roughness, after adding what the skin lacks"""
    nt, lk = nodes(m); b = next((x for x in nt if x.type == 'BSDF_PRINCIPLED'), None)
    if b is None:
        im = next(x for x in nt if x.type == 'TEX_IMAGE'); return im.outputs['Color'], None, None
    def sock(name):
        s = b.inputs[name]
        if s.is_linked: return s.links[0].from_socket
        if name == 'Roughness': v = nt.new('ShaderNodeValue'); v.outputs[0].default_value = s.default_value; return v.outputs[0]
        v = nt.new('ShaderNodeRGB'); v.outputs[0].default_value = s.default_value; return v.outputs[0]
    return sock('Base Color'), sock('Roughness'), b
def noise(m, scale, detail=6, kind='ShaderNodeTexNoise'):
    nt, lk = nodes(m); tc = nt.new('ShaderNodeTexCoord'); t = nt.new(kind); t.inputs['Scale'].default_value = scale / L
    if 'Detail' in t.inputs: t.inputs['Detail'].default_value = detail
    lk.new(tc.outputs['Object'], t.inputs['Vector']); return t
def mixc(m, a, b, f, mode='MIX'):
    nt, lk = nodes(m); x = nt.new('ShaderNodeMix'); x.data_type = 'RGBA'; x.blend_type = mode
    for i, v in ((6, a), (7, b), (0, f)):
        if hasattr(v, 'node'): lk.new(v, x.inputs[i])
        else: x.inputs[i].default_value = v
    return x.outputs[2]
def ramp(m, s, p0, p1):
    nt, lk = nodes(m); r = nt.new('ShaderNodeMapRange'); r.inputs[1].default_value = p0; r.inputs[2].default_value = p1; lk.new(s, r.inputs[0]); return r.outputs[0]
for m in {s.material for s in src.material_slots if s.material}:
    nt, lk = nodes(m)
    for x in [x for x in nt if x.type in ('TEX_IMAGE', 'NORMAL_MAP', 'UVMAP')]:
        if x.type == 'TEX_IMAGE' and not x.inputs[0].is_linked: u = nt.new('ShaderNodeUVMap'); u.uv_map = 'UVMap'; lk.new(u.outputs[0], x.inputs[0])
        elif x.type != 'TEX_IMAGE' and not x.uv_map: x.uv_map = 'UVMap'
setup = {}
for m in {s.material for s in src.material_slots if s.material}:
    col, rough, bsdf = skin_nodes(m); nt, lk = nodes(m)
    if NAME == 'ant' and not is_mat(m, C['eyes']):   # the file has one flat black: give it the brown of a garden ant
        a = mixc(m, (.052, .020, .009, 1), (.150, .062, .026, 1), ramp(m, noise(m, 5).outputs[0], .35, .65))
        g = nt.new('ShaderNodeNewGeometry'); col = mixc(m, a, (.33, .16, .07, 1), ramp(m, g.outputs['Pointiness'], .52, .62)); col = mixc(m, col, (.02, .008, .004, 1), ramp(m, g.outputs['Pointiness'], .47, .40)); col = mixc(m, col, mixc(m, (.62, .58, .55, 1), (1.15, 1.13, 1.1, 1), ramp(m, noise(m, 22, 4).outputs[0], .3, .7)), .6, 'MULTIPLY')
    elif NAME in ('beetle', 'worm', 'spider', 'fly') and not is_mat(m, C.get('eyes', [])):
        n1 = noise(m, 14); g = nt.new('ShaderNodeNewGeometry')
        k1 = nt.new('ShaderNodeMapRange'); k1.inputs[1].default_value = .3; k1.inputs[2].default_value = .7; k1.inputs[3].default_value = 0; k1.inputs[4].default_value = .45; lk.new(n1.outputs[0], k1.inputs[0])
        col = mixc(m, col, (.62, .52, .40, 1), k1.outputs[0], 'MULTIPLY')
        k2 = nt.new('ShaderNodeMapRange'); k2.inputs[1].default_value = .49; k2.inputs[2].default_value = .42; k2.inputs[3].default_value = 0; k2.inputs[4].default_value = .6; lk.new(g.outputs['Pointiness'], k2.inputs[0])
        col = mixc(m, col, (.35, .27, .20, 1), k2.outputs[0], 'MULTIPLY')
    if bsdf:
        fine = {'ant': (170, .40), 'beetle': (110, .12), 'worm': (70, .25), 'spider': (170, .35), 'fly': (150, .2), 'shrimp': (120, .1)}[NAME]
        if not is_mat(m, C.get('eyes', [])):
            b = nt.new('ShaderNodeBump'); b.inputs['Strength'].default_value = fine[1]; b.inputs['Distance'].default_value = L * .004
            lk.new(noise(m, fine[0], 3).outputs[0], b.inputs['Height'])
            if bsdf.inputs['Normal'].is_linked: lk.new(bsdf.inputs['Normal'].links[0].from_socket, b.inputs['Normal'])
            lk.new(b.outputs[0], bsdf.inputs['Normal'])
            if rough:
                q2 = nt.new('ShaderNodeMath'); q2.operation = 'MULTIPLY_ADD'; lk.new(noise(m, 30).outputs[0], q2.inputs[0]); q2.inputs[1].default_value = .35; rr = nt.new('ShaderNodeMath'); rr.operation = 'SUBTRACT'; lk.new(rough, rr.inputs[0]); rr.inputs[1].default_value = .175; lk.new(rr.outputs[0], q2.inputs[2]); rough = q2.outputs[0]
        bsdf.inputs['Metallic'].default_value = 0
        for l in list(bsdf.inputs['Metallic'].links): lk.remove(l)
    setup[m.name] = (col, rough, bsdf)
if high:   # the scan's low copy only receives
    me.materials.clear(); t = bpy.data.materials.new('target'); t.use_nodes = True; me.materials.append(t)
    for p in me.polygons: p.material_index = 0
def bake(kind):
    img = bpy.data.images.new(kind, SIZE, SIZE, alpha=False, float_buffer=True, is_data=True)
    for s in src.material_slots:
        m = s.material; nt, lk = nodes(m); out = next(x for x in nt if x.type == 'OUTPUT_MATERIAL'); col, rough, bsdf = setup[m.name]
        if kind == 'normal':
            if bsdf: lk.new(bsdf.outputs[0], out.inputs['Surface'])
            else: d = nt.new('ShaderNodeBsdfDiffuse'); b = nt.new('ShaderNodeBump'); b.inputs['Strength'].default_value = .25; b.inputs['Distance'].default_value = L * .003; bw = nt.new('ShaderNodeRGBToBW'); lk.new(col, bw.inputs[0]); lk.new(bw.outputs[0], b.inputs['Height']); lk.new(b.outputs[0], d.inputs['Normal']); lk.new(d.outputs[0], out.inputs['Surface'])
        else:
            e = nt.new('ShaderNodeEmission'); lk.new(e.outputs[0], out.inputs['Surface'])
            if kind == 'colour': lk.new(col, e.inputs[0])
            elif kind == 'rough':
                if rough: lk.new(rough, e.inputs[0])
                else: e.inputs[0].default_value = (.55, .55, .55, 1)
            else: v = 1. if is_mat(m, C.get('eyes', [])) else 0.; e.inputs[0].default_value = (v, v, v, 1)
    for s in body.material_slots:
        nt, _ = nodes(s.material); t = nt.new('ShaderNodeTexImage'); t.image = img; nt.active = t
        for x in nt: x.select = x == t
    for x in sc.objects: x.select_set(False)
    if high: high.select_set(True)
    body.select_set(True); vl.objects.active = body; body.data.uv_layers.active = body.data.uv_layers['Skin']
    sc.cycles.samples = 16 if kind == 'normal' else 4
    bpy.ops.object.bake(type='NORMAL' if kind == 'normal' else 'EMIT')
    a = np.empty(SIZE * SIZE * 4, 'f'); img.pixels.foreach_get(a); return a.reshape(SIZE, SIZE, 4)[:, :, :3].copy()
wings_mats = {i: me.materials[i] for i in wing}
col, rough, mask, nrm = (bake(x) for x in ('colour', 'rough', 'eyes', 'normal'))

# ---- grade: same brightness range, warmth, saturation and shine as the terrarium
def lin(c): return np.where(c <= .04045, c / 12.92, ((np.maximum(c, 0) + .055) / 1.055) ** 2.4)
def srgb(c): return np.where(c <= .0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - .055)
Yw = np.array([.2126, .7152, .0722])
me.calc_loop_triangles(); lt = me.loop_triangles; U = np.empty(len(me.loops) * 2, 'f'); me.uv_layers['Skin'].data.foreach_get('uv', U); U = U.reshape(-1, 2)
keep = np.array([t.material_index not in wing for t in lt]); li = np.array([t.loops[:] for t in lt])[keep]; ar = np.array([t.area for t in lt])[keep]
rng = np.random.default_rng(1); pick = rng.choice(len(li), 60000, p=ar / ar.sum()); w3 = rng.dirichlet((1, 1, 1), 60000); uv = (U[li[pick]] * w3[:, :, None]).sum(1) % 1
px = (uv * (SIZE - 1)).astype(int); sel = (px[:, 1], px[:, 0]); eye = mask[:, :, 0] > .5
if 'eyes_by_rough' in C: eye = rough[:, :, 0] < C['eyes_by_rough']
def grade(c, y5, y50, y95):
    y = srgb(c @ Yw); xs = np.maximum.accumulate(np.array([0, y5, y50, y95, max(1.0, y95 + .01)]) + np.arange(5) * 1e-4)
    t50 = C['mid']; t95 = C['hi']; t5 = max(.10, min(y5 * t50 / max(y50, .01), t50 * .6)); ys = np.array([.055, t5, t50, max(t95 if y95 > y50 * 1.15 else t50 * 1.25, t50 + .05), .96])
    y2 = np.interp(y, xs, ys); r = lin(y2) / np.maximum(c @ Yw, 1e-4); r = np.minimum(r, 14); c = c * r[..., None]
    lum = (c @ Yw)[..., None]; least = c.min(-1, keepdims=True); room = lum * .96 / np.maximum(lum - least, 1e-6)   # no channel may run out, or the hue would shift
    c = lum + (c - lum) * np.minimum(C.get('satgain', 1.), np.maximum(room, 1.)); c = np.maximum(c, 0) * np.array(C.get('tint', (1.03, 1.0, .94))); return np.clip(c, 0, 1)
s0 = col[sel]; e0 = eye[sel]; ys = np.percentile(srgb(s0[~e0] @ Yw), [5, 50, 95]); print('BEFORE Y', ys.round(3))
def sat(c): g = srgb(c); return ((g.max(-1) - g.min(-1)) / np.maximum(g.max(-1), 1e-4)).mean()
g1 = grade(s0, *ys)
for q3 in np.linspace(.4, 3.4, 61):     # strong colours: raise the gain until the wanted saturation is reached
    C['satgain'] = q3
    if sat(grade(s0, *ys)) >= C['sat']: break
out = grade(col, *ys); out = np.where(eye[..., None], np.clip(col * C.get('eyegain', 1.6), .004, .6), out)
r0 = rough[:, :, 0]; m0 = float(np.median(r0[sel][~e0])); r1 = np.clip(.50 + (r0 - m0) * .8, .33, .85); r1 = np.where(eye, .14, r1)
print('GAIN', round(float(C['satgain']), 2)); print('AFTER Y', np.percentile(srgb(out[sel] @ Yw), [5, 50, 95]).round(3), 'sat', round(float(sat(out[sel])), 2), 'rough', round(float(r1[sel].mean()), 2), 'eyes', round(float(e0.mean()), 4))
def save(name, a, colour):
    img = bpy.data.images.new(name, SIZE, SIZE, alpha=False); px = np.ones((SIZE, SIZE, 4), 'f'); px[:, :, :3] = srgb(a) if colour else a
    img.colorspace_settings.name = 'sRGB' if colour else 'Non-Color'; img.pixels.foreach_set(px.ravel()); img.filepath_raw = f'{TMP}/{name}.jpg'; img.file_format = 'JPEG'; sc.render.image_settings.quality = 92; img.save(quality=92)
    img2 = bpy.data.images.load(f'{TMP}/{name}.jpg'); img2.name = f'{NAME}_{name}'; img2.colorspace_settings.name = img.colorspace_settings.name; img2.pack(); return img2
orm = np.stack([np.ones_like(r1), r1, np.zeros_like(r1)], -1)
I = save('colour', out, True), save('surface', orm, False), save('normal', nrm, False)
def material(name, imgs, alpha=None):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt, lk = nodes(m); b = next(x for x in nt if x.type == 'BSDF_PRINCIPLED'); t = [nt.new('ShaderNodeTexImage') for _ in imgs]
    for x, i in zip(t, imgs): x.image = i
    lk.new(t[0].outputs[0], b.inputs['Base Color']); s = nt.new('ShaderNodeSeparateColor'); lk.new(t[1].outputs[0], s.inputs[0]); lk.new(s.outputs[1], b.inputs['Roughness']); lk.new(s.outputs[2], b.inputs['Metallic'])
    n = nt.new('ShaderNodeNormalMap'); lk.new(t[2].outputs[0], n.inputs['Color']); lk.new(n.outputs[0], b.inputs['Normal']); m.use_backface_culling = False; return m
skin = material(NAME + ' skin', I)
wm = {}
for i, m in wings_mats.items():   # keep the wing pictures, only no metal and a calmer shine
    nt, lk = nodes(m); col_, r_, b = setup[m.name]; out_ = next(x for x in nt if x.type == 'OUTPUT_MATERIAL'); lk.new(b.outputs[0], out_.inputs['Surface'])
    for l in list(b.inputs['Roughness'].links): lk.remove(l)
    b.inputs['Roughness'].default_value = .42
    for l in list(b.inputs['Normal'].links):
        lk.remove(l)
    for nm in ('Transmission Weight',):
        for l in list(b.inputs[nm].links): lk.remove(l)
        b.inputs[nm].default_value = 0
    wm[i] = m
idx = np.array([p.material_index for p in me.polygons])
for p in me.polygons:
    if p.material_index in wing:
        for l in p.loop_indices: U[l] = UV0[l]
me.uv_layers['Skin'].data.foreach_set('uv', U.ravel())
mats = [skin] + [wm[i] for i in wing]; me.materials.clear()
for m in mats: me.materials.append(m)
for p, i in zip(me.polygons, idx): p.material_index = 0 if i not in wing else 1 + wing.index(i)
for u in [u.name for u in me.uv_layers if u.name != 'Skin']: me.uv_layers.remove(me.uv_layers[u])   # spare layouts would be read first
me.uv_layers['Skin'].name = 'UVMap'; me.uv_layers[0].active_render = True; assert len(me.uv_layers) == 1
if high: bpy.data.objects.remove(high)

# ---- one clean skeleton, every clip with every bone
if arm:
    ad = bpy.data.armatures.new(NAME + ' skeleton'); ar_ = bpy.data.objects.new(NAME + ' skeleton', ad); sc.collection.objects.link(ar_); only(ar_)
    bpy.ops.object.mode_set(mode='EDIT'); R1 = {}
    for b in bones:
        e = ad.edit_bones.new(b); l, q_, s = R0[b].decompose(); ln = max(arm.data.bones[b].length * R0[b].to_scale().x, L * .004); e.head = (0, 0, 0); e.tail = (0, ln, 0); e.matrix = Matrix.LocRotScale(l, q_, None); 
    for b in bones:
        if parent[b]: ad.edit_bones[b].parent = ad.edit_bones[parent[b]]
    bpy.ops.object.mode_set(mode='OBJECT')
    R1 = {b: ad.bones[b].matrix_local.copy() for b in bones}
    order = []
    def walk(b): order.append(b.name); [walk(c) for c in b.children]
    [walk(b) for b in ad.bones if not b.parent]
    fix = {b: R0[b].inverted() @ R1[b] for b in bones}
    def to_basis(fr): 
        M = {b: fr[b] @ fix[b] for b in bones}; o = {}
        for b in order:
            p = parent[b]; o[b] = ((M[p] @ R1[p].inverted() @ R1[b]) if p else R1[b]).inverted() @ M[b]
        return o
    res = {}
    for c, up in C.get('lift', {}).items():   # clips that stand lower than the idle pose come up to the same ground
        U_ = Matrix.Translation((0, 0, up)); f_ = lambda F: [{b: U_ @ m for b, m in f.items()} for f in F]
        raw[c] = (f_(raw[c][0]), raw[c][1], raw[c][2]) if isinstance(raw[c], tuple) else f_(raw[c])
    for c, fr in raw.items():
        if isinstance(fr, tuple):
            a, h, parts = fr; hb = to_basis(h); B = [to_basis(f) for f in a]
            for f in B:
                for b in bones:
                    if b.startswith(parts): f[b] = hb[b]
        else:
            if c in C.get('inplace', []):
                root = lambda f: sum((f[b].translation for b in bones), Vector()) / len(bones)
                d = root(fr[-1]) - root(fr[0]); d.z = 0; nfr = len(fr) - 1; print('TRAVEL', c, [round(x, 4) for x in d]); fr = [{b: Matrix.Translation(-d * i / nfr) @ m for b, m in f.items()} for i, f in enumerate(fr)]
            B = [to_basis(f) for f in fr]
        TR = {}
        for b in bones:
            l = np.array([f[b].to_translation() for f in B]); s = np.array([f[b].to_scale() for f in B]); qq = [f[b].to_quaternion() for f in B]
            for i in range(1, len(qq)):
                if qq[i].dot(qq[i - 1]) < 0: qq[i].negate()
            qq = np.array(qq)
            if c in C['loop'] or c in C.get('mix', {}):   # spread what is left between the last and first pose
                t = np.linspace(0, 1, len(qq))[:, None]
                if qq[-1] @ qq[0] < 0: end = -qq[0]
                else: end = qq[0]
                l = l - (l[-1] - l[0]) * t; s = s - (s[-1] - s[0]) * t; qq = qq + (end - qq[-1]) * t
            TR[b] = (l, qq / np.linalg.norm(qq, axis=1)[:, None], s)
        res[c] = TR
    if NAME == 'spider':   # the file has no resting clip: stand still, abdomen breathing, feelers testing the air
        TR = {}; w = res['walk']; nf = 96; t = np.arange(nf + 1) / nf * 2 * math.pi
        for b in bones:
            l, q_, s = (np.repeat(x[:1], nf + 1, 0).copy() for x in w[b]); lb = b.lower()
            if 'abdomen' in lb or 'thorax' in lb: s = s * (1 + .012 * np.sin(2 * t))[:, None]
            if lb.startswith('pedopalp') or 'pedopalp' in lb and 'ik' not in lb and 'pole' not in lb:
                ang = .10 * np.sin(3 * t + (1.2 if '.r' in lb else 0)) * np.sin(t / 2) ** 2; dq = np.stack([np.cos(ang / 2), np.sin(ang / 2), 0 * ang, 0 * ang], 1); a_ = q_; q_ = np.stack([a_[:, 0] * dq[:, 0] - a_[:, 1] * dq[:, 1], a_[:, 0] * dq[:, 1] + a_[:, 1] * dq[:, 0], a_[:, 2] * dq[:, 0] + a_[:, 3] * dq[:, 1], a_[:, 3] * dq[:, 0] - a_[:, 2] * dq[:, 1]], 1)
            TR[b] = (l, q_, s)
        res['idle'] = TR
    ar_.animation_data_create()
    for c, TR in res.items():
        act = bpy.data.actions.new(c); act.use_fake_user = True; slot = act.slots.new(id_type='OBJECT', name=ar_.name); lay = act.layers.new('l'); st = lay.strips.new(type='KEYFRAME'); bag = st.channelbag(slot, ensure=True)
        for b, (l, q_, s) in TR.items():
            for path, v in (('location', l), ('rotation_quaternion', q_), ('scale', s)):
                for i in range(v.shape[1]):
                    fc = bag.fcurves.new(f'pose.bones["{bpy.utils.escape_identifier(b)}"].{path}', index=i); fc.keyframe_points.add(len(v)); fc.keyframe_points.foreach_set('co', np.stack([np.arange(len(v)), v[:, i]], 1).astype('f').ravel()); fc.keyframe_points.foreach_set('interpolation', [1] * len(v)); fc.update()
        t = ar_.animation_data.nla_tracks.new(); t.name = c; sp = t.strips.new(c, 0, act); sp.action_slot = slot; t.mute = True
        print('CLIP', c, round((len(l) - 1) / FPS, 3))
    body.parent = ar_; mod = body.modifiers.new('skeleton', 'ARMATURE'); mod.object = ar_
for o in list(sc.objects):
    if o != body and not (arm and o == ar_): bpy.data.objects.remove(o)
only(body)
bpy.ops.object.vertex_group_limit_total(limit=4) if arm else None
for o in sc.objects: o.select_set(True)
os.makedirs(f'{HERE}/ready', exist_ok=True)
bpy.ops.export_scene.gltf(filepath=f'{HERE}/ready/{NAME}.glb', export_format='GLB', use_selection=True, export_yup=True, export_tangents=True, export_animations=bool(arm), export_animation_mode='NLA_TRACKS', export_force_sampling=True, export_optimize_animation_size=False, export_image_format='AUTO', export_def_bones=False, export_rest_position_armature=True, export_extras=False)
bpy.ops.outliner.orphans_purge(do_recursive=True)
bpy.ops.wm.save_as_mainfile(filepath=f'{HERE}/ready/{NAME}.blend', compress=True)
print('DONE', os.path.getsize(f'{HERE}/ready/{NAME}.glb'))
