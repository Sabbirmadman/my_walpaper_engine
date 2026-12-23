"""Gives the fly and the shrimp in ready/ a skeleton and movements. Run after make_ready.py:
D:/blender/blender.exe --background --factory-startup --python-exit-code 3 --python animate.py -- fly|shrimp
All shapes are measured in units of 10 cm; the animals face -Y in Blender (+Z in the engine)."""
import bpy, sys, os, heapq, numpy as np
from math import sin, cos, pi, tau, radians
from mathutils import Matrix, Vector, Quaternion
NAME = sys.argv[sys.argv.index('--') + 1]
HERE = os.path.dirname(os.path.abspath(__file__)); BLEND = os.path.join(HERE, 'ready', NAME + '.blend'); FPS = 60 if NAME == 'fly' else 24     # wings are too fast for 24 steps a second
bpy.ops.wm.open_mainfile(filepath=BLEND)
sc = bpy.context.scene; sc.render.fps = FPS
ob = [o for o in bpy.data.objects if o.type == 'MESH'][0]; me = ob.data
ob.modifiers.clear(); ob.vertex_groups.clear(); ob.parent = None
for o in [o for o in bpy.data.objects if o != ob]: bpy.data.objects.remove(o)
for a in list(bpy.data.actions): bpy.data.actions.remove(a)

n = len(me.vertices); P = np.empty(n * 3, 'f'); me.vertices.foreach_get('co', P); P = P.reshape(-1, 3).astype(float)
_, first, weld = np.unique(np.round(P / 1e-5).astype(np.int64), axis=0, return_index=True, return_inverse=True); weld = weld.ravel(); U = P[first]
E = np.empty(len(me.edges) * 2, 'i'); me.edges.foreach_get('vertices', E); E = weld[E.reshape(-1, 2)]; E = E[E[:, 0] != E[:, 1]]
near = [[] for _ in U]
for (a, b), d in zip(E.tolist(), np.linalg.norm(U[E[:, 0]] - U[E[:, 1]], axis=1).tolist()): near[a].append((b, d)); near[b].append((a, d))
mat = np.zeros(len(U), int)
for p in me.polygons:
    for v in p.vertices: mat[weld[v]] = p.material_index

def smooth(x): x = np.clip(x, 0, 1); return x * x * (3 - 2 * x)
def walk_from(seed, limit):
    D = np.full(len(U), np.inf); D[seed] = 0; q = [(0.0, int(seed))]
    while q:
        d, a = heapq.heappop(q)
        if d > D[a] or d > limit: continue
        for b, l in near[a]:
            if d + l < D[b]: D[b] = d + l; heapq.heappush(q, (d + l, b))
    return D

BONES = {}      # name: (head, tail, parent)
W = {}          # name: weight of each welded vertex
def bone(name, head, tail, parent): BONES[name] = (np.array(head, float), np.array(tail, float), parent)

def chain(name, joints, parent, Q, soft):
    """Bones along the joints; weights of the points Q by where they lie along the line. Returns weights (points, bones + 1), first = parent."""
    J = np.array(joints); L = np.linalg.norm(np.diff(J, axis=0), axis=1); S = np.r_[0, np.cumsum(L)]
    best = np.full(len(Q), np.inf); s = np.zeros(len(Q))
    for i in range(len(L)):
        d = J[i + 1] - J[i]; t = (Q - J[i]) @ d / (d @ d); t = np.clip(t, 0 if i else -5, 1 if i < len(L) - 1 else 5)
        e = np.linalg.norm(Q - J[i] - t[:, None] * d, axis=1); k = e < best; best[k] = e[k]; s[k] = S[i] + t[k] * L[i]
    w = np.zeros((len(Q), len(L) + 1)); w[:, 0] = 1
    for i in range(len(L)):
        h = min(soft, L[i] * .45, L[i - 1] * .45 if i else soft); x = smooth((s - S[i] + h) / (2 * h)); w[:, i + 1] = w[:, i] * x; w[:, i] *= 1 - x
        bone(f'{name}{i + 1}', J[i], J[i + 1], parent if i == 0 else f'{name}{i}')
    return w
def give(name, idx, w):
    a = W.setdefault(name, np.zeros(len(U))); a[idx] += w

