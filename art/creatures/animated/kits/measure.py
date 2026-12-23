"""Draws a model from the side, from above and from the front over a grid with numbers, to read off the POINTS for a kit.

    D:/blender/blender.exe --background --factory-startup --python animated/kits/measure.py -- <model.blend or .glb> <picture folder> [spin] [length]

spin: degrees to turn the model until it faces -Y (its head on the left in the side view). length: size along y to scale it to.
Give the same two to Animal(). The third number of the place is written at the edge of the picture.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from animals_common import *


def paint(name, color):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = (0, 0, 0, 1)
    b.inputs['Emission Color'].default_value, b.inputs['Emission Strength'].default_value = (*color, 1), 1
    return m


def draw(co, folder, name):
    S = bpy.context.scene
    S.render.engine = 'BLENDER_EEVEE'
    S.eevee.taa_render_samples = 16
    S.view_settings.view_transform = 'Standard'
    S.render.image_settings.file_format = 'PNG'
    world = S.world = bpy.data.worlds.new('w')
    world.use_nodes = True
    back = world.node_tree.nodes.get('Background') or world.node_tree.nodes.new('ShaderNodeBackground')
    back.inputs[0].default_value = (.25, .27, .28, 1)
    for turn_, e in (((.6, .5, 0), 3), ((-.9, -.7, .4), 2), ((1.4, 0, 1.2), 1.5)):
        l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN'))
        l.data.energy, l.rotation_euler = e, turn_
        S.collection.objects.link(l)
    cam = S.camera = bpy.data.objects.new('c', bpy.data.cameras.new('c'))
    S.collection.objects.link(cam)
    cam.data.type = 'ORTHO'
    ink = paint('ink', (1, .85, .2)), paint('thin', (.55, .60, .62))
    low, high = co.min(0), co.max(0)
    far = np.linalg.norm(high - low)
    cam.data.clip_end = 10 * far
    # across, up, and towards the camera
    views = {'side': (Y, Z, X), 'above': (Y, -X, Z), 'front': (X, Z, -Y)}
    for view, (h, v, d) in views.items():
        a0, a1 = sorted((low @ h, high @ h))
        b0, b1 = sorted((low @ v, high @ v))
        size = max(a1 - a0, (b1 - b0) * 1.5)
        step = 10 ** np.floor(np.log10(size / 6))
        step *= next(k for k in (1, 2, 5, 10) if size / (step * k) <= 14)
        things = []
        behind = -d * far

        def bar(p, q, w, m):
            side = np.cross(d, q - p)
            side = side / np.linalg.norm(side) * w
            me = bpy.data.meshes.new('bar')
            me.from_pydata([tuple(c) for c in (p - side, q - side, q + side, p + side)], [], [(0, 1, 2, 3)])
            me.materials.append(m)
            things.append(bpy.data.objects.new('bar', me))
            S.collection.objects.link(things[-1])

        def word(text, at, align):
            t = bpy.data.curves.new('t', 'FONT')
            t.body, t.size, t.align_x, t.align_y = text, size * .017, align, 'CENTER'
            t.materials.append(ink[0])
            o = bpy.data.objects.new('t', t)
            o.matrix_world = Matrix([[h[i], v[i], d[i], at[i]] for i in range(3)] + [[0, 0, 0, 1]])
            things.append(o)
            S.collection.objects.link(o)
        digits = max(0, int(-np.floor(np.log10(step) + 1e-9)))
        axis = {'side': ('y', 'z'), 'above': ('y', 'x'), 'front': ('x', 'z')}[view]
        for k in range(int(np.floor(a0 / step)), int(np.ceil(a1 / step)) + 1):
            bar(h * k * step + v * (b0 - step * .6) + behind, h * k * step + v * (b1 + step * .6) + behind, size * (.0010 if k else .002), ink[1])
            word(f'{k * step:.{digits}f}', h * k * step + v * (b0 - step * .6 - size * .015) + d * far, 'CENTER')
        for k in range(int(np.floor(b0 / step)), int(np.ceil(b1 / step)) + 1):
            bar(h * (a0 - step * .6) + v * k * step + behind, h * (a1 + step * .6) + v * k * step + behind, size * (.0010 if k else .002), ink[1])
            word(f'{k * step * (v.sum() if view == "above" else 1):.{digits}f}', h * (a0 - step * .6 - size * .01) + v * k * step + d * far, 'RIGHT')
        word(f'{view}: {axis[0]} across, {axis[1]} up' + ('  (x > 0 is its left side, below)' if view == 'above' else ''),
             h * a0 + v * (b1 + step * .6 + size * .025) + d * far, 'LEFT')
        wide, tall = a1 - a0 + 1.2 * step + .16 * size, b1 - b0 + 1.2 * step + .12 * size
        S.render.resolution_x, S.render.resolution_y = 1800, int(1800 * tall / wide)
        cam.data.ortho_scale = max(wide, tall)
        cam.matrix_world = Matrix([[h[i], v[i], d[i], (h * ((a0 + a1) / 2 - .02 * size) + v * (b0 + b1) / 2 + d * 3 * far)[i]] for i in range(3)] + [[0, 0, 0, 1]])
        S.render.filepath = os.path.join(folder, f'{name}-{view}.png')
        bpy.ops.render.render(write_still=True)
        for o in things:
            bpy.data.objects.remove(o)
        print('DRAWN', S.render.filepath)


if __name__ == '__main__':
    args = sys.argv[sys.argv.index('--') + 1:]
    name = os.path.splitext(os.path.basename(args[0]))[0]
    a = Animal(name, source=args[0], spin=float(args[2]) if len(args) > 2 else 0, length=float(args[3]) if len(args) > 3 else None)
    os.makedirs(args[1], exist_ok=True)
    part = a.parts()
    print('SIZE', a.co.min(0).round(4), a.co.max(0).round(4), ' loose parts', part.max() + 1, ' vertices', len(a.co))
    draw(a.co, os.path.abspath(args[1]), name)
