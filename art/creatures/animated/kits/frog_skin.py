"""Turns the sculpture into a mesh with a skin: colours, fine relief and gloss, painted from the shape itself."""
import os

import bpy
import numpy as np
import openvdb as vdb

import frog_body
from frog_body import curve, norm, smooth, vec

TREE_FROG_SKIN = {      # colours from photographs, made stronger so that the frog stands out in the terrarium
    'back': (76, 168, 10), 'back_dark': (44, 132, 8), 'back_light': (122, 200, 18),
    'stripe': (56, 32, 18), 'stripe_edge': (238, 218, 112), 'flank': (214, 184, 108), 'belly': (244, 226, 166), 'throat': (232, 192, 96),
    'under': (230, 156, 80), 'toes': (208, 136, 50), 'pads': (230, 162, 70),
    'iris': (232, 172, 52), 'iris_dark': (116, 66, 18), 'rim': (244, 190, 64), 'pupil': (.50, .29), 'spots': .16,
    'dark_stripe': True, 'sides': None, 'bars': None,
}

# 'dark_stripe': False leaves out the dark stripe. 'sides': colours of the flank and of the bars on it. 'bars': colours on the
# front and back of the thigh. 'pupil': half width and half height, as parts of the eye.
RED_EYED_SKIN = {**TREE_FROG_SKIN,
    'back': (54, 170, 18), 'back_dark': (26, 132, 14), 'back_light': (100, 204, 30),
    'stripe_edge': (240, 220, 104), 'flank': (242, 228, 172), 'belly': (244, 232, 190), 'throat': (244, 230, 184),
    'under': (232, 150, 84), 'toes': (232, 112, 34), 'pads': (240, 138, 60),
    'iris': (196, 26, 16), 'iris_dark': (120, 8, 8), 'rim': (150, 20, 12), 'pupil': (.17, .52), 'spots': .05,
    'dark_stripe': False, 'sides': ((54, 82, 160), (236, 214, 120), 11), 'bars': ((66, 92, 172), (226, 128, 60), .38),
}


# ---------------------------------------------------------------- noise

def lattice(ix, iy, iz, seed):
    h = (ix.astype(np.uint32) * np.uint32(374761393) + iy.astype(np.uint32) * np.uint32(668265263)
         + iz.astype(np.uint32) * np.uint32(2147483647) + np.uint32(seed) * np.uint32(1274126177))
    h = (h ^ (h >> np.uint32(13))) * np.uint32(1274126177)
    h = h ^ (h >> np.uint32(16))
    return h


def noise(p, size, seed=0):
    """Smooth noise from -1 to 1 with features of the given size."""
    q = p / size
    i = np.floor(q).astype(np.int32)
    f = (q - i).astype(np.float32)
    f = f * f * (3 - 2 * f)
    out = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                w = (f[:, 0] if a else 1 - f[:, 0]) * (f[:, 1] if b else 1 - f[:, 1]) * (f[:, 2] if c else 1 - f[:, 2])
                out = out + w * (lattice(i[:, 0] + a, i[:, 1] + b, i[:, 2] + c, seed) / np.float32(2 ** 31) - 1)
    return out


def cloud(p, size, seed=0, layers=4):
    return sum(noise(p, size / 2 ** k, seed + k) * .5 ** k for k in range(layers)) / 1.6


def grains(p, size, seed=0):
    """Distance to the nearest of many scattered points: 0 in the middle of a grain, about 1 between grains."""
    q = p / size
    i = np.floor(q).astype(np.int32)
    f = (q - i).astype(np.float32)
    best = np.full(len(p), 9, np.float32)
    for a in (-1, 0, 1):
        for b in (-1, 0, 1):
            for c in (-1, 0, 1):
                h = lattice(i[:, 0] + a, i[:, 1] + b, i[:, 2] + c, seed)
                d = 0
                for axis, (shift, o) in enumerate(((0, a), (10, b), (20, c))):
                    d = d + (o + ((h >> np.uint32(shift)) & np.uint32(1023)) / np.float32(1023) - f[:, axis]) ** 2
                best = np.minimum(best, d)
    return np.sqrt(best)


# ---------------------------------------------------------------- mesh

