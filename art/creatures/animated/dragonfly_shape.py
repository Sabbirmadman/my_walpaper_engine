"""Shape of an emperor dragonfly (Anax imperator) as formulas, in millimetres. dragonfly_skin.py paints on the same formulas, so
colour, veins and relief fit the shape. Faces -Y, z up, x > 0 is its left side. Only numpy."""
import numpy as np

tau = 2 * np.pi


def ramp(x, a, b):
    x = np.clip((x - a) / (b - a), 0, 1)
    return x * x * (3 - 2 * x)


def bump(x, at, wide):
    return np.exp(-((x - at) / wide) ** 2)


def curve(x, X, Y):
    """Smooth line through points."""
    X, Y = np.asarray(X, float), np.asarray(Y, float)
    d = np.diff(Y) / np.diff(X)
    m = np.concatenate([[d[0]], np.where(d[1:] * d[:-1] > 0, 2 * d[1:] * d[:-1] / (d[1:] + d[:-1] + 1e-12), 0), [d[-1]]])
    x = np.clip(x, X[0], X[-1])
    i = np.clip(np.searchsorted(X, x) - 1, 0, len(X) - 2)
    h = X[i + 1] - X[i]
    q = (x - X[i]) / h
    return (Y[i] * (1 + 2 * q) * (1 - q) ** 2 + m[i] * h * q * (1 - q) ** 2 + Y[i + 1] * q * q * (3 - 2 * q) + m[i + 1] * h * q * q * (q - 1))


def oval(t, n):
    """Points on a squarish oval; t = 0 below, 1/4 on the left side, 1/2 on top."""
    a, b = np.sin(tau * t), -np.cos(tau * t)
    return np.sign(a) * np.abs(a) ** (2 / n), np.sign(b) * np.abs(b) ** (2 / n)


# ---- chest. Its rings lean back, as the real plates do: legs in front below, wings behind on top

SEAMS = (.335, .52, .70)        # between the plates on its side


def thorax(s, t):
    k = [0, .05, .13, .26, .42, .58, .74, .88, .96, 1]
    y = curve(s, k, [-7.0, -6.5, -5.6, -3.9, -1.6, .8, 3.2, 5.4, 6.8, 7.3])
    w = curve(s, k, [1.0, 1.9, 2.75, 3.65, 4.1, 4.15, 3.85, 3.2, 2.6, 2.1])
    up = curve(s, k, [1.1, 2.0, 3.0, 4.15, 4.9, 5.0, 4.6, 3.6, 2.7, 2.1])
    down = curve(s, k, [1.1, 2.0, 3.2, 4.5, 5.1, 5.0, 4.4, 3.3, 2.5, 2.0])
    cx, cz = oval(t, 2.35)
    high = np.clip(cz, 0, 1)
    # the back between the wings: a flat trough with two shields in it
    r = np.ones_like(s * t)
    for at in (.42, .68):
        r = r + .085 * bump(s, at, .055) * bump(cx, 0, .30) * (cz > 0)
        r = r - .10 * bump(s, at + .115, .028) * bump(cx, 0, .55) * (cz > 0)
        r = r - .07 * bump(s, at, .10) * bump(np.abs(cx), .52, .10) * (cz > 0)
    # ridge down the middle in front, seams at the sides, lumps where the legs start
    r = r + .035 * bump(cx, 0, .05) * (cz > 0) * (1 - ramp(s, .24, .34))
    side = ramp(np.abs(cx), .25, .55)
    for q in SEAMS:
        r = r - .028 * bump(s, q, .011) * side
    r = r + .022 * side * (bump(s, .43, .07) + bump(s, .61, .07) + bump(s, .22, .08))
    for q in (.17, .33, .50):
        r = r + .07 * bump(s, q, .05) * bump(np.abs(cx), .42, .2) * (cz < 0)
    x, z = w * cx * r, np.where(cz > 0, up, down) * cz * r
    lean = .46 * ramp(s, 0, .25) * (1 - .75 * ramp(s, .78, 1))
    return np.stack([x, y + lean * z, z * 1.0 + .2], -1)