# ---------------------------------------------------------------- skeletons
if NAME == 'fly':
    par = np.arange(len(U))
    def find(a):
        while par[a] != a: par[a] = par[par[a]]; a = par[a]
        return a
    for a, b in E: par[find(a)] = find(b)
    lab = np.array([find(a) for a in range(len(U))]); parts = [np.where(lab == k)[0] for k in np.unique(lab)]
    def part(lo, hi):   # the piece with this box, left side (x > 0)
        k = min(parts, key=lambda i: abs(U[i].min(0) - lo).sum() + abs(U[i].max(0) - hi).sum()); err = abs(U[k].min(0) - lo).max() + abs(U[k].max(0) - hi).max()
        assert err < .003, (lo, err); return k
    bone('body', (0, .004, .033), (0, -.026, .033), None); bone('abdomen', (0, .006, .033), (0, .039, .028), 'body'); bone('head', (0, -.029, .033), (0, -.041, .031), 'body')
    LEGS = {'front': [((.0037, -.0338, .0158), (.0201, -.0184, .0268)), ((.0144, -.0451, .0097), (.0201, -.033, .0264)), ((.0147, -.0586, .0023), (.0251, -.0438, .0105))],
            'mid': [((.0036, -.0089, .0172), (.0236, -.004, .0327)), ((.0221, -.0207, .0142), (.0279, -.0069, .0321)), ((.0266, -.0349, .002), (.0389, -.0194, .015))],
            'hind': [((.0035, -.0012, .0244), (.0224, .0227, .0296)), ((.019, .0212, .0081), (.023, .0399, .0288)), ((.0193, .0378, .0017), (.026, .06, .0096))]}
    solid = np.zeros(len(U), bool)
    def touch(a, b):    # the place where two pieces meet
        d = np.linalg.norm(U[a][:, None] - U[b][None], axis=2); i, j = np.unravel_index(np.argsort(d, axis=None)[:12], d.shape); return (U[a][i].mean(0) + U[b][j].mean(0)) / 2
    for side, sx in (('L', 1), ('R', -1)):
        def box(lo, hi):
            return part(np.array(lo), np.array(hi)) if sx > 0 else part(np.array((-hi[0], lo[1], lo[2])), np.array((-lo[0], hi[1], hi[2])))
        for leg, B in LEGS.items():
            K = [box(*b) for b in B]; f = U[K[0]]; hip = f[np.argsort(abs(f[:, 0]))[:8]].mean(0); knee = touch(K[0], K[1]); ankle = touch(K[1], K[2]); t = U[K[2]]; toe = t[np.argsort(-np.linalg.norm(t - ankle, axis=1))[:5]].mean(0)
            J = [hip, knee, ankle, toe]
            for i, k in enumerate(K): bone(f'{leg}{side}{i + 1}', J[i], J[i + 1], 'body' if i == 0 else f'{leg}{side}{i}'); give(f'{leg}{side}{i + 1}', k, 1.0); solid[k] = True
        k = box((.0014, -.0108, .0328), (.0256, .0504, .0494)); w = U[k]; h = w[np.argsort(np.linalg.norm(w - (sx * .008, -.008, .037), axis=1))[:10]].mean(0)
        far = w[np.argmax(np.linalg.norm(w - h, axis=1))]; bone('wing' + side, h, far, 'body'); give('wing' + side, k, 1.0); solid[k] = True
    rest = np.where(~solid & (mat != 1))[0]; q = U[rest]
    big = max(parts, key=len); isbody = np.isin(rest, big)
    tohead = np.where(isbody, 0.0, (q[:, 1] < -.0285) & (abs(q[:, 0]) < .0136) & (q[:, 2] > .0185)); toab = smooth((q[:, 1] - .004) / .008) * (1 - tohead)
    give('head', rest, tohead); give('abdomen', rest, toab); give('body', rest, 1 - tohead - toab)
    T = np.stack([W[b] for b in BONES], 1); base = np.where(mat != 1)[0]; notwing = base[W['wingL'][base] + W['wingR'][base] < .5]
    for k in parts:     # every hair follows the skin under its root
        if mat[k[0]] == 1:
            d = np.linalg.norm(U[k][:, None] - U[notwing][None], axis=2); j = notwing[np.unravel_index(np.argmin(d), d.shape)[1]]; T[k] = T[j]
    W = {b: T[:, i] for i, b in enumerate(BONES)}