def sample(clay, grid, p):
    """Value of a grid of the left half at points on either side."""
    q = np.stack([np.abs(p[:, 0]), p[:, 1], p[:, 2]], 1)
    q = (q - clay.low) / clay.step
    i = np.clip(np.floor(q).astype(int), 0, clay.count - 2)
    f = np.clip(q - i, 0, 1)
    out = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                w = (f[:, 0] if a else 1 - f[:, 0]) * (f[:, 1] if b else 1 - f[:, 1]) * (f[:, 2] if c else 1 - f[:, 2])
                out = out + w * grid[i[:, 0] + a, i[:, 1] + b, i[:, 2] + c]
    return out


def points(me):
    co = np.empty(len(me.vertices) * 3, np.float32)
    me.vertices.foreach_get('co', co)
    return co.reshape(-1, 3).astype(float)


def solid(clay, grid, triangles, shape):
    """The surface of the sculpture as one object, finer at the head, hands and feet."""
    middle = int(round(-clay.low[0] / clay.step))
    whole = np.concatenate([grid[:middle:-1], grid[middle:]], 0)
    g = vdb.FloatGrid(.2)
    g.copyFromArray(whole.astype(np.float32))
    p, tris, quads = g.convertToPolygons(0.0, 0.0)
    p = p * clay.step
    p[:, 0] -= (clay.count[0] - 1 - middle) * clay.step
    p[:, 1:] += clay.low[1:]
    me = bpy.data.meshes.new('skin')
    me.from_pydata(p.tolist(), [], quads.tolist() + tris.tolist())
    ob = bpy.data.objects.new('skin', me)
    bpy.context.scene.collection.objects.link(ob)
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    m = ob.modifiers.new('smooth', 'SMOOTH')
    m.factor, m.iterations = .5, 3
    q = np.abs(p) * vec(1, 0, 0) + p * vec(0, 1, 1)
    keep = .25 + .45 * (1 - smooth(-.30, -.20, p[:, 1])) * (q[:, 0] < .3)
    for start, digits in ((shape.leg[-1], shape.toes), (shape.arm[-1], shape.fingers)):
        keep = np.maximum(keep, .5 * (np.linalg.norm(q - start, axis=1) < .20))
        for _, _, tip in digits:
            keep = np.maximum(keep, .8 * (np.linalg.norm(q - tip, axis=1) < shape.m['pad'] * 1.4))
    group = ob.vertex_groups.new(name='fine')
    for level in range(1, 11):
        ids = np.nonzero(np.round(keep * 10) == level)[0]
        group.add(ids.tolist(), level / 10, 'REPLACE')
    m = ob.modifiers.new('fewer', 'DECIMATE')
    m.ratio = triangles / (2 * len(quads))
    m.vertex_group, m.vertex_group_factor, m.invert_vertex_group = 'fine', .8, True
    ob.modifiers.new('triangles', 'TRIANGULATE')
    for name in ('smooth', 'fewer', 'triangles'):
        bpy.ops.object.modifier_apply(modifier=name)
    ob.vertex_groups.clear()
    ob.data.shade_smooth()
    return ob