# ---- abdomen, ten rings

LONG = np.array([2.2, 4.6, 7.6, 7.6, 7.5, 7.2, 6.8, 5.0, 3.9, 2.5])
RINGS = np.concatenate([[0], np.cumsum(LONG)])
BACK = 6.0


def ring(s):
    """Which ring, 0 to 9, and the place in it, 0 to 1."""
    y = s * RINGS[-1]
    i = np.clip(np.searchsorted(RINGS, y, 'right') - 1, 0, 9)
    return i, (y - RINGS[i]) / LONG[i]


def middle(y):
    """Height of the middle of the abdomen."""
    q = np.clip((y - BACK) / RINGS[-1], 0, 1.2)
    return .45 + .35 * np.sin(np.pi * np.clip(q, 0, 1)) - 1.0 * q ** 1.6


def abdomen(s, t):
    y = s * RINGS[-1]
    i, q = ring(s)
    w = curve(y, [0, 2.2, 4.8, 7.4, 10.5, 14.4, 22, 29.5, 36.7, 41, 46, 50.5, 54, 54.9], [2.15, 2.65, 2.9, 2.35, 1.78, 1.82, 2.05, 2.15, 2.25, 2.4, 2.3, 2.05, 1.6, .9])
    h = curve(y, [0, 2.2, 4.8, 7.4, 10.5, 14.4, 22, 29.5, 36.7, 41, 46, 50.5, 54, 54.9], [2.1, 2.55, 2.75, 2.2, 1.68, 1.62, 1.7, 1.72, 1.75, 1.8, 1.72, 1.55, 1.2, .6])
    # each ring swells a little, has a rim at its end, and slides into it from the next one
    fold = 1 + .030 * np.sin(np.pi * q) ** .8 - .085 * bump(q * LONG[i], 0, .16) * (i > 0) + .022 * bump((1 - q) * LONG[i], .22, .16) * (i < 9)
    cx, cz = oval(t, 2.25)
    under = np.clip(-cz, 0, 1)
    r = fold * (1 - .10 * bump(cx, 0, .33) * under) * (1 + .022 * bump(cx, 0, .06) * (cz > 0))
    r = r * (1 - .045 * bump(np.abs(cx), .80, .05) * (cz < 0))      # edge where the back plate folds under
    return np.stack([w * r * cx, BACK + y, middle(BACK + y) + h * r * cz], -1)


# ---- head

def neck(s, t):
    r = curve(s, [0, .25, .45, .6, .8, 1], [.9, 1.15, .95, 1.6, 1.75, 1.2])
    cx, cz = oval(t, 2)
    return np.stack([r * cx * 1.15, -8.4 + 2.6 * s, .1 + r * cz], -1)


EYE = np.array([1.85, -9.85, .85])
EYE_R = np.array([2.95, 3.0, 3.35])


def ball(s, t, axis):
    """Unit directions; s from one end of the axis to the other."""
    a = np.asarray(axis, float) / np.linalg.norm(axis)
    b = np.cross(a, [0, 0, 1.] if abs(a[2]) < .9 else [0, 1., 0])
    b /= np.linalg.norm(b)
    c = np.cross(a, b)
    f = np.pi * s
    return (-np.cos(f))[..., None] * -a + np.sin(f)[..., None] * (np.cos(tau * t)[..., None] * b + np.sin(tau * t)[..., None] * c)


def eye(s, t):
    """The left one. The two meet over the forehead in a line and are flat at the back."""
    d = ball(s, t, (-.45, -1, -.35))
    d = np.sign(d) * np.abs(d) ** .93
    p = EYE + d * EYE_R
    x = p[..., 0]
    x = .02 + .5 * (x - .02 + np.sqrt((x - .02) ** 2 + .035))        # soft wall in the middle
    y = p[..., 1]
    wall = -7.55 - .10 * (p[..., 2] - .75) ** 2
    y = wall - .5 * (wall - y + np.sqrt((wall - y) ** 2 + .12))
    return np.stack([x - .07, y, p[..., 2]], -1)


