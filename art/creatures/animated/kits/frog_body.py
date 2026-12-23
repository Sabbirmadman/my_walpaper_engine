"""Sculpts the body of a frog from a list of measurements.

All lengths are parts of the body length (snout to vent = 1), so that the same code makes any frog.
The body lies along Y with the snout at -0.5 and the vent at +0.5. The legs are spread and half bent, which is
the pose in which skin follows a skeleton best. Only the left half (x > 0) is sculpted; the other half mirrors it.
"""
import numpy as np


def vec(*p):
    return np.array(p, float)


def norm(v):
    return v / max(1e-12, np.linalg.norm(v))


def smooth(a, b, x):
    t = np.clip((np.asarray(x, float) - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def curve(keys):
    """Smooth curve through (x, value) keys that never swings past them."""
    t, v = np.array(sorted(keys), float).T
    h, d = np.diff(t), np.diff(v) / np.diff(t)
    m = np.zeros_like(v)
    m[0], m[-1] = d[0], d[-1]
    for i in range(1, len(t) - 1):
        if d[i - 1] * d[i] > 0:
            a, b = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (a + b) / (a / d[i - 1] + b / d[i])

    def at(x):
        x = np.clip(x, t[0], t[-1])
        i = np.clip(np.searchsorted(t, x, 'right') - 1, 0, len(t) - 2)
        s = (x - t[i]) / h[i]
        return ((1 + 2 * s) * (1 - s) ** 2 * v[i] + s * (1 - s) ** 2 * h[i] * m[i]
                + s * s * (3 - 2 * s) * v[i + 1] + s * s * (s - 1) * h[i] * m[i + 1])
    return at


def blend(a, b, k):
    """Joins two shapes with a soft crease of size k."""
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * k * .25


def carve(a, b, k):
    return -blend(-a, b, k)


def turned(v, degrees):
    a = np.radians(degrees)
    return vec(v[0] * np.cos(a) - v[1] * np.sin(a), v[0] * np.sin(a) + v[1] * np.cos(a), v[2])


# ---------------------------------------------------------------- measurements

TREE_FROG = {       # European tree frog, Hyla arborea, measured from photographs
    'name': 'Hyla arborea',
    # Joints of the left legs: start, then the way and the length of each bone.
    'hip': (.060, .385, -.004), 'thigh': .455, 'shin': .465, 'tarsus': .265,
    'shoulder': (.122, -.150, -.040), 'upper_arm': .195, 'forearm': .205,
    'palm': .058, 'sole': .115,
    # Fingers and toes: angle from the middle of the hand, length beyond the palm.
    'fingers': [(-46, .100), (-17, .130), (10, .172), (38, .140)],
    'toes': [(-40, .085), (-22, .140), (-7, .215), (8, .285), (25, .215)],
    'finger': .0125, 'toe': .0120, 'pad': .0235, 'web': .46,
    # Half width, top, bottom and height of the widest line, from snout to vent.
    'width': [(-.500, 0), (-.490, .050), (-.462, .088), (-.420, .117), (-.365, .143), (-.300, .163), (-.235, .170), (-.170, .163), (-.100, .166),
              (0, .192), (.090, .197), (.180, .180), (.270, .148), (.350, .118), (.430, .088), (.478, .058), (.500, 0)],
    'top': [(-.500, 0), (-.490, .030), (-.462, .056), (-.420, .070), (-.365, .081), (-.300, .089), (-.235, .094), (-.150, .101), (-.050, .110),
            (.060, .116), (.130, .113), (.220, .094), (.320, .069), (.420, .046), (.478, .029), (.500, 0)],
    'bottom': [(-.500, 0), (-.490, .030), (-.462, .048), (-.420, .060), (-.365, .071), (-.300, .078), (-.235, .087), (-.150, .097), (-.050, .117),
               (.060, .130), (.150, .124), (.250, .101), (.340, .076), (.420, .055), (.478, .035), (.500, 0)],
    'middle': [(-.500, .002), (-.400, -.006), (-.300, -.014), (-.150, -.020), (.100, -.022), (.300, -.008), (.500, .004)],
    'thigh_shape': [(0, .070, .070), (.12, .079, .076), (.35, .078, .070), (.62, .064, .056), (.85, .045, .041), (1, .036, .034)],
    'shin_shape': [(0, .036, .034), (.12, .043, .040), (.32, .051, .046), (.58, .042, .038), (.82, .028, .026), (1, .0245, .0235)],
    'tarsus_shape': [(0, .0245, .0235), (.15, .0235, .0205), (.5, .0215, .0185), (1, .0260, .0165)],
    'upper_shape': [(0, .046, .046), (.35, .039, .038), (.75, .032, .031), (1, .031, .030)],
    'fore_shape': [(0, .031, .030), (.28, .041, .037), (.60, .035, .031), (.88, .023, .021), (1, .0225, .0185)],
    'eye': (.1130, -.3620, .0400), 'eye_size': .0540, 'gaze': (.90, -.40, .10), 'brow': .0075,
    'tongue': 1.15,     # length when it shoots out, 1 = at rest
}


RED_EYED_FROG = {**TREE_FROG,       # red-eyed tree frog, Agalychnis callidryas: slim, big eyes, long thin legs
    'tongue': 1.7,      # its family throws a longer tongue
    'name': 'Agalychnis callidryas',
    'hip': (.050, .392, -.004), 'thigh': .490, 'shin': .515, 'tarsus': .300,
    'shoulder': (.110, -.140, -.036), 'upper_arm': .215, 'forearm': .245, 'palm': .064, 'sole': .120,
    'fingers': [(-46, .110), (-17, .145), (10, .190), (38, .155)],
    'pad': .0250, 'web': .55,
    'width': [(-.500, 0), (-.490, .056), (-.462, .094), (-.420, .122), (-.365, .146), (-.300, .160), (-.235, .160), (-.170, .148), (-.100, .144),
              (0, .156), (.090, .156), (.180, .140), (.270, .116), (.350, .096), (.430, .076), (.478, .052), (.500, 0)],
    'bottom': [(-.500, 0), (-.490, .030), (-.462, .048), (-.420, .060), (-.365, .071), (-.300, .078), (-.235, .084), (-.150, .090), (-.050, .102),
               (.060, .108), (.150, .102), (.250, .086), (.340, .068), (.420, .052), (.478, .034), (.500, 0)],
    'thigh_shape': [(0, .056, .058), (.12, .062, .060), (.35, .059, .053), (.62, .049, .043), (.85, .036, .033), (1, .030, .029)],
    'shin_shape': [(0, .030, .029), (.12, .035, .033), (.32, .040, .037), (.58, .034, .031), (.82, .024, .022), (1, .0215, .0205)],
    'tarsus_shape': [(0, .0215, .0205), (.15, .0205, .0180), (.5, .0190, .0165), (1, .0240, .0155)],
    'upper_shape': [(0, .038, .038), (.35, .032, .031), (.75, .027, .026), (1, .026, .025)],
    'fore_shape': [(0, .026, .025), (.28, .033, .030), (.60, .028, .026), (.88, .020, .0185), (1, .0205, .0170)],
    'eye': (.1120, -.3560, .0480), 'eye_size': .0650, 'gaze': (.90, -.38, .12), 'brow': .0070,
}


class Shape:
    """Where everything is, worked out from the measurements."""

    def __init__(self, m):
        self.m = m
        thigh, shin, tarsus = norm(vec(.93, -.36, 0)), norm(vec(.80, .60, 0)), norm(vec(.95, -.30, 0))
        upper, fore, hand = norm(vec(.85, .50, 0)), norm(vec(.76, -.65, 0)), norm(vec(.74, -.67, 0))
        foot = norm(vec(.97, -.24, 0))
        hip, shoulder = vec(*m['hip']), vec(*m['shoulder'])
        knee = hip + thigh * m['thigh']
        heel = knee + shin * m['shin']
        ankle = heel + tarsus * m['tarsus']
        elbow = shoulder + upper * m['upper_arm']
        wrist = elbow + fore * m['forearm']
        self.leg = [hip, knee, heel, ankle]
        self.arm = [shoulder, elbow, wrist]
        if 'leg_joints' in m:       # a body that was made elsewhere, in its own pose
            self.leg = [vec(*p) for p in m['leg_joints']]
            self.arm = [vec(*p) for p in m['arm_joints']]
            foot, hand = norm(vec(*m['foot_way'])), norm(vec(*m['hand_way']))
            ankle, wrist = self.leg[-1], self.arm[-1]
        self.foot, self.hand = foot, hand
        self.toes = self.digits(ankle, foot, m['sole'], m['toes'], .024)
        self.fingers = self.digits(wrist, hand, m['palm'], m['fingers'], .020)
        if 'toe_points' in m:
            self.toes, self.fingers = ([tuple(vec(*p) for p in digit) for digit in m[k]] for k in ('toe_points', 'finger_points'))
        self.eye, self.gaze = vec(*m['eye']), norm(vec(*m['gaze']))

    @staticmethod
    def digits(start, way, palm, digits, wide):
        out = []
        n = len(digits)
        for j, (angle, length) in enumerate(digits):
            k = (j - (n - 1) / 2) / ((n - 1) / 2)           # -1 on the inside, 1 on the outside
            root = start + way * palm * (1 - .28 * k * k) + turned(way, 90) * wide * k
            tip = root + turned(way, angle) * length
            out.append((root, root + (tip - root) * .52, tip))
        return out


# ---------------------------------------------------------------- the sculpture

class Clay:
    """Distance to the surface on a grid over the left half of the frog."""

    def __init__(self, low, high, step):
        self.step = step
        self.low = np.floor(np.asarray(low) / step) * step
        self.count = np.ceil((np.asarray(high) - self.low) / step).astype(int) + 1
        self.axes = [self.low[i] + step * np.arange(self.count[i]) for i in range(3)]
        self.d = np.full(self.count, .2, np.float32)

    def box(self, low, high):
        s = []
        for i in range(3):
            a = int(np.clip((low[i] - self.low[i]) // self.step, 0, self.count[i]))
            b = int(np.clip((high[i] - self.low[i]) // self.step + 2, 0, self.count[i]))
            s.append(slice(a, b))
        x, y, z = (self.axes[i][s[i]].astype(np.float32) for i in range(3))
        return tuple(s), x[:, None, None], y[None, :, None], z[None, None, :]


def ellipsoid(x, y, z, centre, axes, sizes):
    p = [((x - centre[0]) * a[0] + (y - centre[1]) * a[1] + (z - centre[2]) * a[2]) for a in axes]
    k0 = np.sqrt(sum((q / r) ** 2 for q, r in zip(p, sizes)))
    k1 = np.sqrt(sum((q / (r * r)) ** 2 for q, r in zip(p, sizes)))
    return k0 * (k0 - 1) / np.maximum(k1, 1e-6)


def tube(clay, points, sizes, pad=.045):
    """Distance to a limb: points along it with their half width and half height."""
    points, sizes = np.asarray(points, float), np.asarray(sizes, float)
    big = sizes.max() + pad
    where, x, y, z = clay.box(points.min(0) - big, points.max(0) + big)
    best = None
    for a, b, ra, rb in zip(points, points[1:], sizes, sizes[1:]):
        e = b - a
        long = np.linalg.norm(e)
        e = e / long
        side = norm(np.cross(vec(0, 0, 1), e))
        up = np.cross(e, side)
        px, py, pz = x - a[0], y - a[1], z - a[2]
        t = np.clip((px * e[0] + py * e[1] + pz * e[2]) / long, 0, 1)
        qx, qy, qz = px - t * long * e[0], py - t * long * e[1], pz - t * long * e[2]
        u = qx * side[0] + qy * side[1] + qz * side[2]
        v = qx * up[0] + qy * up[1] + qz * up[2]
        w = qx * e[0] + qy * e[1] + qz * e[2]
        r0, r1 = ra[0] + (rb[0] - ra[0]) * t, ra[1] + (rb[1] - ra[1]) * t
        re = np.minimum(r0, r1)
        k0 = np.sqrt((u / r0) ** 2 + (v / r1) ** 2 + (w / re) ** 2)
        k1 = np.sqrt((u / r0 ** 2) ** 2 + (v / r1 ** 2) ** 2 + (w / re ** 2) ** 2)
        d = np.where(k0 < 1e-3, -re, k0 * (k0 - 1) / np.maximum(k1, 1e-6))
        best = d if best is None else np.minimum(best, d)
    return where, best


def bone(clay, a, b, shape, bow=(0, 0, 0), pad=.045):
    """Distance to one round piece of a limb from a to b. shape: (part of the way, half width, half height)."""
    a, b, bow = (np.asarray(p, float) for p in (a, b, bow))
    keys = np.array(shape, float)
    ts = np.linspace(0, 1, 97)
    wide, high = (curve(list(zip(keys[:, 0], keys[:, i])))(ts) for i in (1, 2))
    big = keys[:, 1:].max() + np.abs(bow).max() + pad
    where, x, y, z = clay.box(np.minimum(a, b) - big, np.maximum(a, b) + big)
    e = b - a
    long = np.linalg.norm(e)
    e = e / long
    side = norm(np.cross(vec(0, 0, 1), e))
    up = np.cross(e, side)
    px, py, pz = x - a[0], y - a[1], z - a[2]
    far = px * e[0] + py * e[1] + pz * e[2]
    t = np.clip(far / long, 0, 1)
    arch = np.sin(np.pi * t)
    u = px * side[0] + py * side[1] + pz * side[2] - arch * (bow @ side)
    v = px * up[0] + py * up[1] + pz * up[2] - arch * (bow @ up)
    w = far - t * long
    r0, r1 = np.interp(t, ts, wide), np.interp(t, ts, high)
    re = np.minimum(r0, r1)
    k0 = np.sqrt((u / r0) ** 2 + (v / r1) ** 2 + (w / re) ** 2)
    k1 = np.sqrt((u / r0 ** 2) ** 2 + (v / r1 ** 2) ** 2 + (w / re ** 2) ** 2)
    return where, np.where(k0 < 1e-3, -re, k0 * (k0 - 1) / np.maximum(k1, 1e-6)).astype(np.float32)


def surface(clay, d, start, way, far=.12):
    """Where a line from inside the body comes out of it."""
    t = np.linspace(0, far, 400)
    p = np.asarray(start) + norm(np.asarray(way, float)) * t[:, None]
    i = np.clip(((p - clay.low) / clay.step).round().astype(int), 0, clay.count - 1)
    out = np.nonzero(d[tuple(i.T)] > 0)[0]
    return p[out[0]] if len(out) else p[-1]


def torso(clay, m, x, y, z):
    square = lambda name: curve([(a, b * b) for a, b in m[name]])
    yy = np.clip(y, -.4999, .4999)
    w = np.sqrt(np.maximum(square('width')(yy), 1e-7))
    top = np.sqrt(np.maximum(square('top')(yy), 1e-7))
    low = np.sqrt(np.maximum(square('bottom')(yy), 1e-7))
    mid = curve(m['middle'])(yy)
    power = 2.0 + .55 * smooth(-.18, -.33, y) * smooth(-.50, -.44, y)      # the head is boxier than the back
    zz = z - mid
    h = np.where(zz > 0, top - mid, low + mid)
    f = ((np.abs(x) / w) ** power + (np.abs(zz) / h) ** power) ** (1 / power)
    over = np.abs(y) - .4999
    g = np.gradient(f.astype(np.float32), clay.step)
    across = np.sqrt(g[0] ** 2 + g[2] ** 2)
    slope = np.hypot(across, np.minimum(np.abs(g[1]), 1.2 * across + 25))   # the very tip of the snout is steep
    d = (f - 1) / np.maximum(slope, 1.5)
    return np.where(over > 0, np.maximum(d, over), np.clip(d, -.2, .2)).astype(np.float32)


def sculpt(m, step=.0040):
    """Returns the grid and, for each part, the distance to that part alone. `open` is the whole frog with its mouth open."""
    s = Shape(m)
    far = max(p[2][0] for p in s.toes) + .06
    front = min(-.53, min(p[2][1] for p in s.fingers) - .05)
    clay = Clay((-3 * step, front, -.235), (far, max(.54, s.leg[2][1] + .07), .16), step)
    where, x, y, z = clay.box((-1, -.56, -1), (.30, .56, 1))
    body = np.full(clay.count, .2, np.float32)
    trunk = torso(clay, m, x, y, z)

    # The skull: ridges from nostril to eye, the eye sockets, cheeks and the jaw.
    eye, gaze, r = s.eye, s.gaze, m['eye_size']
    ridge = [(vec(.052, -.470, .030), .012), (vec(.074, -.435, .043), .013), (vec(.092, -.405, .052), .013)]
    _, ridge_d = tube(clay, [p for p, _ in ridge], [(q, q) for _, q in ridge])
    full = np.full(clay.count, .2, np.float32)
    full[_] = ridge_d
    trunk = blend(trunk, full[where], .030)
    side = norm(np.cross(vec(0, 0, 1), gaze))
    up = np.cross(gaze, side)
    socket = ellipsoid(x, y, z, eye - gaze * .010 + vec(0, .004, .003), (gaze, side, up), (r + .004, r + m['brow'] + .006, r + m['brow']))
    trunk = blend(trunk, socket, .034)
    # Fold of skin over the ear, from the eye to the shoulder.
    fold = [(vec(.140, -.305, .032), .010), (vec(.158, -.262, .026), .011), (vec(.163, -.215, .006), .011), (vec(.160, -.175, -.020), .010)]
    q, fold_d = tube(clay, [p for p, _ in fold], [(a, a) for _, a in fold])
    full[:] = .2
    full[q] = fold_d
    trunk = blend(trunk, full[where], .026)
    # Hip bones and the muscle beside the spine.
    for a, b, size in ((vec(.045, .060, .088), vec(.058, .310, .046), .014),):
        q, d = tube(clay, [a, (a + b) / 2 + vec(.004, 0, .004), b], [(size, size)] * 3)
        full[:] = .2
        full[q] = d
        trunk = blend(trunk, full[where], .050)
    body[where] = trunk

    # Legs.
    def limb(*pieces, k=.012):
        out = np.full(clay.count, .2, np.float32)
        for piece in pieces:
            q, d = bone(clay, *piece)
            out[q] = blend(out[q], d.astype(np.float32), k)
        return out

    hip, knee, heel, ankle = s.leg
    leg = limb((hip, knee, m['thigh_shape'], (.004, .012, 0)), (knee, heel, m['shin_shape'], (-.004, .006, 0)),
               (heel, ankle, m['tarsus_shape']), k=.040)
    shoulder, elbow, wrist = s.arm
    arm = limb((shoulder, elbow, m['upper_shape']), (elbow, wrist, m['fore_shape'], (.003, .004, 0)), k=.034)

    def hand(start, way, palm, digits, thick, flat):
        out = np.full(clay.count, .2, np.float32)
        ends = [a for a, _, _ in digits]
        for a, b, c in digits:
            length = np.linalg.norm(c - a)
            # Slim between the knuckles.
            t = np.linspace(0, 1, 17)
            slim = thick * (1.12 - .24 * t) * (1 + .13 * np.exp(-((t - .40) / .10) ** 2) + .10 * np.exp(-((t - .74) / .09) ** 2))
            q, d = bone(clay, a, c, np.stack([t, slim, slim * .86], 1), pad=.03)
            out[q] = blend(out[q], d, .007)
            root = start + (a - start) * .10
            q, d = bone(clay, root, a, [(0, thick * 1.25, flat), (.5, thick * 1.35, flat * .95), (1, thick * 1.12, thick * .96)], pad=.03)
            out[q] = blend(out[q], d, .016)
            # The sticky disc.
            e = norm(c - a)
            size = m['pad'] * (.86 + .14 * length / max(np.linalg.norm(g[2] - g[0]) for g in digits))
            q, px, py, pz = clay.box(c - .06, c + .06)
            d = ellipsoid(px, py, pz, c + e * .004 + vec(0, 0, .001), (e, turned(e, 90), vec(0, 0, 1)), (size * 1.02, size, size * .50))
            out[q] = blend(out[q], d.astype(np.float32), .008)
        return out, ends

    toes, _ = hand(ankle, s.foot, m['sole'], s.toes, m['toe'], .0150)
    fingers, _ = hand(wrist, s.hand, m['palm'], s.fingers, m['finger'], .0150)
    if m['web']:
        for (a, _, b), (c, _, d) in zip(s.toes, s.toes[1:]):
            short = min(np.linalg.norm(b - a), np.linalg.norm(d - c))
            for part in np.linspace(0, m['web'], 9):
                p, q = a + norm(b - a) * short * part, c + norm(d - c) * short * part
                sag = norm((a + c) / 2 - (p + q) / 2 + 1e-9) * np.linalg.norm(q - p) * .20
                bend = [p, (p * 3 + q) / 4 + sag * .75, (p + q) / 2 + sag, (p + 3 * q) / 4 + sag * .75, q]
                wide = m['web'] * short / 9 * .75
                w, dist = tube(clay, bend, [(wide, .0052)] * 5, .02)
                toes[w] = blend(toes[w], dist.astype(np.float32), .005)
    leg, arm = blend(leg, toes, .012), blend(arm, fingers, .012)

    import frog_mouth
    open_body = frog_mouth.open_up(clay, body)
    skin, open_skin = (blend(blend(b, leg, .055), arm, .040) for b in (body, open_body))
    # Openings for the eyes, and nostrils.
    q, px, py, pz = clay.box(eye - .12, eye + .12)
    opening = ellipsoid(px, py, pz, eye + gaze * r * .80, (gaze, norm(side + up * .10), norm(up - side * .10)), (r * .70, r * .92, r * .76))
    for d in (skin, open_skin):
        d[q] = carve(d[q], opening.astype(np.float32), .007)
    # Dents, pressed straight into the surface.
    nose = surface(clay, skin, (.018, -.440, .018), (.40, -.55, .22))
    q, px, py, pz = clay.box(nose - .05, nose + .05)
    p = [(px - nose[0]) * w[0] + (py - nose[1]) * w[1] + (pz - nose[2]) * w[2] for w in (norm(vec(.45, .85, .05)), norm(vec(-.05, .05, 1)))]
    dent = .0095 * np.exp(-(p[0] / .0085) ** 2 - (p[1] / .0055) ** 2).astype(np.float32)
    skin[q] += dent
    open_skin[q] += dent
    return clay, s, {'skin': skin, 'body': body, 'leg': leg, 'arm': arm, 'open': open_skin, 'open_body': open_body}


def mouth(y):
    """Height of the mouth line along the head."""
    return -.012 - .050 * smooth(-.50, -.20, y) + .010 * np.exp(-((y + .36) / .06) ** 2)