def unwrap(ob, clay, parts):
    """Cuts the skin into an upper and a lower half for the head, the trunk and each leg, and lays them flat."""
    me = ob.data
    co = points(me)
    face = np.empty(len(me.polygons) * 3, int)
    me.polygons.foreach_get('vertices', face)
    face = face.reshape(-1, 3)
    middle = co[face].mean(1)
    normal = np.cross(co[face[:, 1]] - co[face[:, 0]], co[face[:, 2]] - co[face[:, 0]])
    normal /= np.linalg.norm(normal, axis=1, keepdims=True) + 1e-12
    d = np.stack([sample(clay, parts[k], middle) for k in ('body', 'leg', 'arm')], 1)
    part = d.argmin(1)
    inside = (sample(clay, parts['skin'], middle) < -.006) & (middle[:, 1] < -.15)       # the mouth
    label = part * 2 + (part > 0) * (middle[:, 0] > 0) * 10 + (part == 0) * (middle[:, 1] < -.21) * 20
    edges = np.sort(np.concatenate([face[:, [0, 1]], face[:, [1, 2]], face[:, [2, 0]]]), 1)
    ids = np.tile(np.arange(len(face)), 3)
    key = edges[:, 0].astype(np.int64) * len(co) + edges[:, 1]
    order = np.argsort(key, kind='stable')
    same = key[order][1:] == key[order][:-1]
    a, b = ids[order][:-1][same], ids[order][1:][same]
    score = np.where(normal[:, 2] > 0, 1.0, -1.0)
    for _ in range(14):     # tidy the border between above and below
        total = score.copy() * .5
        np.add.at(total, a, score[b])
        np.add.at(total, b, score[a])
        score = np.clip(total, -1, 1)
    label = np.where(inside, 40 + 2 * (middle[:, 2] < frog_body.mouth(middle[:, 1])), label + (score > 0))
    for _ in range(4):
        votes = np.zeros((len(face), label.max() + 1), np.int16)
        votes[np.arange(len(face)), label] = 1
        np.add.at(votes, (a, label[b]), 1)
        np.add.at(votes, (b, label[a]), 1)
        label = votes.argmax(1)
    cut = set(key[order][1:][same][label[a] != label[b]].tolist())
    seam = np.array([min(e.vertices) * len(co) + max(e.vertices) in cut for e in me.edges])
    me.edges.foreach_set('use_seam', seam)
    me.uv_layers.new(name='UVMap')
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.unwrap(method='CONFORMAL', margin=.004)
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode='OBJECT')
    # The face deserves more of the picture.
    uv = np.empty(len(me.loops) * 2)
    me.uv_layers[0].data.foreach_get('uv', uv)
    uv = uv.reshape(-1, 3, 2)
    head = (label >= 20) & (label < 40)
    uv[head] *= 1.45
    uv[head] += 3
    uv[label >= 40] = uv[label >= 40] * .7 + 6
    me.uv_layers[0].data.foreach_set('uv', uv.ravel())
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.pack_islands(margin=.004, rotate=True)
    bpy.ops.object.mode_set(mode='OBJECT')
    me.uv_layers[0].data.foreach_get('uv', uv.reshape(-1))
    return face, uv