def skull(s, t):
    """Back of the head between and behind the eyes."""
    d = ball(s, t, (0, 0, 1))
    return np.array([0, -8.75, .35]) + d * [2.9, 1.55, 2.7]


def face(s, t):
    """Forehead, two plates and the upper lip, one above the other; jaws at the sides."""
    d = ball(s, t, (0, 0, 1))
    x, y, z = d[..., 0], d[..., 1], d[..., 2]
    front = np.clip(-y, 0, 1)
    out = 1 + .20 * bump(z, .46, .20) * front - .07 * bump(z, .20, .05) * front + .03 * bump(z, .0, .16) * front \
        - .045 * bump(z, -.26, .035) * front + .02 * bump(z, -.48, .16) * front - .04 * bump(z, -.70, .035) * front
    wide = 1 + .10 * bump(z, -.35, .35)
    return np.array([0, -11.7, -.95]) + np.stack([2.55 * wide * x, 1.95 * out * y, 2.75 * z], -1)


# ---- legs: hip, knee, ankle, end of the foot. How the segments share the length of the skin is the same for all

LEGS = [np.array(q, float) for q in (
    [(1.35, -5.9, -4.1), (4.3, -10.1, -3.0), (5.9, -12.0, -7.9), (7.0, -14.4, -8.75)],
    [(1.75, -3.9, -4.9), (7.4, -6.2, -2.5), (9.7, -7.4, -8.0), (12.1, -9.2, -8.75)],
    [(1.90, -1.7, -5.3), (7.4, 3.5, -2.5), (9.7, 9.0, -8.0), (11.6, 12.4, -8.75)])]
KNEE, ANKLE = .44, .79


def leg(n, s, t):
    J = LEGS[n]
    start = J[0] - (J[1] - J[0]) / np.linalg.norm(J[1] - J[0]) * .5       # a round end that turns inside the hip piece
    line = np.array([start, J[0], J[1], J[2], J[3]])
    at = np.array([0, .10, KNEE, ANKLE, 1])
    # round off the bends
    c = sum(np.stack([np.interp(s + e, at, line[:, i]) for i in range(3)], -1) for e in (-.012, 0, .012)) / 3
    d = sum(np.stack([np.interp(np.clip(s + e, 0, 1) + .004, at, line[:, i]) - np.interp(np.clip(s + e, 0, 1) - .004, at, line[:, i]) for i in range(3)], -1) for e in (-.02, -.01, 0, .01, .02))
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    side = np.cross(d, np.cross(J[1] - J[0], J[2] - J[1]) / np.linalg.norm(np.cross(J[1] - J[0], J[2] - J[1])))
    side /= np.linalg.norm(side, axis=-1, keepdims=True)
    other = np.cross(d, side)
    r = curve(s, [0, .07, .10, .13, .20, .36, .425, KNEE, .46, .49, .60, .77, ANKLE, .80, .85, .86, .92, .93, .985, 1],
              [.02, .56, .64, .66, .62, .44, .46, .42, .30, .27, .25, .23, .22, .16, .17, .13, .16, .12, .13, .05]) * (1, 1.04, 1.12)[n]
    a = tau * t
    return c + r[..., None] * (np.cos(a)[..., None] * side + np.sin(a)[..., None] * other)


def hip(n, s, t):
    """The round piece between chest and leg. It stays with the chest."""
    way = np.array([-.30, .12, 1.0])
    return LEGS[n][0] + way * .55 + ball(s, t, way) * [.86, .98, 1.15]


# ---- wings. a runs from hinge to tip, b is millimetres back from the hinge line

WING = {
    'fore': dict(long=50.0, root=np.array([2.3, -1.3, 4.80]), way=np.array([1, -.125, .055]),
                 tip=4.3, front=([0, .05, .2, .44, .52, .8, 1], [-.2, -.55, -.75, -.6, -.35, .05, .5]),
                 rear=([0, .03, .09, .2, .4, .6, .76, .88, 1], [2.6, 4.4, 7.6, 9.3, 10.0, 10.7, 10.9, 10.6, 10.0])),
    'hind': dict(long=48.0, root=np.array([2.3, 4.3, 3.80]), way=np.array([1, .135, .040]),
                 tip=4.7, front=([0, .05, .2, .37, .45, .8, 1], [-.2, -.5, -.6, -.45, -.2, .3, .8]),
                 rear=([0, .02, .07, .13, .22, .4, .6, .78, .89, 1], [3.4, 5.2, 10.6, 13.3, 14.2, 13.7, 12.6, 11.6, 10.9, 10.2])),
}
NODE = {'fore': .48, 'hind': .41}


