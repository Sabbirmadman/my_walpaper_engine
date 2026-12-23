"""A mouth that opens: two lips, a hollow behind them and a tongue.

The head is sculpted with the lower jaw already open and folded shut afterwards, point by point. So the lips meet in one
fine line without sharing a single point. Behind and below the corner of the mouth the skin of the throat takes up the turn.
"""
import numpy as np

import bpy
import frog_skin
from frog_body import carve, curve, mouth as lip, norm, smooth, vec

CORNER = vec(0, -.236, float(lip(-.236)))        # the jaw turns about this line
OPEN = 35.0                                     # degrees that the jaw is open while it is sculpted
LIP = .015                                      # thickness of the lips
ANGLES = np.linspace(-70, 180, 1001)            # around the corner: 0 is ahead, 90 down, 180 back


def follows(angle):
    """How much of the jaw's turn a place takes, by its angle around the corner of the mouth."""
    return 1 - smooth(50, 150, angle)


OPENED = ANGLES + OPEN * follows(ANGLES)


def around(y, z):
    ahead, down = CORNER[1] - y, CORNER[2] - z
    return np.hypot(ahead, down), np.degrees(np.arctan2(down, ahead))


def shut(y, z):
    """Where a place of the open lower jaw is when the mouth is closed."""
    r, angle = around(y, z)
    a = np.radians(np.interp(angle, OPENED, ANGLES))
    return CORNER[1] - r * np.cos(a), CORNER[2] - r * np.sin(a)


def from_slit(y, z):
    return np.where(y < CORNER[1], np.abs(z - lip(y)) * .95, np.hypot(y - CORNER[1], z - CORNER[2]))


def hollow(body, x, y, z):
    """Distance to the space inside the closed mouth."""
    line = lip(np.minimum(y, CORNER[1]))
    x = np.abs(x)
    roof = .003 + .026 * (1 - smooth(.030, .078, x)) * smooth(-.49, -.42, y)        # it arches between the eyes
    d = np.maximum(body + LIP, np.maximum(z - line - roof, line - .020 - z))
    return np.maximum(d, y + .205)


def open_up(clay, body):
    """The trunk with its mouth open."""
    where, x, y, z = clay.box((-1, -.56, -1), (.24, -.02, 1))
    x, y, z = np.broadcast_arrays(x, y, z)
    shape = x.shape
    x, y, z = (q.ravel().astype(float) for q in (x, y, z))

    def flesh(y, z):
        b = frog_skin.sample(clay, body, np.stack([x, y, z], 1))
        return carve(carve(b, hollow(b, x, y, z), .008), from_slit(y, z), .007)
    above = np.where(y < CORNER[1], z >= lip(y), z >= CORNER[2])
    yy, zz = shut(y, z)
    gap = ~above & (yy < CORNER[1]) & (zz > lip(yy))
    d = np.where(above, flesh(y, z), np.where(gap, np.minimum(from_slit(y, z), from_slit(yy, zz)), flesh(yy, zz)))
    out = body.copy()
    out[where] = d.reshape(shape)
    return out


def close_up(clay, parts, co):
    """Shuts the mouth of the finished surface. Returns the points and how much each one belongs to the lower jaw."""
    y, z = co[:, 1], co[:, 2]
    trunk = smooth(-.012, .004, np.minimum(*(frog_skin.sample(clay, parts[k], co) for k in ('leg', 'arm')))
                   - frog_skin.sample(clay, parts['open_body'], co))
    r, angle = around(y, z)
    line = np.degrees(np.arctan2(CORNER[2] - lip(CORNER[1] - r), np.maximum(r, 1e-6)))
    lower = angle > line + OPEN / 2
    yy, zz = shut(y, z)
    front = yy < CORNER[1] - .004
    zz = np.where(front, np.minimum(zz, lip(yy) - .0002), zz)
    up = np.where(y < CORNER[1] - .004, np.maximum(z, lip(y) + .0002), z)
    out = co.copy()
    out[:, 1] += np.where(lower, yy - y, 0) * trunk
    out[:, 2] += np.where(lower, zz - z, up - z) * trunk
    return out, follows(around(yy, zz)[1]) * lower * trunk


# ---------------------------------------------------------------- the tongue