else:
    Y = [.024, .048, .071, .092, .112, .130, .149, .190]; ymid = lambda y: (y, np.interp(y, [-.09, -.05, 0, .03, .08, .11, .13, .15, .19], [.045, .028, .012, .006, .009, .006, .003, -.001, -.013]))
    pt = lambda y: (np.interp(y, [0, .1, .19], [.001, -.002, -.006]), *ymid(y))
    bone('body', pt(.02), pt(-.08), None); names = ['body'] + [f'abdomen{i + 1}' for i in range(6)] + ['tail']
    for i in range(7): bone(names[i + 1], pt(Y[i]), pt(Y[i + 1]), names[i])
    left = np.ones(len(U)); y = U[:, 1]; core = np.zeros((len(U), 8)); core[:, 0] = 1
    for i in range(7): x = smooth((y - Y[i] + .008) / .016); core[:, i + 1] = core[:, i] * x; core[:, i] *= 1 - x
    # limbs: from the tip along the skin until the slice becomes too thick to be a limb
    LIMB = {'clawL': ((.096, -.146, -.005), .0125, 3, .19), 'clawR': ((-.086, -.140, -.039), .0125, 3, .19),
            'leg1L': ((.077, -.034, None), .0085, 3, .12), 'leg2L': ((.077, .015, None), .0085, 3, .12), 'leg3L': ((.050, .076, None), .0085, 3, .15),
            'leg1R': ((-.074, -.028, None), .0085, 3, .12), 'leg2R': ((-.077, .018, None), .0085, 3, .12), 'leg3R': ((-.057, .068, None), .0085, 3, .15),
            'antennaL': ((.098, .158, .031), .0065, 5, .30), 'antennaR': ((-.099, .077, .055), .0065, 5, .25),
            'feelerL': ((.095, -.060, .134), .0065, 4, .16), 'feelerR': ((-.076, -.056, .13), .0065, 4, .16), 'whiskerL': ((.014, -.133, .064), .005, 2, .07), 'whiskerR': ((-.0085, -.130, .066), .005, 2, .07)}
    for name, (tip, thick, count, limit) in LIMB.items():
        t = np.array([v if v is not None else 0 for v in tip]); m = np.array([1, 1, tip[2] is not None]); seed = np.argmin(np.linalg.norm((U - t) * m, axis=1)); D = walk_from(seed, limit)
        line = [U[seed]]; step = .004; end = limit
        for d in np.arange(step, limit, step):
            s = U[(abs(D - d) < step * .75) & (np.linalg.norm(U - line[-1], axis=1) < thick * 1.8 + step)]
            if not len(s): end = d; break
            c = s.mean(0); r = np.linalg.norm(s - c, axis=1).max()
            if (d > (.05 if name.startswith('claw') else .012) and r > thick) or (d > .02 and abs(c[0]) < .013 and not name.startswith(('feeler', 'whisker', 'antenna'))): end = d; break
            line.append(c)
        assert len(line) > 6, name + ' was not followed'
        line = np.array(line[::-1]); L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(line, axis=0), axis=1))]
        if name.startswith(('claw', 'leg')):    # joints where the limb really bends
            keep = [0, len(line) - 1]
            while len(keep) < count + 1:
                best = (-1, None)
                for a, b in zip(keep, keep[1:]):
                    for i in range(a + 2, b - 1):
                        d = line[b] - line[a]; e = np.linalg.norm(np.cross(line[i] - line[a], d)) / np.linalg.norm(d); best = max(best, (e, i), key=lambda z: z[0])
                if best[1] is None: break
                keep = sorted(keep + [best[1]])
            J = line[keep]
        else: J = np.stack([np.interp(np.linspace(0, L[-1], count + 1), L, line[:, a]) for a in range(3)], 1)
        idx = np.where((D < end) & (left > .5))[0]; w = chain(name, J, 'body', U[idx], .004 if 'claw' in name or 'leg' in name else .012)
        g = smooth((end - D[idx]) / .008); w[:, 0] = 1 - (1 - w[:, 0]) * g; w[:, 1:] *= g[:, None]
        for i in range(len(J) - 1): give(f'{name}{i + 1}', idx, w[:, i + 1])
        left[idx] = np.minimum(left[idx], w[:, 0])
        print('LIMB', name, 'found', len(line), 'length', round(float(L[-1]), 3), 'points', len(idx), 'base', np.round(J[0], 3).tolist())
    low = np.interp(y, [.03, .06, .1, .14], [-.019, -.0175, -.0135, -.008])
    for i in range(5):      # the swimming legs lie flat under the abdomen: one bone for each pair
        c = .040 + i * .021; g = smooth(1 - abs(y - c) / .013) * smooth((low + .008 - U[:, 2]) / .006) * smooth((.017 - abs(U[:, 0])) / .006) * left
        bone(f'paddle{i + 1}', (-.001, c - .004, np.interp(c, [.03, .06, .1, .14], [-.019, -.0175, -.0135, -.008]) + .008), (-.001, c + .006, np.interp(c, [.03, .06, .1, .14], [-.019, -.0175, -.0135, -.008])), names[1 + min(i, 5)]); give(f'paddle{i + 1}', np.arange(len(U)), g); left -= g
    for i, b in enumerate(names): give(b, np.arange(len(U)), core[:, i] * left)
    label = np.arange(len(U)); main = np.isfinite(walk_from(int(np.argmin(np.linalg.norm(U - (0, .06, .03), axis=1))), 9)); T = np.stack([W[b] for b in BONES], 1)
    for i in np.where(~main)[0]: T[i] = T[np.where(main)[0][np.argmin(((U[main] - U[i]) ** 2).sum(1))]]
    W = {b: T[:, i] for i, b in enumerate(BONES)}

