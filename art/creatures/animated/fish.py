"""The neon tetra: its points for the fish kit (kits/fish_kit.py), which holds the skeleton and the movements. Writes animated/fish.blend and animated/fish.glb.

    D:/blender/blender.exe --background --factory-startup --python animated/fish.py
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'kits'))
from fish_kit import *
from colours import boost_all

fish = Animal('fish')
LONG = .35
K = LONG / 1224


def at(x, y, z):
    """The model was drawn on a photo: y runs along the fish from the snout, z down from the top."""
    return np.array([x, y - 628, 233 - z]) * K


px = np.stack([fish.co[:, 0] / K, fish.co[:, 1] / K + 628, 233 - fish.co[:, 2] / K], 1)
count = len(px)

# ---- where things are


def yz(y, z):
    return tuple(at(0, y, z)[1:])


POINTS = {
    'snout': yz(17, 246), 'end': yz(1236, 0)[0],
    'joints': [yz(y, 0)[0] for y in (240, 420, 540, 650, 750, 840, 920)],
    'heights': [yz(0, z)[1] for z in (240, 236, 233, 230, 226, 224, 223, 224)],
    'heavy': [.2, .3, .19, .13, .09, .05, .03, .01, 0],
    'jaw': {'hinge': yz(74, 284), 'chin': yz(24, 256), 'lips': yz(21, 247), 'corner': yz(60, 273.5)},
    'gill': {'y': yz(248, 0)[0], 'z': yz(0, 253.5)[1], 'height': 46 * K, 'width': 63 * K},
    'tail': {'base_top': yz(984, 189), 'base_low': yz(986, 264), 'tip_top': yz(1229, 62), 'tip_low': yz(1216, 417), 'joint': yz(996, 0)[0],
             'upper': [yz(1062, 188), yz(1148, 128), yz(1236, 68)], 'lower': [yz(1062, 262), yz(1148, 338), yz(1236, 412)]},
    'median': {
        'dorsal': {'front': yz(576, 121), 'back': yz(713, 155), 'tip_front': yz(754, 13), 'tip_back': yz(731, 133), 'tip': yz(768, 38), 'at': .55},
        'anal': {'front': yz(643, 330), 'back': yz(850, 269), 'tip_front': yz(756, 456), 'tip_back': yz(873, 278), 'tip': yz(818, 398), 'at': .66, 'up': False}},
    'pectoral': {'front': at(44, 257, 298), 'back': at(38, 280, 322), 'tip_front': at(131, 382, 278), 'tip_back': at(104, 331, 337), 'tip': at(156, 392, 306)},
    'pelvic': {'front': at(18, 474, 337), 'back': at(23, 554, 326), 'tip_front': at(61, 591, 445), 'tip_back': at(50, 574, 363), 'tip': at(68, 602, 416)},
}

# ---- weights. This model's vertices are known by number, so they are exact; other models leave this to the kit


def exact(kit):
    W = {n: np.zeros(count) for n in fish.bones}
    along = dict(zip(['head'] + kit.spine, chain(px[:, 1], [17, 240, 420, 540, 650, 750, 840, 920])))
    for n, w in along.items():
        W[n] += w

    FINS = 22944  # the body and the eyes come first, then eight fins of 65 x 15 points
    body = np.arange(count) < 18336
    eyes = (np.arange(count) >= 18336) & (np.arange(count) < FINS)
    for n in W:
        W[n][eyes] = n == 'head'


    def give(pick, part, bones):
        """Hand a share of what the picked vertices have over to other bones."""
        for n in W:
            W[n][pick] *= 1 - part
        for n, w in bones.items():
            W[n][pick] += part * w


    # The lower jaw: everything under the line of the lips.
    y, z = px[body, 1], px[body, 2]
    gap = z - 247 - .68 * (y - 21)
    give(body, ramp(gap, -1, 5) * (1 - ramp(y, 40, 82)), {'jaw': 1})
    # The gill covers: free at the back edge, attached at the front.
    edge = y - 248 + .0028 * (z - 255) ** 2
    cover = ramp(edge, -52, -8) * (1 - ramp(edge, -1, 9)) * np.exp(-((z - 252) / 46) ** 4)
    for s, side in ((1, 'L'), (-1, 'R')):
        give(body, cover * (px[body, 0] * s > 8), {'gill.' + side: 1})

    u, v = np.meshgrid(np.arange(65) / 64, np.arange(15) / 14)
    u, v = u.ravel(), v.ravel()


    def fin(k):
        return slice(FINS + k * 975, FINS + (k + 1) * 975)


    def rays(k, names, starts, root=.2):
        """A fin whose bones follow each other outwards. What lies close to the body stays with it, so what counts is the
        distance from the base: the back corner of a fin is on its edge, but still next to the skin."""
        sheet = px[fin(k)].reshape(15, 65, 3)
        far = np.linalg.norm(sheet - sheet[:1], axis=2)
        far = (far / far.max()).ravel()
        give(fin(k), ramp(far, 0, root), dict(zip(names, chain(far, starts))))


    low = ramp(u, .3, .7)
    one, two = 1 - ramp(v, .4, .82), ramp(v, .4, .82)
    share = ramp(v, .02, .5)
    give(fin(0), ramp(v, 0, .12), {
        'tail': 1 - share, 'upper1': share * (1 - low) * one, 'upper2': share * (1 - low) * two,
        'lower1': share * low * one, 'lower2': share * low * two})
    rays(1, ['dorsal1', 'dorsal2'], [0, .5], .5)
    rays(2, ['anal1', 'anal2'], [0, .5], .5)
    for i, side in ((0, 'R'), (1, 'L')):
        rays(4 + 2 * i, [f'pectoral{j}.{side}' for j in (1, 2, 3)], [0, .35, .68], .14)
        rays(5 + 2 * i, [f'pelvic{j}.{side}' for j in (1, 2)], [0, .5], .3)
    return W


if __name__ == '__main__':
    exactly = 'auto' not in sys.argv            # "-- auto" tries what the kit makes of it by itself
    boost_all('fish')
    Fish(fish, POINTS, 'schooling', weights=exact if exactly else None).finish()