ROOT, LONG = -.450, .165            # it grows from the front of the lower jaw and lies backwards
WIDE = curve([(0, .028), (.25, .042), (.55, .054), (.80, .056), (.94, .046), (1, .022)])
THICK = curve([(0, .0130), (.3, .0145), (.7, .0135), (.92, .0105), (1, .0040)])


def tongue_at(t):
    y = ROOT + LONG * np.asarray(t, float)
    return np.stack([np.zeros_like(y), y, lip(y) - .0095], -1)


def tongue(look, folder, rings=30, around_=28):
    """The tongue as a piece of its own, and where each of its points lies along it."""
    t = np.linspace(0, 1, rings) ** .9
    a = np.linspace(0, 2 * np.pi, around_, endpoint=False)
    co, uv, along = [], [], []
    for i, k in enumerate(t):
        x = WIDE(k) * np.cos(a)
        z = THICK(k) * np.sign(np.sin(a)) * np.abs(np.sin(a)) ** .8
        notch = .020 * np.exp(-(x / .013) ** 2) * smooth(.72, 1, k)          # two lobes at the end
        p = tongue_at(k) + np.stack([x, -notch, z - .003 * np.exp(-(x / .006) ** 2) * (z > 0) * smooth(0, .3, k)], 1)
        co.append(p)
        uv.append(np.stack([.25 + .23 * np.cos(a) + .5 * (np.sin(a) < 0), np.full_like(a, .02 + .96 * k)], 1))
        along.append(np.full(around_, k))
    faces = [[i * around_ + j, i * around_ + (j + 1) % around_, (i + 1) * around_ + (j + 1) % around_, (i + 1) * around_ + j]
             for i in range(rings - 1) for j in range(around_)]
    co, uv, along = np.concatenate(co), np.concatenate(uv), np.concatenate(along)
    n = len(co)
    co = np.concatenate([co, tongue_at([0.0, 1.0])])
    co[-1, 1] -= .010
    uv, along = np.concatenate([uv, [[.25, .01], [.25, .99]]]), np.r_[along, 0, 1]
    for j in range(around_):
        faces.append([n, (j + 1) % around_, j])
        faces.append([n + 1, (rings - 1) * around_ + j, (rings - 1) * around_ + (j + 1) % around_])
    me = bpy.data.meshes.new('tongue')
    me.from_pydata(co.tolist(), [], [f[::-1] for f in faces])
    layer = me.uv_layers.new(name='UVMap')
    for loop in me.loops:
        layer.data[loop.index].uv = uv[loop.vertex_index]
    me.shade_smooth()
    # Wet, pink, with fine buds.
    size = 512
    v, u = np.mgrid[0:size, 0:size] / (size - 1)
    p = np.stack([u.ravel() * .4, v.ravel() * .4, np.zeros(size * size)], 1)
    soft, buds = frog_skin.cloud(p, .06, 3), frog_skin.grains(p, .012, 9)
    pink = np.array(look.get('tongue', (236, 124, 122)), np.float32)
    c = pink * (1 + .07 * soft - .16 * smooth(.35, .8, buds))[:, None]
    c = np.clip(c + (vec(214, 84, 92) - pink) * (.5 * smooth(.45, .0, v.ravel()))[:, None], 0, 255) / 255
    relief = frog_skin.relief_to_normals((.0011 * (1 - smooth(.15, .8, buds))).reshape(size, size).astype(np.float32),
                                         p.reshape(size, size, 3).astype(np.float32), np.ones((size, size), bool), size)
    r = np.clip(.30 + .05 * soft, .2, .4)
    rough = np.stack([np.ones_like(r), r, np.zeros_like(r)], 1)
    me.materials.append(frog_skin.material('tongue', frog_skin.picture('tongue', c.reshape(size, size, 3), folder),
                                           frog_skin.picture('tongue_rough', rough.reshape(size, size, 3), folder, False, 88),
                                           frog_skin.picture('tongue_normal', relief, folder, False)))
    ob = bpy.data.objects.new('tongue', me)
    bpy.context.scene.collection.objects.link(ob)
    # Each point follows the two nearest of the five bones.
    x = np.clip(along * 5 - .5, 0, 4)
    i = np.minimum(x.astype(int), 3)
    w = np.zeros((len(co), 5))
    w[np.arange(len(co)), i] = 1 - (x - i)
    w[np.arange(len(co)), i + 1] += x - i
    return ob, w