order = list(BONES); T = np.stack([W.get(b, np.zeros(len(U))) for b in order], 1); T[T < .004] = 0
cut = np.sort(T, 1)[:, -4][:, None]; T[T < cut] = 0; assert (T.sum(1) > .5).all(), 'points without a bone'; T /= T.sum(1, keepdims=True)
arm = bpy.data.objects.new(NAME + ' skeleton', bpy.data.armatures.new(NAME + ' skeleton')); sc.collection.objects.link(arm); bpy.context.view_layer.objects.active = arm; bpy.ops.object.mode_set(mode='EDIT')
for b, (h, t, p) in BONES.items():
    e = arm.data.edit_bones.new(b); e.head = h; e.tail = t; e.parent = arm.data.edit_bones[p] if p else None
bpy.ops.object.mode_set(mode='OBJECT')
for i, b in enumerate(order):
    g = ob.vertex_groups.new(name=b); w = T[weld, i]
    for v in np.where(w > 0)[0]: g.add([int(v)], float(w[v]), 'REPLACE')
ob.parent = arm; ob.modifiers.new('skeleton', 'ARMATURE').object = arm

# ---------------------------------------------------------------- movements: every bone gets a turn R about its own head (in the parent's turned space)
V = Vector; I = Quaternion(); H = {b: V(BONES[b][0]) for b in order}; TL = {b: V(BONES[b][1]) for b in order}
def turn(axis, deg): return Quaternion(V(axis), radians(deg))
def solve(local, shift=(0, 0, 0)):
    """local: {bone: turn}, all in the animal's own axes. Returns the full matrix of every bone."""
    M = {}
    for b in order:
        p = BONES[b][2]; m = Matrix.Translation(H[b]) @ local.get(b, I).to_matrix().to_4x4() @ Matrix.Translation(-H[b]); M[b] = (M[p] if p else Matrix.Translation(V(shift))) @ m
    return M
def leg_to(M, leg, foot, tarsus=I):
    """Bends hip and knee so that the ankle keeps the foot at the wanted place."""
    a, b, c = leg + '1', leg + '2', leg + '3'; root = M['body'] @ H[a]; ankle = foot - tarsus @ (TL[c] - H[c]); l1 = (H[b] - H[a]).length; l2 = (H[c] - H[b]).length
    d = ankle - root; r = min(d.length, (l1 + l2) * .999); r = max(r, abs(l1 - l2) * 1.01); u = d.normalized(); x = (l1 * l1 - l2 * l2 + r * r) / (2 * r); h = max(l1 * l1 - x * x, 0) ** .5
    k0 = M['body'].to_quaternion() @ (H[b] - H[a]); side = (k0 - u * k0.dot(u)).normalized(); knee = root + u * x + side * h; ank = root + u * r
    for n_, h0, t0, h1, t1 in ((a, H[a], H[b], root, knee), (b, H[b], H[c], knee, ank)):
        q = (t0 - h0).rotation_difference(t1 - h1); M[n_] = Matrix.Translation(h1) @ q.to_matrix().to_4x4() @ Matrix.Translation(-h0)
    M[c] = Matrix.Translation(ank) @ tarsus.to_matrix().to_4x4() @ Matrix.Translation(-H[c]); return (ank - ankle).length