def edges(name, a):
    w = WING[name]
    def round_(start, n):
        return (1 - np.clip((a - start) / (1 - start), 0, 1) ** n) ** (1 / n)
    f, r = curve(a, *w['front']), curve(a, *w['rear'])
    return w['tip'] + (f - w['tip']) * round_(.86, 2.1), w['tip'] + (r - w['tip']) * round_(.70, 2.2)


def veins(name, a):
    """Long veins: list of (where it runs, b in mm, half its thickness, height of the fold in mm, start), front to back."""
    f, r = edges(name, a)
    c, n = r - f, NODE[name]
    k = 0 if name == 'fore' else 1
    line = lambda a0, f0, a1, f1, p=1.4: f + c * (f0 + (f1 - f0) * np.clip((a - a0) / (a1 - a0), 0, 1) ** p)
    thin = 1 - .45 * a
    one = np.ones_like(a, bool)
    R = f + (1.55 - .55 * ramp(a, n - .05, n + .1)) * np.minimum(1, c / 3)
    out = [
        (one, f, .15 * thin, .15, -1),
        (a < n, f + .80 * (1 - ramp(a, n - .06, n)), .07, -.42, -1),
        (one, R, .12 * thin, .22, -1),
        (a > .10, np.maximum(line(.10, .19, 1, .42, 1.8), R + .25), .075 * thin, -.30, .10),
        (a > n + .10, np.maximum(line(n + .10, .20, .985, .56), R + .3), .035, .10, n + .10),
        (a > .30, np.maximum(line(.30, .20, .955, .74, 1.6), R + .35), .055 * thin, -.12, .30),
        (a > .20, np.maximum(line(.20, .21, .90, .90, 1.6), R + .4), .055 * thin, .16, .20),
        (a > .13, line(.13, (.25, .22)[k], (.80, .76)[k], 1.0, 1.7), .055 * thin, -.10, .13),
        (a > .10, line(.10, (.32, .27)[k], (.68, .62)[k], 1.0, 1.6), .055 * thin, .12, .10),
        (a > .08, line(.08, (.44, .32)[k], (.50, .46)[k], 1.0, 1.5), .055 * thin, -.10, .08),
        (a > .06, line(.06, (.60, .40)[k], (.31, .30)[k], 1.0, 1.4), .055 * thin, .08, .06),
    ]
    if k:
        out.append((a > .04, line(.04, .52, .17, 1.0, 1.3), .05, -.05, .04))
    return out


def folds(name, a, b):
    """The wing is pleated along its long veins, deepest near the hinge."""
    z, total = np.zeros_like(a), np.zeros_like(a)
    for on, at, _, high, start in veins(name, a):
        w = np.exp(-((b - at) / .55) ** 2) * (ramp(a, start, start + .12) if start > 0 else 1 - ramp(a, NODE[name] - .1, NODE[name]) if not np.all(on) else 1)
        z, total = z + w * high, total + w
    return z / np.maximum(total, 1) * (1.1 - .85 * np.clip(a, 0, 1)) * ramp(a, 0, .08)


def wing(name, a, v):
    """The left one. v from the front edge to the back edge."""
    w = WING[name]
    f, r = edges(name, a)
    b = f + (r - f) * v
    way = w['way'] / np.linalg.norm(w['way'])
    droop = -1.0 * a ** 2 + .28 * np.sin(np.pi * v) * a - (0 if name == 'fore' else .5) * v * v * (1 - a)
    p = w['root'] + (a * w['long'])[..., None] * way + b[..., None] * np.array([0, 1, 0])
    p[..., 2] += droop + folds(name, a, b)
    return p