def spread(me, face, uv, size):
    """Position, direction and chart of the skin at every pixel of the picture."""
    co = points(me)
    vn = np.empty(len(me.vertices) * 3, np.float32)
    me.vertices.foreach_get('normal', vn)
    vn = vn.reshape(-1, 3)
    place = np.zeros((size, size, 3), np.float32)
    way = np.zeros((size, size, 3), np.float32)
    seen = np.zeros((size, size), bool)
    t = uv * size - .5
    low = np.floor(t.min(1)).astype(int) - 2
    high = np.ceil(t.max(1)).astype(int) + 2
    extent = (high - low + 1).max(1)
    det = (t[:, 1, 0] - t[:, 0, 0]) * (t[:, 2, 1] - t[:, 0, 1]) - (t[:, 2, 0] - t[:, 0, 0]) * (t[:, 1, 1] - t[:, 0, 1])
    det = np.where(np.abs(det) < 1e-9, 1e-9, det)
    for slack in (1.2, 0.0):    # first a wide edge around every piece, then the pieces themselves
        for box in np.unique(np.minimum(((extent + 7) // 8) * 8, size)):
            pick = np.nonzero(np.minimum(((extent + 7) // 8) * 8, size) == box)[0]
            gx, gy = np.meshgrid(np.arange(box), np.arange(box), indexing='ij')
            for part in np.array_split(pick, max(1, len(pick) * box * box // 4_000_000 + 1)):
                X = low[part, 0][:, None] + gx.ravel()
                Y = low[part, 1][:, None] + gy.ravel()
                q = t[part]
                b1 = ((X - q[:, 0, 0, None]) * (q[:, 2, 1] - q[:, 0, 1])[:, None] - (q[:, 2, 0] - q[:, 0, 0])[:, None] * (Y - q[:, 0, 1, None])) / det[part][:, None]
                b2 = ((q[:, 1, 0] - q[:, 0, 0])[:, None] * (Y - q[:, 0, 1, None]) - (X - q[:, 0, 0, None]) * (q[:, 1, 1] - q[:, 0, 1])[:, None]) / det[part][:, None]
                b0 = 1 - b1 - b2
                least = np.minimum(np.minimum(b0, b1), b2)
                edge = 1 / np.sqrt(np.abs(det[part]))[:, None]
                ok = (least >= -slack * 2 * edge - 1e-4) & (X >= 0) & (Y >= 0) & (X < size) & (Y < size)
                f, k = np.nonzero(ok)
                b = np.stack([b0[f, k], b1[f, k], b2[f, k]], 1)
                tri = face[part[f]]
                place[Y[f, k], X[f, k]] = (co[tri] * b[:, :, None]).sum(1)
                way[Y[f, k], X[f, k]] = (vn[tri] * b[:, :, None]).sum(1)
                seen[Y[f, k], X[f, k]] = True
    return place, way, seen


# ---------------------------------------------------------------- paint

def line_of(keys):
    return curve(keys)


STRIPE = curve([(-.500, .020), (-.470, .025), (-.420, .036), (-.362, .040), (-.300, .034), (-.250, .020), (-.200, .004), (-.120, -.006), (0, -.020),
                (.120, -.020), (.200, -.008), (.236, .020), (.262, .034), (.290, .012), (.330, -.004), (.500, 0)])
STRIPE_HALF = curve([(-.500, .0), (-.474, .0045), (-.420, .0085), (-.330, .0160), (-.262, .0195), (-.200, .0150), (-.120, .0105), (0, .0085), (.150, .0075),
                     (.236, .0085), (.262, .0065), (.300, .0055), (.380, 0), (.5, 0)])


def paint(p, n, clay, shape, parts, look):
    """Colour (0-255), relief (in body lengths) and roughness for points on the skin."""
    m = shape.m
    q = np.stack([np.abs(p[:, 0]), p[:, 1], p[:, 2]], 1)
    x, y, z = q.T
    n = n / (np.linalg.norm(n, axis=1, keepdims=True) + 1e-9)
    body, leg, arm = (sample(clay, parts[k], p) for k in ('body', 'leg', 'arm'))
    on_limb = smooth(-.018, .010, body - np.minimum(leg, arm))
    col = lambda name: np.array(look[name], np.float32)
    mix = lambda a, b, t: a + (b - a) * np.asarray(t)[:, None]
    big, mid, fine = cloud(p, .16, 1), cloud(p, .045, 11), cloud(p, .012, 21, 3)
    ragged = .0035 * mid + .0022 * fine

    green = mix(np.tile(col('back'), (len(p), 1)), col('back_dark'), np.clip(.30 + .55 * big + .30 * mid, 0, 1) * .75)
    green = mix(green, col('back_light'), np.clip(smooth(.75, .10, n[:, 2]) * .65 + .25 * fine, 0, 1))
    spots = grains(p, .055, 5)
    green = mix(green, col('back_dark') * .55, look['spots'] * smooth(.20, .13, spots) * smooth(0, .4, mid))

    # The trunk: green above the stripe, cream below it.
    line, half = STRIPE(y), STRIPE_HALF(y)
    away = z - line + ragged
    lip = frog_body.mouth(y)
    on_head = 1 - smooth(-.235, -.195, y)
    cream = mix(np.tile(col('flank'), (len(p), 1)), col('belly'), smooth(-.030, -.085, z + .010 * mid))
    cream = mix(cream, col('throat'), smooth(-.12, -.25, y) * smooth(.0, -.75, n[:, 2]) * (.75 + .25 * mid))
    cream = mix(cream, cream * vec(.72, .64, .55), np.clip(smooth(.05, .55, mid + .4 * fine), 0, 1) * smooth(-.090, -.035, z) * .55)
    below_head = smooth(lip - .001, lip + .001, z + .15 * ragged)       # green down to the mouth
    behind = smooth(-half - .004, -half + .001, away)
    above = on_head * below_head + (1 - on_head) * behind
    trunk = mix(cream, green, above)
    pale = np.exp(-((z - lip - .006) / .0050) ** 2) * on_head * below_head * smooth(-.225, -.28, y)
    trunk = mix(trunk, mix(green, col('stripe_edge'), np.full(len(p), .62)), pale * .85)
    side = smooth(.93, .80, np.abs(n[:, 2])) * smooth(.012, .030, x)
    strong = side * smooth(.0015, .0035, half) * (1 if look['dark_stripe'] else .75 * smooth(-.20, -.12, y))
    edge = smooth(half + .0085, half + .0060, away) * smooth(half - .001, half + .0015, away)
    trunk = mix(trunk, col('stripe_edge'), edge * strong * .80 * smooth(-.33, -.28, y))
    if look['sides']:
        ground, bar, count = look['sides']
        area = smooth(-.10, -.05, y) * smooth(.36, .30, y) * smooth(-half - .002, -half - .008, away) * smooth(-.075, -.050, z + .006 * mid)
        bars = smooth(.55, .85, np.sin((y + .25 * z) * count * 2 * np.pi) + .25 * mid)
        trunk = mix(trunk, mix(np.tile(np.array(ground, np.float32), (len(p), 1)), np.array(bar, np.float32), bars), area)
    dark = smooth(half + .0012, half - .0016, np.abs(away)) * look['dark_stripe']
    stripe = mix(np.tile(col('stripe'), (len(p), 1)), col('stripe') * 1.9, np.clip(.35 + .7 * fine, 0, 1) * .55)
    trunk = mix(trunk, stripe, dark * strong * .97)
    # The ear, a round drum inside the stripe.
    ear = np.sqrt(((y + .282) / .0190) ** 2 + ((z - .024) / .0190) ** 2)
    trunk = mix(trunk, col('stripe') * 1.9 + vec(26, 18, 10), smooth(1.05, .85, ear) * strong * .75 * look['dark_stripe'])

    # Legs: green on the outside, flesh underneath with a pale edge.
    turn = n[:, 2] + .16 * mid + .10 * fine
    under = mix(np.tile(col('under'), (len(p), 1)), col('belly'), np.clip(.35 + .5 * big, 0, 1))
    under = mix(under, under * vec(.86, .74, .62), np.clip(.5 * fine + .5 * mid, 0, 1))
    limb = mix(under, green, smooth(-.22, -.02, turn))
    if look['bars']:
        one, two, count = look['bars']
        hip, knee = shape.leg[0], shape.leg[1]
        part = ((q - hip) @ norm(knee - hip)) / m['thigh']
        bars = smooth(-.1, .25, np.sin(part * count * 2 * np.pi) + .5 * mid)
        inner = mix(np.tile(np.array(one, np.float32), (len(p), 1)), np.array(two, np.float32), bars)
        limb = mix(limb, inner, smooth(.70, .30, turn) * smooth(1.05, .95, part) * smooth(-.02, .05, part) * (leg < arm))
    limb = mix(limb, col('stripe_edge'), np.exp(-((turn + .15) / .10) ** 2) * .55)
    ankle, foot = shape.leg[3], shape.foot
    wrist, hand = shape.arm[2], shape.hand
    tips = np.zeros(len(p))
    pads = np.full(len(p), 9.0)
    for start, way, digits in ((ankle, foot, shape.toes), (wrist, hand, shape.fingers)):
        close = leg < arm if start is ankle else arm <= leg
        tips = np.where(close, smooth(-.10, .07, (q - start) @ way), tips)
        for _, _, tip in digits:
            pads = np.minimum(pads, np.linalg.norm(q - tip, axis=1))
    outer = mix(np.tile(col('toes'), (len(p), 1)), col('back_dark') * .6 + col('toes') * .4, np.clip(.25 + .5 * mid, 0, 1) * smooth(.1, .7, n[:, 2]))
    limb = mix(limb, mix(under, outer, smooth(-.5, .2, turn)), tips)
    limb = mix(limb, col('pads'), smooth(m['pad'] * 1.5, m['pad'] * .9, pads) * .85)
    colour = mix(trunk, limb, on_limb)

    # Creases hold a little shade; grains catch a little light.
    small, coarse = grains(p, .0095, 31), grains(p, .0190, 41)
    bellied = np.clip((1 - above) * (1 - on_limb) + on_limb * smooth(.0, -.5, turn) * (1 - tips), 0, 1)
    relief = (.00042 * (1 - smooth(.10, .85, small)) * (1 - .8 * bellied) + .00150 * (1 - smooth(.15, .80, coarse)) * bellied
              + .00055 * cloud(p, .030, 51, 3) + .00016 * fine)
    folds = np.sin((x * .9 + z * .7 + .012 * mid) * 330) * bellied * smooth(-.12, .02, y) * smooth(-.105, -.050, z) * (1 - on_limb)
    relief = relief + .00045 * folds
    relief = relief * (1 - .75 * smooth(m['pad'] * 1.5, m['pad'] * .9, pads))
    shade = np.clip(1 - .07 * bellied * smooth(.45, .85, coarse) - .07 * smooth(.45, .85, small), 0, 1)
    shut = np.exp(-((z - lip) / .0028) ** 2) * on_head * smooth(-.225, -.255, y) * (1 - on_limb)
    colour = colour * shade[:, None] * (1 - .50 * shut)[:, None]
    nose = surface_point(clay, parts['skin'])
    colour = colour * (1 - .75 * np.exp(-(np.linalg.norm(q - nose, axis=1) / .0065) ** 2))[:, None]
    socket = np.linalg.norm(q - shape.eye, axis=1)
    colour = colour * (1 - .55 * smooth(m['eye_size'] * 1.10, m['eye_size'] * .98, socket))[:, None]
    rough = np.clip(.44 + .07 * fine + .10 * bellied - .06 * tips - .05 * dark * strong, .28, .72)
    # Inside the mouth: wet and pink, dark towards the throat.
    deep = smooth(-.0025, -.0085, sample(clay, parts['skin'], p)) * smooth(-.14, -.17, y)
    pink = np.array(look.get('mouth', (232, 138, 128)), np.float32) * (1 + .06 * mid + .05 * fine)[:, None]
    pink = pink * (1 - .72 * smooth(-.36, -.215, y))[:, None]
    colour, relief, rough = mix(colour, pink, deep), relief * (1 - .7 * deep), rough + (.32 + .40 * smooth(-.36, -.24, y) - rough) * deep
    return np.clip(colour, 0, 255), relief, rough


def surface_point(clay, skin):
    return frog_body.surface(clay, skin, (.018, -.440, .018), (.40, -.55, .22))


def to_linear(c):
    c = np.asarray(c, np.float32) / 255
    return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)


def picture(name, rgb, folder, colour=True, quality=93):
    """Stores 0-1 values (as displayed) as a JPEG and loads it."""
    size = rgb.shape[0]
    im = bpy.data.images.new(name, size, rgb.shape[1], alpha=False)
    im.colorspace_settings.name = 'sRGB' if colour else 'Non-Color'
    out = np.ones((size, rgb.shape[1], 4), np.float32)
    out[..., :3] = rgb
    im.pixels.foreach_set(out.ravel())
    path = os.path.join(folder, name + '.jpg')
    im.filepath_raw, im.file_format = path, 'JPEG'
    bpy.context.scene.render.image_settings.quality = quality
    im.save(quality=quality)
    bpy.data.images.remove(im)
    im = bpy.data.images.load(path)
    im.name = name
    im.colorspace_settings.name = 'sRGB' if colour else 'Non-Color'
    im.pack()
    return im


def relief_to_normals(height, place, seen, size):
    """Tangent-space normals from heights, with the true size of a pixel at each place."""
    out = np.zeros((size, size, 3), np.float32)
    for axis, k in ((1, 0), (0, 1)):
        before, after = np.roll(height, 1, axis), np.roll(height, -1, axis)
        far = np.linalg.norm(np.roll(place, -1, axis) - np.roll(place, 1, axis), axis=2)
        ok = np.roll(seen, 1, axis) & np.roll(seen, -1, axis) & seen & (far < .02) & (far > 1e-6)
        out[..., k] = np.where(ok, -(after - before) / np.maximum(far, 1e-5), 0)
    out[..., 2] = 1
    out /= np.linalg.norm(out, axis=2, keepdims=True)
    return out * .5 + .5


def fill(image, seen, rounds=10):
    """Lets colours run a little over the edge of each piece."""
    image, seen = image.copy(), seen.copy()
    for _ in range(rounds):
        total, count = np.zeros_like(image), np.zeros(seen.shape, np.float32)
        for axis in (0, 1):
            for step in (-1, 1):
                there = np.roll(seen, step, axis)
                total += np.roll(image, step, axis) * there[..., None]
                count += there
        new = ~seen & (count > 0)
        image[new] = total[new] / count[new][:, None]
        seen |= new
    image[~seen] = image[seen].mean(0)
    return image


def material(name, colour, rough, normal=None, metal=0.0):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    shader = nodes['Principled BSDF']
    shader.inputs['Metallic'].default_value = metal

    def image(im):
        node = nodes.new('ShaderNodeTexImage')
        node.image = im
        return node
    links.new(image(colour).outputs['Color'], shader.inputs['Base Color'])
    if isinstance(rough, float):
        shader.inputs['Roughness'].default_value = rough
    else:
        split = nodes.new('ShaderNodeSeparateColor')
        links.new(image(rough).outputs['Color'], split.inputs['Color'])
        links.new(split.outputs['Green'], shader.inputs['Roughness'])
        links.new(split.outputs['Blue'], shader.inputs['Metallic'])      # always 0; so the picture is exported as it is
    if normal:
        node = nodes.new('ShaderNodeNormalMap')
        links.new(image(normal).outputs['Color'], node.inputs['Color'])
        links.new(node.outputs['Normal'], shader.inputs['Normal'])
    return mat


def dress(ob, clay, shape, parts, look, folder, size=2048):
    face, uv = unwrap(ob, clay, parts)
    place, way, seen = spread(ob.data, face, uv, size)
    at = np.nonzero(seen)
    colour, relief, rough = paint(place[at].astype(float), way[at], clay, shape, parts, look)
    c = np.zeros((size, size, 3), np.float32)
    h, r = np.zeros((size, size), np.float32), np.zeros((size, size, 3), np.float32)
    c[at], h[at] = colour / 255, relief
    r[at] = np.stack([np.ones_like(rough), rough, np.zeros_like(rough)], 1)
    n = relief_to_normals(h, place, seen, size)
    ob.data.materials.append(material('skin', picture('skin', fill(c, seen), folder), picture('skin_rough', fill(r, seen), folder, False, 88),
                                      picture('skin_normal', fill(n, seen), folder, False)))
    return ob


# ---------------------------------------------------------------- eyes

def iris(look, folder, size=512):
    v, u = np.mgrid[0:size, 0:size].astype(np.float32) / (size - 1) * 2 - 1
    r, a = np.hypot(u, v), np.arctan2(v, u)
    p = np.stack([u, v, np.zeros_like(u)], -1).reshape(-1, 3).astype(float)
    veins = cloud(p, .075, 3, 4).reshape(size, size)
    net = grains(p * vec(1, 1, 1), .040, 7).reshape(size, size)
    rays = noise(np.stack([np.cos(a).ravel() * 7, np.sin(a).ravel() * 7, r.ravel() * 2.2], 1).astype(float), .55, 9).reshape(size, size)
    gold, brown = np.array(look['iris'], np.float32), np.array(look['iris_dark'], np.float32)
    t = np.clip(.62 + .55 * veins + .26 * rays - .45 * smooth(.35, .75, net), 0, 1)[..., None]
    c = brown + (gold - brown) * t
    c = c * (1.12 - .30 * smooth(.45, .95, r))[..., None]
    c = c * (1 - .28 * smooth(.0, .8, v))[..., None]                                    # the upper lid's shadow
    wide, high = look['pupil']
    ring = np.sqrt((u / wide) ** 2 + (v / high) ** 2 + .16 * (np.maximum(np.abs(u) * (wide > high), np.abs(v) * (high > wide)) / .5) ** 3)
    c = c + (np.array(look['rim'], np.float32) - c) * (np.exp(-((ring - 1.10) / .055) ** 2) * .60)[..., None]
    c = c * smooth(.965, 1.035, ring)[..., None] + np.array([5, 5, 6], np.float32) * (1 - smooth(.965, 1.035, ring))[..., None]
    c = c * (1 - .93 * smooth(.86, .985, r))[..., None]                                 # dark rim
    return picture('iris', np.clip(c, 0, 255) / 255, folder)


def eyeball(name, centre, gaze, radius, im_mat, across=40, rings=20):
    """A round eye, its iris laid flat on the side that looks out."""
    side = norm(np.cross(vec(0, 0, 1), gaze))
    up = np.cross(gaze, side)
    verts, uv, faces = [], [], []
    for i in range(rings + 1):
        a = np.pi * i / rings
        for j in range(across):
            b = 2 * np.pi * j / across
            w = gaze * np.cos(a) + (side * np.cos(b) + up * np.sin(b)) * np.sin(a)
            verts.append(centre + w * radius)
            k = min(np.sin(a), 1) if a < np.pi / 2 else 1
            uv.append((.5 + .5 * k * np.cos(b), .5 + .5 * k * np.sin(b)))
    for i in range(rings):
        for j in range(across):
            k = (j + 1) % across
            q = [i * across + j, (i + 1) * across + j, (i + 1) * across + k, i * across + k]
            faces.append([q[0], q[1], q[2]] if i == 0 else [q[0], q[1], q[3]] if i == rings - 1 else q)
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(v) for v in verts], [], faces)
    layer = me.uv_layers.new(name='UVMap')
    for loop in me.loops:
        layer.data[loop.index].uv = uv[loop.vertex_index]
    me.shade_smooth()
    me.materials.append(im_mat)
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    return ob