CL = {}
if NAME == 'fly':
    LG = [l + s for l in ('front', 'mid', 'hind') for s in 'LR']; toe = {l: TL[l + '3'] for l in LG}
    def stand(t, T_, feet={}, tars={}, shift=(0, 0, 0), local={}):
        M = solve(local, shift); miss = max(leg_to(M, l, feet.get(l, toe[l]), tars.get(l, I)) for l in LG); return M, miss
    def still(t, n_): s = tau * t; return {'abdomen': turn((1, 0, 0), .9 * sin(n_ * s)), 'head': turn((0, 0, 1), 2 * sin(s)) @ turn((1, 0, 0), 1.2 * sin(2 * s + 1))}
    def idle(t):
        x = still(t, 5); f = max(0, sin(tau * t)) ** 8; x['wingL'] = turn((0, 0, 1), 4 * f * sin(tau * 12 * t)); x['wingR'] = turn((0, 0, 1), -4 * f * sin(tau * 12 * t)); return stand(t, 4, shift=(0, 0, .0004 * sin(tau * 2 * t)), local=x)
    STRIDE = .020; UP = .0055; PH = {'frontL': 0, 'midR': 0, 'hindL': 0, 'frontR': .5, 'midL': .5, 'hindR': .5}
    def step(t):
        F = {}
        for l in LG:
            p = (t + PH[l]) % 1
            if p < .55: F[l] = toe[l] + V((0, STRIDE * (p / .55 - .5), 0))
            else: q = (p - .55) / .45; F[l] = toe[l] + V((0, STRIDE * (.5 - q * q * (3 - 2 * q)), UP * sin(pi * q)))
        return stand(t, .5, F, {l: turn((1, 0, 0), 14 * sin(pi * max(0, ((t + PH[l]) % 1 - .55) / .45))) for l in LG}, (.0006 * sin(tau * t), 0, .0005 * sin(tau * 2 * t)), {'body': turn((0, 0, 1), 1.5 * sin(tau * t)), 'head': turn((0, 0, 1), -1.5 * sin(tau * t)), 'abdomen': turn((0, 0, 1), -2 * sin(tau * t))})
    def groom(t):   # rubs its front legs together under the head
        k = smooth(np.float64(min(t, 1 - t) / .14)); F = {}; Q = {}
        for s, x in (('L', 1), ('R', -1)):
            r = sin(tau * 9 * t) * k; F['front' + s] = toe['front' + s].lerp(V((x * .0030, -.0600 + x * .0032 * r, .0135 + x * .0010 * r)), float(k)); Q['front' + s] = I.slerp(turn((0, 0, 1), -x * 34) @ turn((1, 0, 0), -10), float(k))
        x = still(t, 4); x['head'] = turn((1, 0, 0), float(7 * k)) @ turn((0, 0, 1), float(3 * k * sin(tau * 2 * t))); x['body'] = turn((1, 0, 0), float(2.0 * k)); return stand(t, 4, F, Q, (0, 0, 0), x)
    def flap(t):
        BEATS = 10; a = tau * BEATS * t; x = {'body': turn((1, 0, 0), -8 + 1.2 * sin(tau * t)), 'abdomen': turn((1, 0, 0), 5 + 1.5 * sin(tau * t + 1)), 'head': turn((1, 0, 0), 5)}
        for s, k in (('L', 1), ('R', -1)): x['wing' + s] = turn((0, 1, 0), -k * (12 + 58 * cos(a))) @ turn((0, 0, 1), -k * (56 + 10 * sin(a))) @ turn((0, 1, 0), k * 25 * sin(a))
        for l, (s1, s2, s3) in {'front': (-14, 34, 16), 'mid': (-14, 22, -8), 'hind': (-12, 14, -18)}.items():
            for s, k in (('L', 1), ('R', -1)): w = 2 * sin(tau * t + (0, 2)[k < 0]); x[f'{l}{s}1'] = turn((1, 0, 0), -(s1 + w) if l == 'front' else s1 + w) @ turn((0, 1, 0), k * 12); x[f'{l}{s}2'] = turn((1, 0, 0), s2 + w); x[f'{l}{s}3'] = turn((1, 0, 0), s3)
        return solve(x, (0, 0, .0015 * sin(tau * t))), 0
    CL = {'idle': (idle, 4.0), 'walk': (step, .6), 'groom': (groom, 4.0), 'fly': (flap, 1.0)}
    print('SPEED walk', round(STRIDE / .55 / .6, 4), 'units a second at scale 1')
