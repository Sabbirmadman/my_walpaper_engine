"""One skeleton and three movements (swim, idle, dart) for any fish. See GUIDE.md.

    fish = Fish(Animal('guppy', source='.../guppy.glb', length=.3), POINTS, style='flowing')
    fish.finish()

POINTS says where things are on the model, which faces -Y with z up (y, z on the middle line; x, y, z for paired fins,
of the fish's own left side, x > 0). Only 'snout', 'gill' and 'tail' are needed; what a fish hasn't got is left out.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from animals_common import *

rad = np.radians
SIDES = ((1, 'L'), (-1, 'R'))

# How different kinds of fish move. wide: how far the parts swing, as a + b s + c s^2 with s from 0 at the snout to 1 at the
# end of the tail. wave: length of the wave in body lengths. spine: bones behind the chest. flow: how much fins trail.
# tail: bones along each half of the tail fin. turn: how hard it bends in a dart.
STYLES = {
    'schooling': dict(seconds=3.2, beats=8, wide=(.016, -.072, .146), wave=.98, spine=6, flow=1.0, tail=2, turn=1.0),
    'flowing': dict(seconds=3.6, beats=8, wide=(.014, -.066, .125), wave=.95, spine=6, flow=1.6, tail=3, turn=.8),      # guppy, betta
    'deep': dict(seconds=3.6, beats=7, wide=(.010, -.050, .115), wave=1.1, spine=6, flow=1.25, tail=2, turn=.72),       # angelfish, discus
    'slender': dict(seconds=3.2, beats=7, wide=(.030, -.050, .110), wave=.72, spine=9, flow=1.0, tail=2, turn=1.15),    # loach, eel-like
}


class Fish:
    def __init__(self, animal, points, style='schooling', weights=None, **change):
        """weights: a function that returns exact weights, for a model whose vertices are known by number."""
        self.animal, self.points = animal, points
        self.style = {**STYLES[style], **change}
        p = points
        self.snout = float(p['snout'][0])
        self.end = float(p.get('end', max(p['tail']['tip_top'][0], p['tail']['tip_low'][0])))
        self.L = self.end - self.snout
        self.has = {k: k in p for k in ('jaw', 'pectoral', 'pelvic')}
        self.has['gill'] = 'width' in p['gill'] or 'height' in p['gill']
        self.median = p.get('median', {})               # single fins on the back ('up') and belly
        self.sort()
        self.skeleton()
        animal.build(weights(self) if weights else self.weights())
        self.S = (self.curve - self.snout) / self.L     # places on the middle line, 0 at the snout, 1 at the end of the tail
        self.swim_seconds, self.idle_seconds, self.dart_seconds = self.style['seconds'], 8.0, 1.0
        self.rate = self.style['beats'] / self.style['seconds']

    # ---- which vertex belongs to what

    def sort(self):
        a, p = self.animal, self.points
        co = a.co
        part = a.parts()
        sizes = np.bincount(part)
        spread = np.array([np.prod(np.ptp(co[part == k], axis=0) + self.L * .01) if sizes[k] > 40 else 0 for k in range(len(sizes))])
        main = int(spread.argmax())
        self.body = part == main
        self.fins = {}
        sheets = {'tail': self.corners('tail')}
        sheets.update({n: self.corners(n) for n in self.median})
        for n in ('pectoral', 'pelvic'):
            if n in p:
                for s, side in SIDES:
                    sheets[n, side] = [np.array(c, float) * [s, 1, 1] for c in self.corners(n)]
        best = np.full(len(co), np.inf)
        found = {}
        for n, c in sheets.items():
            u, v, off = on_sheet(co, *c)
            size = max(np.linalg.norm(c[2] - c[0]), np.linalg.norm(c[3] - c[1]))
            paired = isinstance(n, tuple)
            near = (u > -.35) & (u < 1.35) & (v > -.5) & (v < 1.8)
            score = off / size + 1.0 * np.maximum(0, np.abs(u - .5) - .6) + .4 * np.maximum(0, np.abs(v - .5) - .6)
            # In a skin that is all one piece, only what sticks out of the body is fin.
            near &= off < size * .3
            grown = near & (u > -.12) & (u < 1.12) & (v > 0) & (off < size * (.08 if paired else .12))
            found[n] = (u, v, score, near, grown)
        out = self.sticks_out(found)
        owner, names = np.full(len(co), -1), list(found)     # -1: no fin
        for k in range(len(sizes)):
            pick = part == k
            if k == main or sizes[k] < 4:
                continue
            fits = {n: (f[3][pick].mean(), -np.median(f[2][pick])) for n, f in found.items()}
            n = max(fits, key=lambda n: (fits[n][0] > .6, fits[n][1]))
            size = max(np.linalg.norm(np.asarray(sheets[n][2]) - sheets[n][0]), np.linalg.norm(np.asarray(sheets[n][3]) - sheets[n][1]))
            if fits[n][0] > .6 and np.ptp(co[pick], axis=0).max() > .3 * size and -fits[n][1] < .3:
                owner[pick] = names.index(n)
        loose = {names[i] for i in np.unique(owner) if i >= 0}
        for n, f in found.items():
            if n in loose:
                continue
            pick = self.body & f[4] & (f[2] < best) & ((out > 1) | (n == 'tail'))
            best[pick] = f[2][pick]
            owner[pick] = names.index(n)
        # From there each fin takes along what hangs on to it, so that it ends where the body begins and not in the middle.
        same, e0, e1 = a.links()
        count = same.max() + 1
        free = np.zeros(count, bool)
        free[same[self.body & (out > 1.08) & (owner < 0)]] = True
        self.seam = np.zeros(len(co), bool)
        for n, f in found.items():
            if n in loose:
                continue
            mine, may = np.zeros(count, bool), np.zeros(count, bool)
            mine[same[owner == names.index(n)]] = True
            may[same[f[3]]] = True
            for _ in range(300):
                new = np.zeros(count, bool)
                new[e1[mine[e0]]] = new[e0[mine[e1]]] = True
                new &= free & may & ~mine
                if not new.any():
                    break
                mine |= new
                free &= ~new
            owner[mine[same]] = names.index(n)
            edge = np.zeros(count, bool)
            cross = mine[e0] != mine[e1]
            edge[e0[cross]] = edge[e1[cross]] = True
            for _ in range(5):
                edge[e1[edge[e0]]] = edge[e0[edge[e1]]] = True
            self.seam |= edge[same]
        for n, c in sheets.items():
            pick = owner == names.index(n)
            if not pick.any():
                print('NOTHING FOUND for', n, '- check its points')
                continue
            _, off = on_line(co[pick], np.array([c[0], c[1]]))
            u, v = found[n][0][pick], found[n][1][pick]
            self.fins[n] = (pick, np.clip(u, 0, 1), np.clip(v, 0, 1), np.where(v > 0, off, 0) / off.max(),
                            np.ones(len(u)) if n in loose or n == 'tail' else ramp(out[pick], 1, 1.35))
        fin = owner >= 0
        # Loose pieces such as eyes stay stiff and go with the bone they sit on.
        self.piece = co[:, 1].copy()
        for k in range(len(sizes)):
            pick = (part == k) & ~fin
            if k != main and pick.any() and np.ptp(co[pick, 1]) < .22 * self.L:
                self.piece[pick] = co[pick, 1].mean()
        self.solid = self.body & ~fin
        print('PARTS', len(sizes), ' body', int(self.solid.sum()), ' fins', {str(n): int(f[0].sum()) for n, f in self.fins.items()},
              ' other pieces', int((~self.body & ~fin).sum()))

    def sticks_out(self, found):
        """How far each vertex lies out of the body, 1 being its skin. The body is taken as an oval at every y, measured
        without what is clearly fin."""
        co = self.animal.co
        sure = np.zeros(len(co), bool)
        for u, v, score, near, grown in found.values():
            sure |= (u > -.05) & (u < 1.05) & (v > .12) & (v < 1.3) & (score < .06)
        c = co[self.body & ~sure]
        at = np.linspace(self.snout, self.end, 60)
        shape = []
        for y in at:
            q = c[np.abs(c[:, 1] - y) < .02 * self.L]
            shape.append((np.quantile(np.abs(q[:, 0]), .98), np.quantile(q[:, 2], .005), np.quantile(q[:, 2], .995)) if len(q) > 12 else (np.nan,) * 3)
        shape = np.array(shape)
        ok = ~np.isnan(shape[:, 0])
        w, low, high = (np.interp(co[:, 1], at[ok], shape[ok, i]) for i in range(3))
        return np.hypot(co[:, 0] / (w + 1e-9), (co[:, 2] - (low + high) / 2) / ((high - low) / 2 + 1e-9))

    def corners(self, name):
        f = self.points['tail'] if name == 'tail' else self.points[name] if name in ('pectoral', 'pelvic') else self.median[name]
        if name == 'tail':
            c = [f['base_top'], f['base_low'], f['tip_top'], f['tip_low']]
        else:
            c = [f['front'], f['back'], f['tip_front'], f['tip_back']]
        return [np.array(q if len(q) == 3 else (0, *q), float) for q in c]

    def tip(self, name):
        f = self.median.get(name) or self.points[name]
        c = self.corners(name)
        if 'tip' in f:
            q = f['tip']
            return np.array(q if len(q) == 3 else (0, *q), float)
        return (c[2] + c[3]) / 2

    # ---- bones

    def height(self, y):
        """Middle of the body at y, from the model itself."""
        c = self.animal.co[self.solid]
        near = np.abs(c[:, 1] - y) < .02 * self.L
        if near.sum() < 6:
            near = np.argsort(np.abs(c[:, 1] - y))[:12]
        return (c[near, 2].min() + c[near, 2].max()) / 2

    def skeleton(self):
        a, p, st = self.animal, self.points, self.style
        neck, tail = p['gill']['y'], (p['tail']['base_top'][0] + p['tail']['base_low'][0]) / 2
        tail = p['tail'].get('joint', tail)
        n = st['spine']
        # the joints lie closer together towards the tail, where the body bends most
        share = np.interp(np.linspace(0, 1, n + 1), np.linspace(0, 1, 7), [0, .2381, .3968, .5423, .6746, .7937, .8995])
        self.joints = np.asarray(p.get('joints', neck + (tail - neck) * share), float)
        n = len(self.joints) - 1
        self.spine = ['chest'] + [f'spine{i + 1}' for i in range(n)]
        self.chain = ['head'] + self.spine + ['tail']
        self.curve = np.array([self.snout, *self.joints, tail, self.end])
        high = p.get('heights')
        if not high:        # a smooth line through the middle, so that a bit of fin can't put a kink in the spine
            at = np.linspace(neck, tail, 25)
            high = np.polyval(np.polyfit(at, [self.height(y) for y in at], 3), [*self.joints, tail])

        def mid(y, z):
            return np.array([0, y, z])
        ends = [*self.joints, tail]
        a.bone('root', None, (0, 0, 0), (0, .086 * self.L, 0))
        for i, name in enumerate(self.spine):
            a.bone(name, self.spine[i - 1] if i else 'root', mid(ends[i], high[i]), mid(ends[i + 1], high[i + 1]))
        a.bone('head', 'chest', mid(neck, high[0]), mid(*p['snout']))
        if self.has['jaw']:
            a.bone('jaw', 'head', mid(*p['jaw']['hinge']), mid(*p['jaw']['chin']))
        wide = [np.abs(self.animal.co[self.solid & (np.abs(self.animal.co[:, 1] - neck) < .03 * self.L), 0]).max(initial=.05 * self.L)]
        self.width = float(p['gill'].get('width', wide[0]))
        for s, side in SIDES:
            if self.has['gill']:
                g = p['gill']
                x, h = s * self.width * .8, g['height']
                a.bone('gill.' + side, 'head', (x, g['y'] - 1.22 * h, g['z']), (x * 1.2, g['y'] - .04 * h, g['z']))
            for fin, parts, to in (('pectoral', 3, 'chest'), ('pelvic', 2, None)):
                if self.has[fin]:
                    c = self.corners(fin)
                    base, tip = (c[0] + c[1]) / 2 * [s, 1, 1], self.tip(fin) * [s, 1, 1]
                    self.limb(f'{fin}{{}}.{side}', to or self.nearest(base[1]), base, tip, parts)
        for fin in self.median:
            if fin in self.fins:
                c = self.corners(fin)
                base = (c[0] + c[1]) / 2
                self.limb(fin + '{}', self.nearest(base[1] + .03 * self.L), base, self.tip(fin), 2)
        t = p['tail']
        z = high[-1]
        long = self.end - tail
        a.bone('tail', self.spine[-1], mid(tail, z), mid(tail + .28 * long, z))
        k = st['tail']
        for n, base, tip in (('upper', t['base_top'], t['tip_top']), ('lower', t['base_low'], t['tip_low'])):
            base, tip = mid(*base), mid(*tip)
            # n in t: its joints given one by one, from the base to the tip
            line = [mid(*q) for q in t[n]] if n in t else [base + (tip - base) * (.28 + .72 * i / k) for i in range(k + 1)]
            for i in range(k):
                a.bone(f'{n}{i + 1}', f'{n}{i}' if i else 'tail', line[i], line[i + 1])
        # weight of each stretch of the body, from how thick it is there
        c = self.animal.co[self.solid]
        heavy = []
        for y0, y1 in zip(self.curve, self.curve[1:]):
            q = c[(c[:, 1] >= y0) & (c[:, 1] < y1)]
            heavy.append(np.ptp(q[:, 0]) * np.ptp(q[:, 2]) * (y1 - y0) if len(q) > 5 else 0)
        heavy[-1] = 0
        self.heavy = np.asarray(p.get('heavy', np.array(heavy) / sum(heavy)), float)

    def limb(self, name, parent, base, tip, parts):
        for i in range(parts):
            self.animal.bone(name.format(i + 1), name.format(i) if i else parent, base + (tip - base) * i / parts, base + (tip - base) * (i + 1) / parts)

    def nearest(self, y):
        mid = (self.joints + np.append(self.joints[1:], self.curve[-2])) / 2
        return self.spine[int(np.abs(mid - y).argmin())]

    # ---- skin

    def weights(self):
        co, p, U = self.animal.co, self.points, self.L / 1222
        W = {n: np.zeros(len(co)) for n in self.animal.bones}
        for n, w in zip(['head'] + self.spine, chain(self.piece, self.curve[:-2])):
            W[n] += w

        def give(pick, part, bones):
            for n in W:
                W[n][pick] *= 1 - part
            for n, w in bones.items():
                W[n][pick] += part * w
        b = self.solid
        x, y, z = co[b].T
        if self.has['jaw']:
            j = p['jaw']
            (y0, z0), (y1, z1) = j['lips'], j['corner']
            gap = (z0 + (z1 - z0) * (y - y0) / (y1 - y0) - z) / U
            back = (y - y0) / (j['hinge'][0] - y0)
            give(b, ramp(gap, -1, 5) * (1 - ramp(back, .36, 1.15)), {'jaw': 1})
        if self.has['gill']:
            g = p['gill']
            h = g['height']
            e = (y - g['y']) / h + .129 * ((z - g['z']) / h) ** 2
            cover = ramp(e, -1.13, -.17) * (1 - ramp(e, -.02, .2)) * np.exp(-((z - g['z']) / h) ** 4)
            for s, side in SIDES:
                give(b, cover * (x * s > .0065 * self.L), {'gill.' + side: 1})
        for n, (pick, u, v, far, free) in self.fins.items():
            if n == 'tail':
                k = self.style['tail']
                low, share = ramp(u, .3, .7), ramp(v, .02, .5)
                bones = {'tail': 1 - share}
                starts = np.linspace(.22, .22 + .78 * (k - 1) / k, k) if k > 2 else np.array([.21, .61 + .0])
                for i, w in enumerate(chain(v, starts)):
                    bones[f'upper{i + 1}'], bones[f'lower{i + 1}'] = share * (1 - low) * w, share * low * w
                give(pick, ramp(v, 0, .12), bones)
            elif isinstance(n, tuple):
                fin, side = n
                starts, root = ([0, .35, .68], .14) if fin == 'pectoral' else ([0, .5], .3)
                give(pick, free * ramp(far, 0, root), {f'{fin}{i + 1}.{side}': w for i, w in enumerate(chain(far, starts))})
            else:
                give(pick, free * ramp(far, 0, .5), {f'{n}{i + 1}': w for i, w in enumerate(chain(far, [0, .5]))})
        if self.seam.any():
            self.animal.soften(W, self.seam, 12)
        return W

    # ---- posing

    def midline(self, side):
        """Turn of every bone for a middle line that lies `side` to the side at the places in S, as a part of the length."""
        return -np.arctan2(np.diff(side) * self.L, np.diff(self.curve))

    def bend(self, yaw, pose, centre=0.0):
        """Lay the spine along these directions and keep the middle of its weight in place."""
        curve, heavy = self.curve, self.heavy
        step = np.diff(curve)[:, None] * np.stack([-np.sin(yaw), np.cos(yaw)], 1)
        spot = np.concatenate([[[0, 0]], np.cumsum(step, 0)]) + [0, curve[0]]
        middle = ((spot[:-1] + spot[1:]) / 2 * heavy[:, None]).sum(0)
        rest = ((curve[:-1] + curve[1:]) / 2 * heavy).sum()
        neck = spot[1] + [centre * self.L - middle[0], rest - middle[1] - curve[1]]
        pose['chest'] = (turn(Z, yaw[1]), np.array([neck[0], neck[1], 0]))
        pose['head'] = (turn(Z, yaw[0] - yaw[1]), None)
        for i in range(2, len(self.chain)):
            pose[self.chain[i]] = (turn(Z, yaw[i] - yaw[i - 1]), None)

    def lobes(self, pose, angle):
        """Extra bend of the tail fin's halves: angle(half, part) in radians, half 0 above and 1 below, part 0, 1, .. outwards."""
        for h, n in enumerate(('upper', 'lower')):
            for i in range(self.style['tail']):
                pose[f'{n}{i + 1}'] = (turn(Z, angle(h, i)), None)

    def flag(self, pose, fin, inner, outer, fold=0.0):
        """Lean of a fin on the back or belly to the side, and how far it is folded back."""
        way = 1 if self.median[fin].get('up', True) else -1
        pose[fin + '1'] = (turn(Y, way * inner) @ turn(X, -way * fold), None)
        pose[fin + '2'] = (turn(Y, way * outer) @ turn(X, -way * fold * .35), None)

    def pectoral(self, pose, side, open, twist=0.0, lift=0.0, lag=(0.0, 0.0), curl=(0.0, 0.0)):
        """A side fin. `open` is the angle from lying flat back along the body. All in degrees."""
        if not self.has['pectoral']:
            return
        s = 1 if side == 'L' else -1
        c = self.corners('pectoral')
        way = self.tip('pectoral') - (c[0] + c[1]) / 2
        modelled = np.degrees(np.arctan2(way[0], way[1]))
        ray, across = way * [s, 1, 1], np.array([way[1] * s, -way[0], 0])
        R = turn(Z, -s * rad(open - modelled)) @ turn(across, rad(lift)) @ turn(ray, s * rad(twist))
        pose['pectoral1.' + side] = (R, None)
        for j in (0, 1):
            pose[f'pectoral{j + 2}.{side}'] = (turn(Z, -s * rad(lag[j])) @ turn(ray, s * rad(curl[j])), None)

    def pelvic(self, pose, side, fold, spread, tip=0.0):
        if self.has['pelvic']:
            s = 1 if side == 'L' else -1
            pose['pelvic1.' + side] = (turn(Y, s * rad(-spread)) @ turn(X, rad(fold)), None)
            pose['pelvic2.' + side] = (turn(Y, s * rad(-tip)) @ turn(X, rad(tip * .5)), None)

    def breathe(self, pose, open):
        """Mouth and gill covers work against each other: water in, water out. `open` runs from -1 to 1."""
        if self.has['jaw']:
            pose['jaw'] = (turn(X, rad(2.6 + 2.6 * open)), None)
        if self.has['gill']:
            for s, side in SIDES:
                pose['gill.' + side] = (turn(Z, -s * rad(2.0 - 2.2 * open)), None)

    def place(self, fin):
        """Where on the body a fin stands, 0 to 1."""
        f, c = self.median[fin], self.corners(fin)
        return f.get('at', (.5 * (c[0][1] + c[1][1]) - self.snout) / self.L + .04)

    # ---- swim

    def effort(self, t):
        return 1 + waves(t, self.swim_seconds, (1, .24, .02), (2, .13, .31), (3, .05, .7))

    def beat(self, t):
        """Beats of the tail so far. They come faster where the effort is greater."""
        T = self.swim_seconds
        return self.style['beats'] * t / T + waves(t, T, (1, .3, -.23), (2, .075, .06))

    def swim_line(self, t, s):
        a, b, c = self.style['wide']
        return self.effort(t - .16 * s) * (a + b * s + c * s * s) * np.sin(tau * (self.beat(t) - s / self.style['wave'])) \
            + .012 * (s - .35) ** 2 * waves(t, self.swim_seconds, (1, 1, .4))

    def push(self, t, s, late=0.0):
        """Speed of the water across the fin at s, about -1 to 1."""
        d, t = 1 / 240, t - late
        return (self.swim_line(t + d, s) - self.swim_line(t - d, s)) / (2 * d) / 1.35 * (2.5 / self.rate)

    def swim(self, t):
        p, T, push, flow, beat = {}, self.swim_seconds, self.push, self.style['flow'], self.beat(t)
        side = np.array([self.swim_line(t, s) for s in self.S])
        self.bend(self.midline(side), p, ((side[:-1] + side[1:]) / 2 * self.heavy).sum())
        # the water holds the tips of the tail back; the lower half answers a little later
        size, late = ((.10, .26), (.02, .05)) if self.style['tail'] == 2 else ((.10, .17, .22), (.02, .055, .10))
        self.lobes(p, lambda h, i: flow * size[i] * push(t, 1, (late[i] + h * (.015 + .003 * i)) * flow))
        for fin, f in self.median.items():
            at, up = self.place(fin), f.get('up', True)
            a, b = (.55, .9) if up else (.40, .6)
            self.flag(p, fin, -a * push(t, at, .02), -b * flow * push(t, at, .06 * flow),
                      rad(5 + 4 * self.effort(t)) if up else rad(3 + 3 * self.effort(t)))
        for s, side in SIDES:
            roll = tau * (beat + (0 if s > 0 else .5))
            # held back along the body, trembling with the beat, opened now and then to steer
            steer = max(0, waves(t, T, (1, 1, .55 if s > 0 else .12), (2, .5, .2 if s > 0 else .73)) - .55)
            a = 25 + 3.5 * sin(roll) + 20 * steer
            b = 25 + 3.5 * sin(roll - .9) + 20 * steer
            self.pectoral(p, side, a, twist=6 * sin(roll + .8) - 16 * steer, lift=-4 + 3 * sin(roll - .5),
                          lag=((b - a) * .7 - 3, 3.5 * sin(roll - 1.6) - 4), curl=(4 * sin(roll - .4), 6 * sin(roll - 1)))
            self.pelvic(p, side, 12 + 3 * sin(roll - .6), -6 + 4 * sin(roll), 7 * flow * sin(roll - 1.2))
        self.breathe(p, waves(t, T, (5, .55, .1), (1, .15, .3)) - .25)
        root = turn(Y, rad(waves(t, T, (1, 2.2, .1), (2, 1.1, .6)) + 1.4 * sin(tau * beat - 1))) \
            @ turn(X, rad(waves(t, T, (1, 1.5, .45), (3, .5, .2))))
        p['root'] = (root, self.L * np.array([0, waves(t, T, (1, .006, .5)), waves(t, T, (1, .010, .7), (2, .004, .1))]))
        return p

    # ---- idle

    def scull(self, t, side):
        """Strokes of a side fin so far. Left and right take turns."""
        T = self.idle_seconds
        return 15 * t / T + waves(t, T, (1, .28, .1), (2, .13, .62), (3, .05, .3)) + (0 if side == 'L' else .5)

    def hover_beat(self, t):
        T = self.idle_seconds
        return 7 * t / T + waves(t, T, (1, .16, .8), (2, .07, .4))

    def hover_line(self, t, s):
        T = self.idle_seconds
        strong = 1 + waves(t, T, (1, .35, .6), (3, .2, .2))
        return strong * (.003 - .012 * s + .036 * s ** 2) * np.sin(tau * (self.hover_beat(t) - s / (1.17 * self.style['wave']))) \
            + .045 * (s - .3) * abs(s - .3) * waves(t, T, (1, .8, .2), (2, .5, .75))

    def idle(self, t):
        def row(c):     # place in the stroke, -1 back, 1 front: a quick push back and a slower way forward
            return cos(tau * c + .42 * sin(tau * c))
        p, T, flow = {}, self.idle_seconds, self.style['flow']
        self.bend(self.midline(np.array([self.hover_line(t, s) for s in self.S])), p, waves(t, T, (1, .006, .3), (2, .003, .8)))
        # A slow ripple runs down the back edge of the tail: the two halves are out of step.
        c, big = self.hover_beat(t), 1 + waves(t, T, (2, .3, .15))

        def ripple(late, size):
            return rad(size) * big * sin(tau * (c - late))
        self.lobes(p, lambda h, i: ripple(1.05 + .28 * h + (.15 + .02 * h) * i, flow * (5, 9, 10)[i]))
        for fin, f in self.median.items():
            if f.get('up', True):
                self.flag(p, fin, ripple(.7, 4) + rad(waves(t, T, (3, 1.6, .2))), ripple(.9, 8 * flow), rad(waves(t, T, (1, 4, .3), (2, 3, .6)) - 1))
            else:
                self.flag(p, fin, ripple(.85, 3), ripple(1.05, 6 * flow), rad(waves(t, T, (1, 2, .7), (3, 1, .1))))
        for s, side in SIDES:
            c1 = self.scull(t, side)
            size = 1 + waves(t, T, (1, .16, .2 if s > 0 else .6), (3, .13, .5 if s > 0 else .15))
            middle = 54 + waves(t, T, (2, 5, .3 if s > 0 else .8))

            def open(late):
                return middle + 23 * size * row(c1 - late)

            def blade(late):    # broad side to the water on the way back, edge first on the way forward
                return -8 + 30 * size * sin(tau * (c1 - late) + .3)
            self.pectoral(p, side, open(0), twist=blade(.0), lift=6 * sin(tau * c1 + 2.2) - 2,
                          lag=(.75 * (open(.09) - open(0)), .8 * (open(.2) - open(.09))),
                          curl=(.55 * (blade(.08) - blade(0)), .6 * (blade(.17) - blade(.08))))
            w = 4 * t / T + (0 if s > 0 else .37)
            self.pelvic(p, side, 2 + 4 * sin(tau * w), 2 + 5 * sin(tau * w + 1.1), 7 * flow * sin(tau * w - .8))
        breath = 11 * t / T + waves(t, T, (1, .12, .2), (2, .08, .5))
        self.breathe(p, sin(tau * breath) * (1 + waves(t, T, (1, .25, .4), (3, .15, .1))) * .85)
        push = .5 * (row(self.scull(t, 'L') - .1) - row(self.scull(t, 'R') - .1)) if self.has['pectoral'] else 0
        root = turn(Y, rad(waves(t, T, (1, 2.6, .15), (2, 1.3, .5), (3, .6, .8)) + .9 * push)) \
            @ turn(X, rad(waves(t, T, (1, 2.4, .55), (2, 1.1, .2), (3, .5, .4)))) \
            @ turn(Z, rad(waves(t, T, (1, 1.8, .8), (2, .8, .3)) + .8 * push))
        p['root'] = (root, self.L * np.array([0, waves(t, T, (1, .008, .1), (3, .003, .6)), waves(t, T, (1, .014, .35), (2, .007, .9), (3, .003, .5))]))
        return p

    # ---- dart: bends into a C, whips straight, weaker beats, then glides

    def dart_yaw(self, t):
        def bend(s):
            return (17 * pulse(t, .085, .085) * (1 - .35 * s)
                    - 15 * pulse(t, .150 + .055 * s, .075) * (.25 + .85 * s)
                    + 9.5 * pulse(t, .245 + .075 * s, .085) * (.05 + .95 * s)
                    - 5.5 * pulse(t, .345 + .085 * s, .095) * s
                    + 2.6 * pulse(t, .455 + .10 * s, .12) * s
                    - 1.0 * pulse(t, .59 + .10 * s, .15) * s)
        inner = self.S[1:-1]
        yaw = np.concatenate([[0], np.cumsum([rad(float(bend(s))) for s in inner])]) * self.style['turn'] * 8 / len(inner)
        return yaw - (yaw * self.heavy).sum() / self.heavy.sum()

    def dart_push(self, t):
        """Sideways speed of the end of the tail, about -1 to 1."""
        ahead = np.cumsum(self.heavy)

        def spot(t):
            return -(np.sin(self.dart_yaw(t)) * np.diff(self.curve) * ahead).sum() / self.L
        return float(np.tanh((spot(t + 1 / 240) - spot(t - 1 / 240)) * 120 / 5))

    def dart(self, t):
        p, push, flow = {}, self.dart_push, self.style['flow']
        self.bend(self.dart_yaw(t), p)
        late = (.008, .02, .034)
        self.lobes(p, lambda h, i: ((.30, .45) if self.style['tail'] == 2 else (.30, .34, .34))[i] * push(t - late[i] * flow - (.004 + .002 * i) * h))
        # everything that would brake is laid flat for the burst and opens again as it slows down
        flat = float(ramp(t, 0, .07) * (1 - ramp(t, .5, .97)))
        for fin, f in self.median.items():
            a, b, fold = (.25, .4, 24) if f.get('up', True) else (.2, .3, 15)
            self.flag(p, fin, -a * push(t - .01), -b * flow * push(t - .03 * flow), rad(fold * flat))
        brake = float(pulse(t, .80, .19))
        for s, side in SIDES:
            self.pectoral(p, side, 43 - 23 * flat + 17 * brake, twist=-14 * brake, lift=-3 * flat,
                          lag=(-4 * flat - 5 * brake, -5 * flat - 7 * brake))
            self.pelvic(p, side, 20 * flat, -7 * flat, 4 * brake)
        self.breathe(p, -1 + 1.7 * float(pulse(t, .10, .10)) + .8 * float(pulse(t, .7, .3)))
        p['root'] = (turn(Y, rad(9 * float(pulse(t, .12, .12)) - 4 * float(pulse(t, .27, .14)))) @ turn(X, rad(-2.5 * float(pulse(t, .3, .3)))), None)
        return p

    def finish(self):
        a = self.animal
        a.clip('swim', self.swim_seconds, self.swim)
        a.clip('idle', self.idle_seconds, self.idle)
        a.clip('dart', self.dart_seconds, self.dart)
        speed = .6 * self.rate
        print(f'SPEED swim suits {speed:.2f} body lengths a second = {speed * self.L:.3f} units a second at scale 1')
        a.save()
