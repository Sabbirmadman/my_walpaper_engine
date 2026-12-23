"""Tries the fish kit on three other shapes: the tetra pulled into a deep, a slender and a long-finned fish. Their vertices are
shuffled, and the long-finned one is fused into a single skin, so the kit has only the shape and the points to go by.

    D:/blender/blender.exe --background --factory-startup --python animated/kits/try_fishes.py -- deep
"""
import importlib.util
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fish_kit import *

spec = importlib.util.spec_from_file_location('tetra', os.path.join(HERE, 'fish.py'))
tetra = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tetra)
TAIL = float(tetra.yz(985, 0)[0])

SHAPES = {     # shape: (style, how a place on the tetra moves)
    'deep': ('deep', lambda x, y, z: (x * .95, y * .8, z * (1.75 + .5 * ramp(np.abs(z), .03, .065)))),
    'slender': ('slender', lambda x, y, z: (x * .8, y * 1.25, z * .62)),
    'flowing': ('flowing', lambda x, y, z: (x, np.where(y > TAIL, TAIL + (y - TAIL) * 2.3, y), z * (1 + 1.0 * ramp(y, TAIL, TAIL + .07)))),
}


def pulled(thing, to):
    """The points, moved in the same way as the model."""
    if isinstance(thing, dict):
        return {k: ([float(to(0, y, 0)[1]) for y in v] if k == 'joints' else float(to(0, v, 0)[1]) if k in ('end', 'joint', 'y')
                    else float(to(0, 0, v)[2]) if k in ('height', 'z') else v if k in ('at', 'up') else pulled(v, to))
                for k, v in thing.items() if k not in ('heavy', 'heights', 'joints', 'width', 'upper', 'lower')}
    q = thing if len(thing) == 3 else (0, *thing)
    return tuple(float(c) for c in to(*q))[3 - len(thing):]


def fuse(ob):
    """One closed skin over everything, fins and eyes too, with the pictures carried over from the old one."""
    old = ob.copy()
    old.data = ob.data.copy()
    bpy.context.scene.collection.objects.link(old)
    bpy.context.view_layer.objects.active = ob
    m = ob.modifiers.new('thick', 'SOLIDIFY')
    m.thickness, m.offset = .0032, 0
    m = ob.modifiers.new('fuse', 'REMESH')
    m.mode, m.voxel_size, m.use_smooth_shade = 'VOXEL', .0014, True
    m = ob.modifiers.new('smooth', 'SMOOTH')
    m.factor, m.iterations = .5, 3
    m = ob.modifiers.new('few', 'DECIMATE')
    m.ratio = .4
    for m in list(ob.modifiers):
        bpy.ops.object.modifier_apply(modifier=m.name)
    from mathutils.bvhtree import BVHTree
    from mathutils.geometry import barycentric_transform
    src, me = old.data, ob.data
    src.calc_loop_triangles()
    tris = [tuple(t.vertices) for t in src.loop_triangles]
    tree = BVHTree.FromPolygons([v.co for v in src.vertices], tris)
    uvs = src.uv_layers[0].data
    layer = me.uv_layers[0] if me.uv_layers else me.uv_layers.new()
    me.materials.clear()
    for m in src.materials:
        me.materials.append(m)
    for p in me.polygons:
        _, _, k, _ = tree.find_nearest(p.center)
        t = src.loop_triangles[k]
        p.material_index = src.polygons[t.polygon_index].material_index
        corners = [src.vertices[v].co for v in t.vertices]
        flat = [uvs[l].uv.to_3d() for l in t.loops]
        for l in p.loop_indices:
            layer.data[l].uv = barycentric_transform(me.vertices[me.loops[l].vertex_index].co, *corners, *flat).to_2d()
    bpy.data.objects.remove(old)
    print('FUSED', len(me.vertices), 'vertices', len(me.polygons), 'faces')


if __name__ == '__main__':
    shape = sys.argv[-1]
    style, to = SHAPES[shape]
    co = np.stack(to(*tetra.fish.co.T), 1)
    old = tetra.fish.mesh.data
    faces = [list(p.vertices) for p in old.polygons]
    mix = np.random.default_rng(1).permutation(len(co))     # new number of each vertex
    new = np.empty_like(co)
    new[mix] = co
    me = bpy.data.meshes.new(shape)
    me.from_pydata(new.tolist(), [], [[int(mix[v]) for v in f] for f in faces])
    for m in old.materials:
        me.materials.append(m)
    for what, kind in (('material_index', int), ('use_smooth', bool)):
        a = np.empty(len(faces), kind)
        old.polygons.foreach_get(what, a)
        me.polygons.foreach_set(what, a)
    uv = np.empty(len(old.loops) * 2)
    old.uv_layers[0].data.foreach_get('uv', uv)
    me.uv_layers.new().data.foreach_set('uv', uv)
    me.update()
    tetra.fish.mesh.data = me
    if shape == 'flowing':
        fuse(tetra.fish.mesh)
    path = os.path.join(tempfile.mkdtemp(), shape + '.blend')
    bpy.ops.wm.save_as_mainfile(filepath=path)
    Fish(Animal(shape, source=path, out=os.path.join(HERE, 'kits', 'examples'), name=shape), pulled(tetra.POINTS, to), style).finish()