else:
    def common(t, back, sway, seconds):
        x = {}; s = tau * t
        for sd, k in (('L', 1), ('R', -1)):
            ph = 0 if k > 0 else 2.1
            for i in range(5): x[f'antenna{sd}{i + 1}'] = turn((0, 0, 1), k * (1.5 + 2.6 * sway * sin(s * 2 - i * .8 + ph))) @ turn((1, 0, 0), 2.2 * sway * sin(s - i * .7 + ph + 1))
            for i in range(4): x[f'feeler{sd}{i + 1}'] = turn((1, 0, 0), -back * 9 + 2.6 * sway * sin(s * 3 - i * .7 + ph)) @ turn((0, 1, 0), k * 2 * sway * sin(s * 2 - i * .7 + ph))
            for i in range(2): x[f'whisker{sd}{i + 1}'] = turn((1, 0, 0), 3 * sin(s * 4 - i + ph)) @ turn((0, 0, 1), 3 * k * sin(s * 3 + ph))
        return x
    def swim(t):
        s = tau * t; x = common(t, 1.0, 1.0, 2)
        for i in range(6): x[f'abdomen{i + 1}'] = turn((1, 0, 0), 1.0 + 1.5 * sin(s * 2 - i * .55))
        x['tail'] = turn((1, 0, 0), 2 + 3.5 * sin(s * 2 - 3.6)); x['body'] = turn((1, 0, 0), 1.2 * sin(s * 2 + 1.2)) @ turn((0, 1, 0), 1.2 * sin(s))
        for i in range(5): x[f'paddle{i + 1}'] = turn((1, 0, 0), 26 * sin(s * 8 + i * .9))
        for sd, k in (('L', 1), ('R', -1)):
            ph = 0 if k > 0 else 1.7
            x[f'claw{sd}1'] = turn((0, 0, 1), k * (-6 + 1.8 * sin(s + ph))) @ turn((1, 0, 0), 2 * sin(s * 2 + ph)); x[f'claw{sd}2'] = turn((0, 0, 1), k * (-9 + 1.5 * sin(s + ph + 1)))
            for j in range(1, 4):
                w = 3.2 * sin(s * 2 - j * .9 + ph); x[f'leg{j}{sd}1'] = turn((0, 0, 1), k * (10 if j < 3 else 4) + k * w) @ turn((0, 1, 0), k * (5 + w * .6)); x[f'leg{j}{sd}2'] = turn((0, 0, 1), k * (14 if j < 3 else 3) + k * w); x[f'leg{j}{sd}3'] = turn((0, 0, 1), k * (12 if j < 3 else 2) + k * w)
        return solve(x, (0, 0, .0022 * sin(s * 2 - .6))), 0
    def idle(t):        # stands, feeds with the small front legs, sweeps its antennae
        s = tau * t; x = common(t, .15, 1.0, 6)
        for i in range(6): x[f'abdomen{i + 1}'] = turn((1, 0, 0), .5 * sin(s - i * .4))
        x['tail'] = turn((1, 0, 0), 1.5 * sin(s - 2.4)); x['body'] = turn((1, 0, 0), .5 * sin(s))
        for i in range(5): x[f'paddle{i + 1}'] = turn((1, 0, 0), 11 * sin(s * 7 + i * .9))
        for sd, k in (('L', 1), ('R', -1)):
            ph = 0 if k > 0 else .5; pick = max(0, sin(tau * (3 * t + ph))) ** 2; x[f'leg1{sd}1'] = turn((0, 0, 1), -k * 7 * pick) @ turn((0, 1, 0), -k * 5 * pick); x[f'leg1{sd}2'] = turn((0, 0, 1), -k * 16 * pick); x[f'leg1{sd}3'] = turn((0, 0, 1), -k * 14 * pick + k * 3 * pick * sin(s * 18))
            for j in (2, 3): w = max(0, sin(s + j * 1.9 + ph * tau)) ** 6; x[f'leg{j}{sd}1'] = turn((0, 1, 0), -k * 6 * w); x[f'leg{j}{sd}2'] = turn((0, 0, 1), k * 6 * w)
            x[f'claw{sd}1'] = turn((0, 0, 1), k * 2 * sin(s + ph * tau)) @ turn((1, 0, 0), 2.4 * sin(s * 2 + ph * tau)); x[f'claw{sd}2'] = turn((0, 0, 1), k * 3 * sin(s * 2 + ph * tau + 1)); x[f'claw{sd}3'] = turn((1, 0, 0), 4 * sin(s * 2 + ph * tau + 2))
        return solve(x, (0, 0, .0008 * sin(s))), 0
    CL = {'swim': (swim, 2.0), 'idle': (idle, 6.0)}

