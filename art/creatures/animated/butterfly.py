"""The monarch: its points for the insect kit (kits/wings_kit.py), which holds the skeleton and the movements. Writes animated/butterfly.blend and animated/butterfly.glb.

    D:/blender/blender.exe --background --factory-startup --python animated/butterfly.py
"""
import os
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'kits'))
from wings_kit import *
from colours import boost_all

moth = Animal('butterfly')
K = .4 / 1222


def at(x, y, z):
    """The model was drawn on a photo: y runs along the body from the antennae to the tail, z is up."""
    return np.array([x, y - 412, z]) * K


px = np.stack([moth.co[:, 0] / K, moth.co[:, 1] / K + 412, moth.co[:, 2] / K], 1)
count = len(px)

# The wings are marked as see-through but are 98% solid everywhere. As real see-through skin they can't be sorted, and the
# far wing would show in front of the near one. Solid wings look the same and always draw in the right order.
for m in moth.mesh.data.materials:
    bsdf = m.node_tree.nodes['Principled BSDF']
    if bsdf.inputs['Alpha'].is_linked:
        for l in list(bsdf.inputs['Alpha'].links):
            m.node_tree.links.remove(l)
        bsdf.inputs['Alpha'].default_value = 1
        m.surface_render_method = 'DITHERED'
        node = bsdf.inputs['Base Color'].links[0].from_node
        path = os.path.join(tempfile.mkdtemp(), 'butterfly1c.jpg')
        node.image.alpha_mode = 'NONE'
        node.image.file_format = 'JPEG'
        node.image.save(filepath=path, quality=94)
        solid = bpy.data.images.load(path)
        solid.pack()
        node.image = solid
        os.remove(path)

# ---- where things are


def yz(y, z):
    return tuple(at(0, y, z)[1:])


POINTS = {
    'nose': yz(216, 12), 'neck': yz(288, 4), 'chest': yz(366, 0),
    'abdomen': [yz(428, -5), yz(500, -14), yz(575, -23), yz(650, -32)], 'tail': yz(728, -52),
    'fore': {'root': at(21, 338, 12), 'tip': at(560, 140, 12), 'rise': 24 * K},
    'hind': {'root': at(21, 338, 12), 'tip': at(393, 528, 12), 'rise': 14 * K},
    'feeler': [at(*q) for q in [(8, 246, 11), (24, 199, 31), (73, 137, 47), (139, 56, 61), (190, 31, 61)]],
    'legs': [[at(13, y, -15), at(91, y + 60 * d, -26), at(127, y + 103 * d, -121), at(159, y + 135 * d, -126)] for y, d in ((303, -1), (346, 0), (389, 1))],
    'stands': [1, 2], 'stance': {1: (-6 * K, -34 * K), 2: (-10 * K, -12 * K)},
}

# ---- weights. This model's vertices are known by number, so they are exact; other models leave this to the kit


def exact(kit):
    W = {n: np.zeros(count) for n in moth.bones}
    for n, w in kit.trunk(moth.co[:3124, 1]).items():
        W[n][:3124] = w
    hair = moth.co[23522:].reshape(-1, 3, 3)[:, :, 1].mean(1).repeat(3)
    for n, w in kit.trunk(hair).items():
        W[n][23522:] = w
    for start, s, side in ((3124, -1, 'R'), (10714, 1, 'L')):
        for name, way, long, starts, first in (('hind', kit.way['hind'], kit.long['hind'], kit.at['hind'], start), ('fore', kit.way['fore'], kit.long['fore'], kit.at['fore'], start + 3795)):
            pick = slice(first, first + 3795)
            d = (px[pick] * [s, 1, 1] - [21, 338, 0]) * K @ way
            for i, w in enumerate(chain(d, np.array(starts) * long)):
                W[f'{name}{i + 1}.{side}'][pick] = w
    for start, side in ((18304, 'R'), (20638, 'L')):
        W['head'][start:start + 828] = 1
        ring = np.arange(516) // 12 / 7                 # place along the feeler, in points of FEELER
        for i, w in enumerate(chain(ring, [0, 1, 2, 3])):
            W[f'feeler{i + 1}.{side}'][start + 828:start + 1344] = w
        ring = np.arange(330) // 10 / 4
        for i in range(3):
            pick = slice(start + 1344 + 330 * i, start + 1344 + 330 * (i + 1))
            knee, ankle = ramp(ring, 2.2, 3.0), ramp(ring, 4.7, 5.6)
            W[f'thigh{i + 1}.{side}'][pick] = 1 - knee
            W[f'shin{i + 1}.{side}'][pick] = knee * (1 - ankle)
            W[f'foot{i + 1}.{side}'][pick] = ankle
    W['head'][22972:23522] = 1
    return W


if __name__ == '__main__':
    exactly = 'auto' not in sys.argv            # "-- auto" tries what the kit makes of it by itself
    boost_all('butterfly')
    Insect(moth, POINTS, 'butterfly', weights=exact if exactly else None).finish()
