"""One skeleton for insects with two pairs of wings, and movements for two ways of flying. See GUIDE.md.

    fly = Insect(Animal('dragonfly', source='.../dragonfly.glb'), POINTS, style='dragonfly')
    fly.finish()

    style       clips                                   for
    butterfly   fly, rest, land                         butterflies, moths, damselflies at rest (wings close above the back)
    dragonfly   fly, hover, rest                        dragonflies (wings stay open; front and hind pair beat out of step)

POINTS says where things are on the model, which faces -Y with z up. All limbs are given for its own left side, x > 0.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from animals_common import *

rad = np.radians
SIDES = ((1, 'L'), (-1, 'R'))
PARTS = ('thigh', 'shin', 'foot')


def swing(a, b):
    """Shortest turn from direction a to b."""
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
    c = np.cross(a, b)
    n = np.linalg.norm(c)
    return np.eye(3) if n < 1e-9 else turn(c, float(np.arctan2(n, a @ b)))


def mirror(v, s):
    return np.array([v[0] * s, v[1], v[2]], float)


class Insect:
    def __init__(self, animal, points, style='butterfly', weights=None, **change):
        self.animal, self.points, self.style = animal, points, style
        p = points
        self.pairs = [n for n in ('fore', 'hind') if n in p]
        self.span = float(np.ptp(animal.co[:, 0]))
        self.U = self.span / 1222
        self.big = self.span / .4                       # sizes below were tuned on a wingspan of 0.4
        self.legs = [[np.array(q, float) for q in leg] for leg in p.get('legs', [])]
        self.stands = p.get('stands', list(range(len(self.legs))))
        self.stride = np.mean([np.linalg.norm(np.diff(l, axis=0), axis=1).sum() for l in self.legs]) / (236 * self.U) if self.legs else 1
        self.beats = change.get('beats', 10)            # a second, for dragonflies
        self.skeleton()
        animal.build(weights(self) if weights else self.weights())
        getattr(self, 'plan_' + style)()

    # ---- bones

    def skeleton(self):
        a, p = self.animal, self.points
        head, nose, tail = (np.array([0, *p[k]]) for k in ('neck', 'nose', 'tail'))
        waist = [np.array([0, *q]) for q in p['abdomen']]
        chest = np.array([0, *p.get('chest', (np.array(p['neck']) + p['abdomen'][0]) / 2)])
        a.bone('root', None, (0, 0, 0), (0, 88 * self.U, 0))
        a.bone('thorax', 'root', chest, chest + [0, -66 * self.U, 2 * self.U])
        a.bone('head', 'thorax', head, nose)
        ends = waist[1:] + [tail]
        self.back = [f'abdomen{i + 1}' for i in range(len(waist))]
        for i, n in enumerate(self.back):
            a.bone(n, self.back[i - 1] if i else 'thorax', waist[i], ends[i])
        self.trunk_at = [nose[1], head[1], *(q[1] for q in waist)]
        self.way, self.long, self.at, self.lines = {}, {}, {}, {}
        for n in self.pairs:
            w = p[n]
            root, tip = np.array(w['root'], float), np.array(w['tip'], float)
            self.long[n] = np.linalg.norm(tip - root)
            self.way[n] = (tip - root) / self.long[n]
            self.at[n] = w.get('joints', [0, .25, .5, .75] if n == 'fore' else [0, .36, .7])
        self.feel = [np.array(q, float) for q in p.get('feeler', [])]
        for s, side in SIDES:
            for n in self.pairs:
                root, rise = np.array(p[n]['root'], float), p[n].get('rise', 0)
                self.lines[n, side] = [mirror(root + self.way[n] * self.long[n] * r + [0, 0, rise * min(1, 3 * r)], s) for r in [*self.at[n], 1]]
                self.limb(n + '{}.' + side, 'thorax', self.lines[n, side])
            if self.feel:
                self.lines['feeler', side] = [mirror(q, s) for q in self.feel]
                self.limb('feeler{}.' + side, 'head', self.lines['feeler', side])
            for i, leg in enumerate(self.legs):
                self.lines['leg', i, side] = J = [mirror(q, s) for q in leg]
                for k, part in enumerate(PARTS):
                    a.bone(f'{part}{i + 1}.{side}', f'{PARTS[k - 1]}{i + 1}.{side}' if k else 'thorax', J[k], J[k + 1])

    def limb(self, name, parent, line):
        for i in range(len(line) - 1):
            self.animal.bone(name.format(i + 1), name.format(i) if i else parent, line[i], line[i + 1])

    # ---- skin

    def trunk(self, y):
        return dict(zip(['head', 'thorax'] + self.back, chain(y, self.trunk_at)))

    def weights(self):
        co, part = self.animal.co, self.animal.parts()
        sizes = np.bincount(part)
        kinds = len(sizes)
        mean = lambda v: np.bincount(part, v) / sizes

        def extent():
            low, high = np.full((kinds, 3), np.inf), np.full((kinds, 3), -np.inf)
            np.minimum.at(low, part, co)
            np.maximum.at(high, part, co)
            return high - low
        size = np.linalg.norm(extent(), axis=1)
        middle = np.abs(mean(co[:, 0]))
        main = int(np.where(middle < .02 * self.span, sizes, 0).argmax())
        names = list(self.lines)
        along, off = {}, {}
        score = np.full((len(names), kinds), np.inf)
        for i, n in enumerate(names):
            along[n], off[n] = on_line(co, self.lines[n])
            long = np.linalg.norm(np.diff(self.lines[n], axis=0), axis=1).sum()
            allowed = .5 if n[0] in self.pairs else .15
            fit = mean(off[n]) / long / allowed
            wrong = np.sign(mean(co[:, 0])) * (1 if n[-1] == 'L' else -1) < 0
            score[i] = np.where((fit < 1) & (size > .35 * long) & (sizes > 6) & ~wrong, mean(off[n]) * (1 if n[0] in self.pairs else .5), np.inf)
        score[:, main] = np.inf
        choice = np.where(np.isfinite(score.min(0)), score.argmin(0), -1)
        owner = choice[part]
        loose = set(choice.tolist())
        # Limbs that have grown together with the body: what lies close to the limb's line and sticks out.
        body = part == main
        for i, n in enumerate(names):
            if i in loose:
                continue
            line = np.array(self.lines[n])
            long = np.linalg.norm(np.diff(line, axis=0), axis=1).sum()
            s = 1 if n[-1] == 'L' else -1
            if n[0] in self.pairs:
                flat = np.cross(line[-1] - line[0], Y)
                flat /= np.linalg.norm(flat)
                pick = (co[:, 0] * s > line[0][0] * s) & (np.abs((co - line[0]) @ flat) < .10 * long) & (off[n] < .5 * long) & (along[n] > .04 * long)
                better = [off[m] for m in names if m != n and m[0] in self.pairs and m[-1] == n[-1]]
                if better:
                    pick &= off[n] <= np.min(better, 0)
            else:
                pick = (off[n] < .06 * long) & (along[n] > .05 * long) & (co[:, 0] * s > 0)
            owner[body & pick] = i
        y = co[:, 1].copy()
        small = (size < .2 * np.ptp(co[:, 1])) & (np.arange(kinds) != main)
        y[small[part]] = mean(co[:, 1])[part][small[part]]
        W = {n: np.zeros(len(co)) for n in self.animal.bones}
        for n, w in self.trunk(y).items():
            W[n][:] = w
        for i, n in enumerate(names):
            pick = owner == i
            if not pick.any():
                print('NOTHING FOUND for', n, '- check its points')
                continue
            line = np.array(self.lines[n])
            runs = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(line, axis=0), axis=1))])
            t = along[n][pick]
            if n[0] == 'leg':
                k, a = ramp(t, runs[1] * .88, runs[1] + .12 * (runs[2] - runs[1])), ramp(t, runs[2] - .1 * (runs[2] - runs[1]), runs[2] + .15 * (runs[3] - runs[2]))
                own = {f'thigh{n[1] + 1}.{n[2]}': 1 - k, f'shin{n[1] + 1}.{n[2]}': k * (1 - a), f'foot{n[1] + 1}.{n[2]}': k * a}
            else:
                if n[0] in self.pairs:      # measured straight along the wing, over its whole width
                    t = (co[pick] - line[0]) @ ((line[-1] - line[0]) / np.linalg.norm(line[-1] - line[0]))
                own = {f'{n[0]}{j + 1}.{n[1]}': w for j, w in enumerate(chain(t, runs[:-1]))}
            share = np.ones(len(t)) if i in loose else ramp(t, 0, .1 * runs[-1])
            for m in W:
                W[m][pick] *= 1 - share
            for m, w in own.items():
                W[m][pick] += share * w
        print('PARTS', kinds, {' '.join(map(str, n)): int((owner == i).sum()) for i, n in enumerate(names)}, 'body', int((owner < 0).sum()))
        return W

    # ---- posing

    def wing(self, pose, name, s, side, up, forward=0.0, trail=0.0, bends=(), twists=()):
        """up: angle of the stroke, 0 as modelled and 90 upright. trail: how far the back edge is raised. bends, twists: extra
        for each bone further out. All in degrees."""
        if name not in self.pairs:
            return
        pose['wing', name, side] = np.array([up, forward, trail, *bends, *twists])      # kept for landing
        way = mirror(self.way[name], s)
        lift = np.cross(way, Z)
        pose[f'{name}1.{side}'] = (turn(Y, -s * rad(up)) @ turn(Z, -s * rad(forward)) @ turn(way, s * rad(trail)), None)
        for i in range(min(len(bends), len(self.at[name]) - 1)):
            pose[f'{name}{i + 2}.{side}'] = (turn(lift, rad(bends[i])) @ turn(way, s * rad(twists[i])), None)

    def point_leg(self, pose, i, side, ways, parent):
        """Point thigh, shin and foot in these directions (of the scene, not of the body)."""
        J, before = self.lines['leg', i, side], parent
        for k, part in enumerate(PARTS):
            R = swing(J[k + 1] - J[k], np.asarray(ways[k], float))
            pose[f'{part}{i + 1}.{side}'] = (before.T @ R, None)
            before = R

    def stand(self, pose, i, side, ankle):
        """Bend the leg so that its ankle is at this place and the foot lies as modelled."""
        A, a = self.animal.world(pose)['thorax']
        hip0, knee0, ankle0, toe0 = self.lines['leg', i, side]
        hip = A @ hip0 + a
        m, n = np.linalg.norm(knee0 - hip0), np.linalg.norm(ankle0 - knee0)
        d = ankle - hip
        r = min(np.linalg.norm(d), (m + n) * .999)
        d = d / np.linalg.norm(d)
        x = (m * m - n * n + r * r) / (2 * r)
        high = (knee0 - hip0) - ((knee0 - hip0) @ d) * d
        knee = hip + d * x + high / np.linalg.norm(high) * np.sqrt(max(m * m - x * x, 0))
        self.point_leg(pose, i, side, (knee - hip, ankle - knee, toe0 - ankle0), A)

    def fold_legs(self, pose, which, wag=0.0, stir={}):
        """Folded against the chest, the first pair forwards under the head."""
        root = pose['root'][0]
        folded = (((.36, -.76, -.32), (-.25, .93, .03), (-.12, .92, -.12)), ((.42, .55, -.60), (-.10, .97, .05), (-.05, .95, -.25)),
                  ((.36, .85, -.36), (-.12, .98, -.08), (-.05, .95, -.25)))
        for s, side in SIDES:
            for i in which:
                ways = [root @ (mirror(w, s) + [0, 0, k * wag * (1 + .3 * i) + stir.get(side, 0) * (-.03, -.03, 0)[k - 1]]) for k, w in enumerate(folded[min(i, 2)], 1)]
                self.point_leg(pose, i, side, ways, root)

    def feeler(self, pose, s, side, lift, spread, bend, sway):
        n = len(self.feel) - 1
        if n < 1:
            return
        pose['feeler1.' + side] = (turn(Z, -s * rad(spread)) @ turn(X, -rad(lift)), None)
        for i in range(1, n):
            part = (.25, .4, .35)[i - 1] if n == 4 else 1 / (n - 1)
            pose[f'feeler{i + 1}.{side}'] = (turn(Z, -s * rad(sway * part)) @ turn(X, -rad(bend * part)), None)

    def tail(self, pose, angle):
        """angle(x): degrees upwards, for four equal stretches; x runs from 0 at the waist to 3 at the end."""
        n = len(self.back)
        for i, b in enumerate(self.back):
            pose[b] = (turn(X, rad(angle((i + .5) * 4 / n - .5) * 4 / n)), None)

    def ankle(self, t, i, side):
        """Feet stand still, and are lifted one at a time to a place close by. Over the clip they come back."""
        s, k = 1 if side == 'L' else -1, self.U * self.stride
        dx, dy = self.points.get('stance', {}).get(i, (0, 0))
        spot, up = self.lines['leg', i, side][2] + np.array([s * dx, dy, 0]), 0
        for start, leg, where, (dx, dy) in self.shifts:
            if (leg, where) == (i, side):
                spot = spot + np.array([dx * s, dy, 0]) * k * float(ramp(t, start, start + self.step))
                up += sin(pi * np.clip((t - start) / self.step, 0, 1)) ** 2
        return spot + np.array([0, 0, 15 * k * up])

    # ---- butterfly: fly

    def plan_butterfly(self):
        self.fly_seconds = T = 2.4
        # Highest and lowest point of each beat: frame, angle. Down is quicker than up. Five beats, a glide, four beats.
        beats = [(0, 82), (4.6, -38), (11, 84), (15.2, -43), (21, 80), (25.6, -34), (32, 83), (37, -40), (44, 76), (49, -27), (56, 62),
                 (62, 15), (76, 21), (88, 17), (97, 66), (102, -30), (109, 82), (113.6, -42), (120, 84), (124.8, -37), (132, 79), (136.6, -36)]
        self.stroke = stroke = keys(T, [(f / 60, a) for f, a in beats])
        self.tips = [stroke] + [stroke.spring(h, .7) for h in (56, 23, 13.5)]
        self.rate = Track(T, stroke.speed().values / 2300).spring(26, .8)       # about -1 to 1
        self.rate2 = self.rate.spring(18, .8)
        self.weight = stroke.spring(7.5, .55)                                    # the body answers the wings
        self.tail_swing = [stroke.spring(h, .5) for h in (11, 9, 7.6, 6.6)]
        self.level = float(stroke.values.mean())
        self.shiver = self.weight.spring(9, .3)
        self.rest_seconds, self.step = 10.0, .22
        self.closed = keys(10.0, [(0, 83), (.55, 81.5), (1.0, 83), (3.3, 41), (4.0, 45), (4.5, 40), (5.3, 58), (6.7, 24), (7.05, 27),
                                  (7.95, 80), (8.25, 74), (8.9, 83), (9.5, 82)]).spring(3.2, .8)
        self.follow = [self.closed.spring(h, .75) for h in (5, 3.2)]
        a, b = (self.stands + self.stands)[-2:] if self.stands else (1, 2)
        self.shifts = [(1.3, a, 'L', (4, -13)), (2.05, b, 'R', (-3, 12)), (5.45, a, 'R', (5, 11)), (5.85, b, 'L', (-6, -12)),
                       (7.5, a, 'L', (-4, 13)), (8.15, b, 'R', (3, -12)), (8.75, a, 'R', (-5, -11)), (9.2, b, 'L', (6, 12))]
        self.search()
        self.touch = .50
        self.clips = [('fly', T, self.fly_butterfly), ('rest', 10.0, self.rest_butterfly), ('land', 1.3, self.land_butterfly)]
        self.speed = 1.75 * self.span

    def search(self):
        """The feelers feel around, each for itself, their ends late."""
        T = self.rest_seconds
        self.feels = {side: [noise(T, (2, .6, o), (5, .55, o + .3), (9, .35, o * 2), (14, .16, o * 3)) for o in offsets]
                      for side, offsets in (('L', (.0, .21, .43)), ('R', (.57, .78, .11)))}
        self.late_feels = {side: [f.spring(2.6, .45) for f in self.feels[side]] for side in self.feels}

    def fly_butterfly(self, t):
        p, T, stroke, level, rate2 = {}, self.fly_seconds, self.stroke, self.level, self.rate2
        lean = waves(t, T, (1, 5, .1), (2, 3, .55), (3, 2, .3))
        b = (self.weight(t) - level) / 60
        pitch = -13 + 5.5 * b + waves(t, T, (1, 3, .35))
        p['root'] = (turn(Z, rad(waves(t, T, (1, 3, .8), (2, 2, .2)))) @ turn(Y, rad(lean)) @ turn(X, rad(pitch)),
                     self.big * np.array([.010 * waves(t, T, (1, 1, .35), (2, .5, .8)), .004 * b, -.019 * b + .010 * waves(t, T, (1, 1, .62))]))
        shake = (self.shiver(t) - level) / 60
        for s, side in SIDES:
            late = .0 if s > 0 else .002                    # never perfectly together
            a = [f(t - late) for f in self.tips]
            v = self.rate(t - late)
            up = a[0] - s * lean * .5 * (1 - abs(a[0]) / 90)
            forward = -4 - 5 * (a[0] - 20) / 60
            self.wing(p, 'fore', s, side, up, forward, trail=-13 * v,
                      bends=[a[i + 1] - a[i] for i in range(3)], twists=[-4 * v, -6 * rate2(t - late), -7 * rate2(t - late)])
            # The hindwing comes a little late, but on the way down the forewing lies on it and takes it along.
            behind = stroke(t - late - .0045) - a[0]
            behind *= 1 if behind < 0 else .5
            self.wing(p, 'hind', s, side, up - 2.6 + behind, forward * .5, trail=-7 * v,
                      bends=[(a[2] - a[0]) * .45, (a[3] - a[1]) * .5], twists=[-5 * rate2(t - late), -7 * rate2(t - late - .006)])
            self.feeler(p, s, side, 7 + 5 * shake + waves(t, T, (1, 3, .2 if s > 0 else .7)), -8, 6 - 9 * shake, waves(t, T, (2, 5, .4 if s > 0 else .1)))
        self.fold_legs(p, range(len(self.legs)), wag=.10 * shake)
        # The abdomen swings against the wings, its end last.
        self.tail(p, lambda x: np.interp(x, range(4), (-1.5, -2, -2, -1.5)) - np.interp(x, range(4), [c * (f(t) - level) / 60 for c, f in zip((4, 4.5, 4.5, 4), self.tail_swing)]))
        p['head'] = (turn(X, rad(-.6 * (pitch + 13) + 7)), None)
        return p

    # ---- butterfly: rest

    def rest_butterfly(self, t):
        p, T, closed, U = {}, self.rest_seconds, self.closed, self.U
        open = max(0, 83 - closed(t)) / 60                        # 0 shut, 1 wide open
        breath = sin(tau * (6 * t / T + .06 * sin(tau * t / T)))
        jolt = sum(sin(pi * np.clip((t - a) / self.step, 0, 1)) ** 2 * (1 if w == 'L' else -1) for a, _, w, _ in self.shifts)
        p['root'] = (turn(Y, rad(waves(t, T, (1, .8, .3), (3, .5, .1)) + .9 * jolt))
                     @ turn(X, rad(-5 + 1.6 * open + waves(t, T, (1, .8, .6), (2, .6, .2)))) @ turn(Z, rad(waves(t, T, (1, 1.3, .1), (2, .7, .6)))),
                     U * np.array([waves(t, T, (1, 2.5, .2), (2, 1.5, .7)) - 1.5 * jolt, waves(t, T, (1, 3, .5)), 4 + 1.6 * waves(t, T, (2, 1, .1), (3, .6, .4)) - 2 * open]))
        for s, side in SIDES:
            uneven = s * waves(t, T, (2, 1.0, .3), (3, .8, .8)) * open
            a, b, c = closed(t), self.follow[0](t), self.follow[1](t)
            # Shut, the forewings slide back between the hindwings.
            self.wing(p, 'fore', s, side, a + uneven - .6 * (1 - open), -50 + 42 * open ** .8,
                      bends=((b - a) * .5, (b - a) * .5, c - b), twists=(0, .4 * (c - a), .4 * (c - a)))
            self.wing(p, 'hind', s, side, a + uneven - 3.1 - .2 * (1 - open), -3 + 4 * open, bends=((b - a) * .7, c - b), twists=(.2 * (c - a), .3 * (c - a)))
            f, g = self.feels[side], self.late_feels[side]
            self.feeler(p, s, side, 4 + 13 * f[0](t), -4 + 12 * f[1](t), 10 * g[0](t) + 4 * f[2](t), 12 * g[1](t))
        self.keep_feet(p, t, {side: 1 / 3 + .5 * waves(t, T, (1, 1, .3 if s > 0 else .8)) for s, side in SIDES})
        self.tail(p, lambda x: np.interp(x, range(4), (-1.2, -1.2, -1.0, -.8)) + np.interp(x, range(4), (.5, .6, .7, .8)) * breath - 1.2 * open)
        p['head'] = (turn(Z, rad(waves(t, T, (1, 2.5, .7), (3, 1.6, .2)))) @ turn(X, rad(3 + waves(t, T, (2, 1.6, .5), (5, .7, .1)))), None)
        return p

    def keep_feet(self, p, t, stir):
        for s, side in SIDES:
            for i in self.stands:
                self.stand(p, i, side, self.ankle(t, i, side))
        # Butterflies like the monarch don't stand on the front pair and keep it folded against the chest.
        self.fold_legs(p, [i for i in range(len(self.legs)) if i not in self.stands], stir=stir)

    # ---- butterfly: land, from the first moment of fly to the first moment of rest. Played once

    def land_butterfly(self, t):
        U, touch = self.U, self.touch
        a, b = self.fly_butterfly(t), self.rest_butterfly(0)
        settle, flare = float(ramp(t, .28, .95)), float(pulse(t, .30, .28))
        # the abdomen is lifted clear of the ground before the feet touch
        p = blend(a, b, lambda n: ramp(t, .08, .46) if n.startswith('abdomen') else ramp(t, .16, .60) if n == 'root' else settle)
        # It rears up to brake, comes down on its feet and sinks a little into its legs.
        high = float(ramp(t, .20, touch + .04))
        dip = sin(tau * (t - touch) / .30) * np.exp(-(t - touch) / .11) if t > touch else 0
        o = a['root'][1] * (1 - high) + b['root'][1] * high + self.big * np.array([0, 0, .022 * float(pulse(t, .24, .24)) - .0085 * dip])
        p['root'] = (p['root'][0] @ turn(X, rad(-20 * flare)), o)
        fold, since = float(ramp(t, .52, .95)), t - touch - .04
        quiver = 6 * sin(tau * since / .24) * np.exp(-since / .16) if since > 0 else 0
        top = self.fly_butterfly(touch + .04)
        for s, side in SIDES:
            for name in self.pairs:
                n = 3 if name == 'fore' else 2
                # the last stroke ends as it touches down: the wings stay up and only tremble
                w = (top if since > 0 else a)['wing', name, side] * (1 - fold) + b['wing', name, side] * fold
                w[0] -= max(0, quiver)
                self.wing(p, name, s, side, w[0], w[1], w[2], w[3:3 + n], w[3 + n:])
        A, c = self.animal.world(p)['thorax']
        out, down = float(ramp(t, .06, .36)), float(ramp(t, touch - .08, touch + .02))
        for s, side in SIDES:
            for i in self.stands:
                goal = self.ankle(0, i, side)
                self.stand(p, i, side, (A @ (goal + U * np.array([0, -16, -8])) + c) * (1 - down) + goal * down)
        legs = tuple(f'{part}{i + 1}' for i in self.stands for part in PARTS)
        if legs:
            p.update(blend({n: a[n] for n in self.animal.order if n.startswith(legs)}, {n: p[n] for n in self.animal.order if n.startswith(legs)}, out))
        return p

    # ---- dragonfly

    def plan_dragonfly(self):
        self.fly_seconds, self.hover_seconds, self.rest_seconds, self.step = 2.0, 4.0, 9.0, .16
        self.stroke = {}
        for clip, T, apart in (('fly', 2.0, .25), ('hover', 4.0, .46)):     # hindwings ahead of the forewings, in beats
            for name, lead in (('fore', 0), ('hind', apart)):
                grid = np.arange(GRID) * T / GRID
                c = [round(self.beats * T) * t / T + lead + waves(t, T, (1, .15, .2), (3, .05, .6)) for t in grid]
                size = [1 + waves(t, T, (1, .10, .1), (2, .08, .45), (5, .05, .7)) for t in grid]
                self.stroke[clip, name] = Track(T, [z * 38 * cos(tau * q + .25 * sin(tau * q)) for q, z in zip(c, size)])
        self.swift = 38 * tau * self.beats                                   # fastest turn of a wing, degrees a second
        self.speeds = {k: Track(f.period, f.speed().values / self.swift) for k, f in self.stroke.items()}
        T = self.rest_seconds
        # The head jerks from one thing to the next.
        self.look = keys(T, [(0, 0), (.7, 0), (.82, 24), (1.9, 25), (2.0, -9), (3.3, -8), (3.42, -30), (4.3, -29), (4.42, 5), (6.1, 6), (6.2, 31), (6.9, 30), (7.02, 0)])
        self.tilt = keys(T, [(0, 0), (1.9, 2), (2.0, -13), (3.3, -12), (3.42, 6), (6.1, 5), (6.2, 17), (6.9, 16), (7.02, 0)])
        # Wings lie open. They are lowered in steps, and flicked now and then.
        self.lie = keys(T, [(0, 0), (1.1, 0), (1.3, -7), (2.6, -7), (2.8, -13), (5.1, -13), (5.2, 17), (5.29, -10), (5.38, 13), (5.55, -3), (5.9, 0)]).spring(12, .6)
        self.lie2 = self.lie.spring(9, .5)
        self.raise_tail = keys(T, [(0, 0), (2.4, 0), (3.6, 5), (5.0, 4.5), (5.8, -1), (7.5, 0)])
        s = self.stands
        self.shifts = [(1.5, s[0], 'L', (5, -9)), (3.9, s[-1], 'R', (4, 9)), (6.4, s[0], 'L', (-5, 9)), (7.6, s[-1], 'R', (-4, -9))] if s else []
        self.search()
        self.clips = [('fly', 2.0, self.fly_dragonfly), ('hover', 4.0, self.hover_dragonfly), ('rest', T, self.rest_dragonfly)]
        self.speed = 3.0 * self.span

    def beat_wings(self, p, clip, t, lean=0.0, plane=14):
        for s, side in SIDES:
            for name in self.pairs:
                a, v = self.stroke[clip, name], self.speeds[clip, name]
                late = .0012 if s < 0 else 0
                x, dx, d2 = a(t - late), v(t - late), v(t - late - .008)
                # Stiff wings: they hardly bend, but twist around the front edge and turn over between down and up.
                n = len(self.at[name]) - 1
                # The tips go forwards on the way down. Little is left of that at the top, where the wings would meet over the back,
                # and the hind pair keeps out of the way of the front pair.
                sweep = -plane * x / 38 * (.25 if x > 0 else 1) * (1 if name == 'fore' else .45) + (3 if name == 'fore' else -2)
                self.wing(p, name, s, side, x + 5 - s * lean, sweep, trail=-17 * dx,
                          bends=[-3.0 * d2] * n, twists=[-8 * dx, -8 * d2, -7 * d2][:n])

    def fly_dragonfly(self, t):
        p, T = {}, self.fly_seconds
        lean = waves(t, T, (1, 7, .1), (2, 3, .5))
        lift = sum(self.stroke['fly', n](t - .02) for n in self.pairs) / 76
        p['root'] = (turn(Z, rad(waves(t, T, (1, 3, .85)))) @ turn(Y, rad(lean)) @ turn(X, rad(4 + waves(t, T, (1, 2.5, .3), (2, 1.2, .8)))),
                     self.big * np.array([.008 * waves(t, T, (1, 1, .35)), 0, .006 * waves(t, T, (1, 1, .6), (2, .6, .2)) - .0016 * lift]))
        self.beat_wings(p, 'fly', t, lean * .3, plane=16)
        self.streamline(p, t, T, lean, 0)
        return p

    def hover_dragonfly(self, t):
        """Stands in the air, with quick little jumps to a place close by."""
        p, T = {}, self.hover_seconds
        spots = [(0, (0, 0, 0)), (.9, (0, 0, 0)), (1.12, (.035, -.012, .012)), (2.0, (.033, -.010, .010)), (2.25, (-.022, .012, -.006)), (3.1, (-.022, .010, -.004)), (3.4, (0, 0, 0))]
        if not hasattr(self, 'spots'):
            self.spots = [keys(T, [(a, q[i]) for a, q in spots]).spring(3.5, .75) for i in range(3)]
            self.rush = [f.speed().spring(5, .8) for f in self.spots]
        o, v = (np.array([f(t) for f in g]) for g in (self.spots, self.rush))
        lean = 75 * v[0] + waves(t, T, (1, 1.5, .2), (3, 1, .6))         # it leans into where it goes
        p['root'] = (turn(Z, rad(waves(t, T, (1, 4, .3), (2, 2, .7)))) @ turn(Y, rad(lean)) @ turn(X, rad(-7 - 60 * v[1] + waves(t, T, (2, 1.2, .1)))),
                     self.big * (o + [0, 0, .003 * waves(t, T, (3, 1, .2), (5, .6, .7))]))
        self.beat_wings(p, 'hover', t, lean * .25, plane=22)
        self.streamline(p, t, T, lean, -60 * v[1] - 7)
        return p

    def streamline(self, p, t, T, lean, pitch):
        self.tail(p, lambda x: -.4 + .5 * pitch * .25 + waves(t - .035 * x, T, (1, .9, .1), (2, .7, .4), (5, .35, .2)))
        p['head'] = (turn(Y, rad(-.8 * lean)) @ turn(X, rad(-.7 * pitch - 3)), None)     # the head stays level
        self.fold_legs(p, range(len(self.legs)), wag=.01 * waves(t, T, (3, 1, .1)))
        for s, side in SIDES:
            self.feeler(p, s, side, 3, 0, waves(t, T, (4, 3, .2)), 0)

    def rest_dragonfly(self, t):
        p, T, U = {}, self.rest_seconds, self.U
        pump = sin(tau * (11 * t / T + .15 * sin(tau * t / T)))
        flick = (self.lie(t) - self.lie2(t)) / 20
        p['root'] = (turn(Y, rad(waves(t, T, (1, 1.0, .3), (3, .5, .1)))) @ turn(X, rad(-6 + waves(t, T, (1, 1.2, .6), (2, .6, .2)) - 1.5 * flick)),
                     U * np.array([waves(t, T, (1, 2.5, .2)), waves(t, T, (1, 2, .5)), 5 + waves(t, T, (2, 1.2, .1), (3, .8, .4)) + 3 * flick]))
        for s, side in SIDES:
            tremble = waves(t, T, (13, .35, .1 if s > 0 else .4), (21, .25, .7), (4, .8, .2 if s > 0 else .5))
            low, lag = self.lie(t), self.lie2(t) - self.lie(t)
            self.wing(p, 'fore', s, side, low + 2 + tremble, 4 - .5 * low, trail=-.2 * low, bends=[.25 * lag] * 3, twists=(0, .15 * lag, .15 * lag))
            self.wing(p, 'hind', s, side, low - .5 + .7 * tremble, 1 - .3 * low, trail=-.15 * low, bends=[.25 * lag] * 2, twists=(0, .15 * lag))
            f = self.feels[side]
            self.feeler(p, s, side, 6 * f[0](t), 6 * f[1](t), 4 * f[2](t), 0)
        self.keep_feet(p, t, {})
        self.tail(p, lambda x: 1.2 + self.raise_tail(t) * (.5 + .25 * x) + .45 * pump * (1 + .2 * x))
        p['head'] = (turn(Z, rad(self.look(t))) @ turn(Y, rad(self.tilt(t))) @ turn(X, rad(4 + 2 * waves(t, T, (2, 1, .3)))), None)
        return p

    # ---- numbers

    def check(self, only=()):
        """Feet that slide, a body in the ground, wings through each other or the body. All in parts of the wingspan."""
        a, W = self.animal, self.animal.W
        col = {n: i for i, n in enumerate(a.order)}
        def mostly(names):
            return np.nonzero(W[:, [col[n] for n in names]].sum(1) > .6)[0]
        wings = {n: mostly([f'{n}{i + 1}.L' for i in range(len(self.at[n]))]) for n in self.pairs}
        me = a.mesh.data
        me.calc_loop_triangles()
        tris = np.array([t.vertices for t in me.loop_triangles])
        groups = {n: np.isin(np.arange(len(a.co)), pick) & (on_line(a.co, self.lines[n, 'L'])[0] > .15 * self.long[n]) for n, pick in wings.items()}
        groups['body'] = np.isin(np.arange(len(a.co)), mostly(['head', 'thorax'] + self.back))
        faces = {n: tris[g[tris].all(1)] for n, g in groups.items()}
        for name, seconds, motion in self.clips:
            if only and name not in only:
                continue
            middle, under, cuts = 9, 9, {}
            for t in np.linspace(0, seconds, 50, endpoint=False):
                pose = motion(t)
                w = a.world(pose)
                A, o = w['thorax']
                skin = a.skin(pose)
                co = {n: (skin[pick] - o) @ A for n, pick in wings.items()}
                for k, much in self.cuts(skin, faces).items():
                    cuts[k] = max(cuts.get(k, 0), much)
                middle = min(middle, min(c[:, 0].min() for c in co.values()) / self.span)
                if len(co) == 2:
                    from mathutils.kdtree import KDTree
                    R = A.T @ w['hind2.L'][0]
                    f, h = co['fore'] @ R, co['hind'] @ R
                    tree = KDTree(len(f))
                    for i, q in enumerate(f):
                        tree.insert((q[0], q[1], 0), i)
                    tree.balance()
                    for q in h[::7]:
                        if np.hypot(*(q[:2] - np.array(self.points['hind']['root'])[:2])) > .12 * self.span:
                            _, i, d = tree.find((q[0], q[1], 0))
                            if d < .006 * self.span:
                                under = min(under, (f[i][2] - q[2]) / self.span)
            print(f'WINGS {name}: left wing stays {middle:.4f} from the middle; forewing above hindwing by', 'no overlap' if under == 9 else f'{under:.4f}',
                  ' longest cut through', {k: round(c, 4) for k, c in cuts.items()})
        if not self.stands:
            return
        soles = {(i, side): np.nonzero(W[:, col[f'foot{i + 1}.{side}']] > .95)[0] for i in self.stands for _, side in SIDES}
        rest = next(c for c in self.clips if c[0] == 'rest')
        ground = min(a.skin(rest[2](0), f)[:, 2].min() for f in soles.values())
        body = mostly(['head', 'thorax'] + self.back)[::5]
        slide, low, last = 0, 9, None
        for t in np.arange(0, rest[1], .05):
            pose = rest[2](t)
            low = min(low, a.skin(pose, body)[:, 2].min() - ground)
            now = {k: a.skin(pose, f).mean(0) for k, f in soles.items()}
            for (i, side), q in now.items():
                moving = any((i, side) == (l, w) and b - .06 < t < b + self.step + .06 for b, l, w, _ in self.shifts)
                if last and not moving:
                    slide = max(slide, np.linalg.norm(q - last[i, side]))
            last = now
        print(f'FEET stand at z = {ground:.4f}, slide at most {slide / self.span:.5f}, body stays {low / self.span:.4f} above the ground')

    def cuts(self, skin, faces):
        """Length of the line along which the left wings go through each other or into the body, leaving out what lies next to the hinge."""
        from mathutils.bvhtree import BVHTree
        trees = {n: BVHTree.FromPolygons(skin.tolist(), f.tolist()) for n, f in faces.items()}
        out, names = {}, list(faces)
        for i, m in enumerate(names):
            for n in names[i + 1:]:
                hit = trees[m].overlap(trees[n])
                if hit:
                    c = skin[faces[m][list({h[0] for h in hit})]].mean(1)
                    out[f'{m}-{n}'] = float(np.linalg.norm(np.ptp(c, axis=0))) / self.span
        return out

    def finish(self):
        """Write the files, or with "-- check" (and names of clips) only measure."""
        if 'check' in sys.argv:
            return self.check(sys.argv[sys.argv.index('check') + 1:])
        for c in self.clips:
            self.animal.clip(*c)
        self.animal.once |= {'land'} & {c[0] for c in self.clips}
        print(f'SPEED fly suits {self.speed:.2f} units a second at scale 1')
        self.animal.save()