arm.animation_data_create(); REST = {b: arm.data.bones[b].matrix_local.copy() for b in order}
edges = np.array([e.vertices[:] for e in me.edges]); L0 = np.linalg.norm(P[edges[:, 0]] - P[edges[:, 1]], axis=1); ok = L0 > 2e-4; F1 = np.c_[P, np.ones(n)]; TV = T[weld]
for name, (fn, sec) in CL.items():
    N = round(sec * FPS); vals = {b: np.zeros((N + 1, 7)) for b in order}; worst = 0; stretch = 0; low = 9; last = {}
    for i in range(N + 1):
        M, miss = fn((i % N) / N); worst = max(worst, miss)
        for b in order:
            p = BONES[b][2]; m = REST[b].inverted() @ ((M[p].inverted() if p else Matrix()) @ M[b]) @ REST[b]; q = m.to_quaternion()
            if b in last and q.dot(last[b]) < 0: q.negate()
            last[b] = q; vals[b][i] = [*m.to_translation(), *q]
        if i % max(1, N // 12) == 0:
            X = np.einsum('vb,bij,vj->vi', TV, np.array([M[b] for b in order]), F1)[:, :3]; low = min(low, X[:, 2].min()); r = np.linalg.norm(X[edges[:, 0]] - X[edges[:, 1]], axis=1)[ok] / L0[ok]; stretch = max(stretch, float(np.percentile(r, 99.9)))
    act = bpy.data.actions.new(name); slot = act.slots.new('OBJECT', arm.name); cb = act.layers.new('Layer').strips.new(type='KEYFRAME').channelbag(slot, ensure=True)
    for b in order:
        for path, k0, cnt in (('location', 0, 3), ('rotation_quaternion', 3, 4)):
            for k in range(cnt):
                fc = cb.fcurves.new(f'pose.bones["{b}"].{path}', index=k, group_name=b); fc.keyframe_points.add(N + 1); fc.keyframe_points.foreach_set('co', np.c_[np.arange(N + 1), vals[b][:, k0 + k]].ravel()); fc.keyframe_points.foreach_set('interpolation', [1] * (N + 1)); fc.update()
    tr = arm.animation_data.nla_tracks.new(); tr.name = name; st = tr.strips.new(name, 0, act); st.action_slot = slot; tr.mute = True
    print('CLIP', name, round(sec, 3), 'foot misses by', round(worst, 5), 'stretch', round(stretch, 2), 'lowest', round(float(low), 4), 'loop', 'exact')
for b in arm.pose.bones: b.rotation_mode = 'QUATERNION'
print('BONES', len(order)); bpy.ops.object.select_all(action='SELECT')
bpy.ops.export_scene.gltf(filepath=BLEND[:-6] + '.glb', export_format='GLB', use_selection=True, export_animations=True, export_animation_mode='NLA_TRACKS', export_force_sampling=True, export_optimize_animation_size=False, export_skins=True, export_yup=True, export_tangents=False)
bpy.ops.wm.save_as_mainfile(filepath=BLEND, compress=True); print('DONE')
