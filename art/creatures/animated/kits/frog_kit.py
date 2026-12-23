"""A frog skeleton with its movements, which fits any frog. See FROGS.md.

Give it the measurements of a frog (see frog_body.TREE_FROG) and it places the bones, works out how the skin follows
them and makes the clips idle, walk, hop, swim and hunt. Nothing is stored as angles: the feet are put where a frog of that
size puts them and the legs are solved from the body to the foot. So the same movements suit long or short legs, and a
foot on the ground cannot slide.

Lengths are parts of the body length. The frog faces -Y, Z is up and the ground is at 0.

The walk was measured, frame by frame, from films of real frogs by H. Astley and by C. Reynaga, H. Astley and E. Azizi
(tiger-legged monkey frog, Kassina, rubber frog; "Morphological and kinematic specializations of walking frogs", 2018):
 - one foot at a time: hind foot, 0.30 of a cycle later the hand on that side, at 0.50 the other hind foot, at 0.80 its hand;
 - one cycle carries the body 1.2 body lengths;
 - the hind foot lands beside the belly, just ahead of the hip, 0.46 body lengths out, and leaves the ground 0.75-1.0 body
   lengths behind the hip, with the leg almost straight and the heel high; the thigh sweeps some 95 degrees;
 - the hand lands 0.13 body lengths beyond the snout and leaves the ground under the chest;
 - the body is carried clear of the ground, almost level, and surges: it nearly stops while a hind foot swings.
"""
import math
import os
import sys
import tempfile

import bpy
import numpy as np
from mathutils import Matrix, Quaternion

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import frog_body
import frog_mouth
import frog_skin
from frog_body import TREE_FROG, Shape, norm, smooth, vec

FPS = 60
SIDES = (-1, 1)
Z = vec(0, 0, 1)


# ---------------------------------------------------------------- small maths

def frame(along, up):
    along = norm(along)
    across = norm(np.cross(up, along))
    return np.stack([along, across, np.cross(along, across)], 1)


def turn(axis, degrees):
    return np.array(Matrix.Rotation(math.radians(degrees), 3, tuple(axis)))


def place(rotation, about, shift=(0, 0, 0)):
    m = np.eye(4)
    m[:3, :3] = rotation
    m[:3, 3] = about - rotation @ about + np.asarray(shift, float)
    return m


def at(m, p):
    return m[:3, :3] @ p + m[:3, 3]


def halfway(a, b, part=0.5):
    qa, qb = (Matrix(m[:3, :3].tolist()).to_quaternion() for m in (a, b))
    if qa.dot(qb) < 0:
        qb.negate()
    return np.array(qa.slerp(qb, part).to_matrix())


def mirror(p, s):
    return vec(s * p[0], p[1], p[2])


def mix(a, b, t):
    return a + (b - a) * t


class Track:
    """A smooth curve through keys that never swings past them."""

    def __init__(self, keys, loop=False):
        t = np.array([k[0] for k in keys], float)
        v = np.array([np.atleast_1d(np.asarray(k[1], float)) for k in keys])
        self.scalar = np.ndim(keys[0][1]) == 0
        self.loop = loop
        if loop:
            t = np.r_[t[-2:] - 1, t, t[:2] + 1]
            v = np.r_[v[-2:], v, v[:2]]
        h = np.diff(t)
        d = np.diff(v, axis=0) / h[:, None]
        m = np.zeros_like(v)
        for i in range(1, len(t) - 1):
            a, b = d[i - 1], d[i]
            w1, w2 = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            same = a * b > 0
            m[i] = np.where(same, (w1 + w2) / (w1 / np.where(same, a, 1) + w2 / np.where(same, b, 1)), 0)
        self.t, self.v, self.m = t, v, m

    def slope(self, index, value):
        self.m[index] = value
        return self

    def __call__(self, x):
        if self.loop:
            x %= 1.0
        x = min(max(x, self.t[0]), self.t[-1])
        i = min(max(int(np.searchsorted(self.t, x, 'right')) - 1, 0), len(self.t) - 2)
        h = self.t[i + 1] - self.t[i]
        s = (x - self.t[i]) / h
        out = ((1 + 2 * s) * (1 - s) ** 2 * self.v[i] + s * (1 - s) ** 2 * h * self.m[i]
               + s * s * (3 - 2 * s) * self.v[i + 1] + s * s * (s - 1) * h * self.m[i + 1])
        return float(out[0]) if self.scalar else out


class Turns:
    """A smooth curve through rotations."""

    def __init__(self, keys, loop=False):
        quats, last = [], None
        for t, m in keys:
            q = Matrix(np.asarray(m).tolist()).to_quaternion()
            if last is not None and q.dot(last) < 0:
                q.negate()
            quats.append((t, np.array(q)))
            last = q
        self.track = Track(quats, loop)

    def __call__(self, x):
        return np.array(Quaternion(norm(self.track(x))).to_matrix())


def heading(yaw, pitch=0.0):
    """Way a foot points: yaw outwards from straight ahead, pitch downwards."""
    a, b = math.radians(yaw), math.radians(pitch)
    return vec(math.sin(a) * math.cos(b), -math.cos(a) * math.cos(b), -math.sin(b))


def sole(yaw, pitch=0.0):
    a, b = math.radians(yaw), math.radians(pitch)
    return frame(heading(yaw, pitch), vec(math.sin(a) * math.sin(b), -math.cos(a) * math.sin(b), math.cos(b)))


# ---------------------------------------------------------------- the skeleton

class Limb:
    """Two or three long bones, a palm, and fingers or toes of two bones each."""

    def __init__(self, frog, kind, s):
        shape, rear = frog.shape, kind == 'leg'
        lift = vec(0, 0, frog.bind)
        self.s, self.rear, self.kind = s, rear, kind
        joints = shape.leg if rear else shape.arm
        way = shape.foot if rear else shape.hand
        digits = shape.toes if rear else shape.fingers
        self.palm = shape.m['sole'] if rear else shape.m['palm']
        self.nodes = [mirror(p + lift, s) for p in joints]
        self.nodes.append(self.nodes[-1] + mirror(way, s) * self.palm)
        self.names = [n + str(s) for n in (['hip', 'knee', 'ankle', 'toe'] if rear else ['arm', 'elbow', 'wrist'])]
        self.base = 'body' if rear else 'chest'
        up = self.floor = frog.floor
        n = self.nodes
        self.dirs = [norm(b - a) for a, b in zip(n, n[1:])]
        self.long = [np.linalg.norm(b - a) for a, b in zip(n, n[1:])]
        self.sign = -1 if rear else 1
        self.up = norm(-self.sign * s * np.cross(self.dirs[0], self.dirs[1]))
        parent = self.base
        for i, name in enumerate(self.names):
            frog.bone(name.replace(str(s), '_soft' + str(s)), parent, n[i], n[i] + self.dirs[i] * .05)
            frog.bone(name, parent, n[i], n[i + 1])
            parent = name
        self.e = self.dirs[-1]
        self.side = s * np.cross(up, self.e)
        self.toes = []
        for j, (root, joint, tip) in enumerate(digits):
            root, joint, tip = (mirror(p + lift, s) for p in (root, joint, tip))
            name = f'{"toe" if rear else "finger"}{"abcde"[j]}{s}'
            frog.bone(name, self.names[-1], root, joint)
            frog.bone(name + '_tip', name, joint, tip)
            self.toes.append((name, root, joint, tip))
        self.reach = self.long[0] + self.long[1]
        # As seen from the palm: along it, outwards, up.
        to_palm = np.stack([self.e, self.side, up])
        self.flat = [(to_palm @ (r - n[-2]), to_palm @ (t - n[-2])) for _, r, _, t in self.toes]


class Frog:
    def __init__(self, measurements):
        m = self.m = measurements
        self.shape = Shape(m)
        self.bones = {}
        self.bind = m.get('bind', .16)          # the resting body is this high above the ground
        self.floor = norm(vec(*m.get('floor', (0, 0, 1))))
        lift = vec(0, 0, self.bind)
        self.sacrum = vec(*m.get('sacrum', (0, .130, .045))) + lift
        self.neck = vec(*m.get('neck', (0, -.205, .030))) + lift
        self.eye, self.gaze = self.shape.eye + lift, self.shape.gaze
        self.middle = vec(0, .06, 0) + lift
        self.jaw = vec(0, -.300, -.060) + lift
        self.bone('body', None, self.sacrum, self.sacrum + vec(0, .26, -.04))
        self.bone('chest', 'body', self.sacrum, self.neck)
        self.bone('head', 'chest', self.neck, self.neck + vec(0, -.24, 0))
        self.bone('throat', 'head', self.jaw, self.jaw + vec(0, -.08, 0))
        self.mouth = m.get('mouth', True)       # whether it can open
        self.corner = frog_mouth.CORNER + lift
        self.bone('Jaw', 'head', self.corner, vec(0, -.49, -.03) + lift)
        self.bone('chin', 'Jaw', self.jaw, self.jaw + vec(0, -.08, 0))
        self.tongue = frog_mouth.tongue_at(np.linspace(0, 1, 6)) + lift
        for i in range(5):
            self.bone(f'Tongue{i + 1}', f'Tongue{i}' if i else 'Jaw', self.tongue[i], self.tongue[i + 1])
        self.limbs = {(kind, s): Limb(self, kind, s) for kind in ('leg', 'arm') for s in SIDES}
        for s in SIDES:
            self.bone(f'flank{s}', 'chest', mirror(vec(.13, .04, self.bind), s), mirror(vec(.20, .04, self.bind), s))
            for part in ('brow', 'eye', 'lid_up', 'lid_low'):
                self.bone(f'{part}{s}', 'head', mirror(self.eye, s), mirror(self.eye + self.gaze * .07, s))
        # How this frog differs from the tree frog that the movements were made on.
        ref = Shape(TREE_FROG)
        size = lambda shape, k: sum(np.linalg.norm(b - a) for a, b in zip(getattr(shape, k), getattr(shape, k)[1:]))
        self.legs, self.arms = size(self.shape, 'leg') / size(ref, 'leg'), size(self.shape, 'arm') / size(ref, 'arm')
        self.sits = self.walks = 0.0            # how much higher this one has to sit and walk; see clear_the_ground
        self.hip, self.shoulder = self.shape.leg[0], self.shape.arm[0]
        self.hip0, self.shoulder0 = ref.leg[0], ref.arm[0]
        self.pad = m.get('toe_height', m['pad'] * .46)                                               # height of a toe that rests on its disc
        self.under = m.get('palm_height', {'leg': .0165, 'arm': .0165})                               # height of a palm that rests on the ground

    def bone(self, name, parent, head, tail):
        self.bones[name] = (parent, np.asarray(head, float), np.asarray(tail, float))

    def spot(self, kind, x, y):
        """A place on the ground, given for the tree frog, for a frog with other legs."""
        here, there, k = (self.hip, self.hip0, self.legs) if kind == 'leg' else (self.shoulder, self.shoulder0, self.arms)
        return vec(here[0] + (x - there[0]) * k, here[1] + (y - there[1]) * k, 0)

    def off(self, kind, p):
        """The same for a way from the hip or the shoulder."""
        return np.asarray(p, float) * (self.legs if kind == 'leg' else self.arms)


class Pose:
    """One moment. Give the trunk, then the limbs; then read the bones' matrices."""

    def __init__(self, frog, height=None, shift=(0, 0, 0), pitch=0.0, yaw=0.0, roll=0.0, hips=(0, 0), head=(0, 0, 0)):
        """height: of the middle of the trunk above the ground. Degrees: pitch lifts the nose. hips: tuck of the rump
        and its swing. head: lift, turn, tilt."""
        self.frog = frog
        r = turn(Z, yaw) @ turn((0, 1, 0), roll) @ turn((1, 0, 0), -pitch)
        shift = np.asarray(shift, float) + (vec(0, 0, height - frog.bind) if height is not None else 0)
        chest = place(r, frog.middle, shift)
        self.d = {'chest': chest,
                  'body': chest @ place(turn(Z, hips[1]) @ turn((1, 0, 0), -hips[0]), frog.sacrum),
                  'head': chest @ place(turn(Z, head[1]) @ turn((0, 1, 0), head[2]) @ turn((1, 0, 0), -head[0]), frog.neck)}
        self.stretched = {}
        self.d['throat'] = self.d['head']
        self.jaws(0)
        for s in SIDES:
            self.d[f'flank{s}'] = chest
        self.eyes(0)

    def eyes(self, shut, sink=None):
        frog, head = self.frog, self.d['head']
        sink = shut if sink is None else sink
        big = frog.m['eye_size']
        for s in SIDES:
            gaze, centre = mirror(frog.gaze, s), mirror(frog.eye, s)
            hinge = norm(np.cross(Z, gaze))
            down = big * (-.32 * gaze - vec(0, 0, .15))
            self.d[f'eye{s}'] = head @ place(np.eye(3), centre, down * sink)
            self.d[f'brow{s}'] = head @ place(np.eye(3), centre, down * .60 * sink)      # the eye goes deeper than its rim
            size = np.eye(3) * (.92 + .08 * float(smooth(0, .10, shut)))        # an open lid waits inside the eye
            self.d[f'lid_up{s}'] = head @ place(turn(hinge, -14 + 94 * shut) @ size, centre, down * sink)
            self.d[f'lid_low{s}'] = head @ place(turn(hinge, 14 - 114 * shut) @ size, centre, down * sink)

    def breathe(self, throat=0.0, flanks=0.0):
        frog = self.frog
        m = np.eye(4)
        m[:3, :3] = np.diag([1 + .07 * throat, 1 + .04 * throat, 1 + .06 * throat])
        m[:3, 3] = frog.jaw - m[:3, :3] @ frog.jaw + vec(0, -.006, -.024) * throat
        self.d['throat'], self.d['chin'] = self.d['head'] @ m, self.d['Jaw'] @ m
        for s in SIDES:
            self.d[f'flank{s}'] = self.d['chest'] @ place(np.eye(3), frog.middle, vec(s * .015, 0, .002) * flanks)

    def jaws(self, gape, out=0.0):
        """Opens the mouth by `gape` degrees; `out` 0-1 flips the tongue over the lower lip. Give this before `breathe`."""
        frog = self.frog
        if not frog.mouth:
            gape = out = 0
        jaw = self.d['Jaw'] = self.d['chin'] = self.d['head'] @ place(turn((1, 0, 0), gape), frog.corner)
        joint = frog.tongue[0] + vec(0, -.006, .016) * out
        for i in range(5):
            # The front part turns first and the tip follows like a whip.
            r = turn((1, 0, 0), (168 + 8 * i - .80 * gape) * float(smooth(.08 * i, .08 * i + .66, out)))
            way = frog.tongue[i + 1] - frog.tongue[i]
            self.d[f'Tongue{i + 1}'] = jaw @ place(r, frog.tongue[i], joint - frog.tongue[i])
            joint = joint + r @ way * (1 + (frog.m.get('tongue', 1.15) - 1) * out)
        self.tip = at(jaw, joint)

    def limb(self, kind, s, joint, foot, shank=None, pole=None, curl=0.0, spread=1.0, twist=.5, ground=0.0, pins=None, floor=True):
        """joint: where the palm begins. foot: rotation of the palm. shank: way of the leg's third bone. curl: bend of the
        toes. ground: how firmly the toes hold their places on the ground, which `pins` tells (place, yaw). floor: whether loose toes can
        meet the ground.

        Everything is in world space and as for the frog's left side (x outwards).
        """
        frog = self.frog
        b = frog.limbs[kind, s]
        flip = np.diag([s, 1.0, 1.0])
        pole = flip @ (pole if pole is not None else KNEE if b.rear else ELBOW)
        world_joint = joint
        joint = flip @ joint
        ahead, up = flip @ foot[:, 0], flip @ foot[:, 2]
        base = self.d[b.base]
        start = at(base, b.nodes[0])
        end = joint
        if b.rear:
            shank = flip @ norm(shank)
            end = joint - shank * b.long[2]
        a = end - start
        far = np.linalg.norm(a)
        most = b.reach * .992
        self.stretched[kind, s] = far / b.reach
        slide = 0 if b.rear else min(max(0, far - b.reach * .95), .045)     # the shoulder blade helps a long reach
        start = start + a / far * slide
        a, far = a * (far - slide) / far, far - slide
        self.stretched[kind, s] = far / b.reach
        if far > most:
            a, far = a * most / far, most
        axis = a / far
        out = norm(pole - pole.dot(axis) * axis)
        l1, l2 = b.long[0], b.long[1]
        x = (far * far + l1 * l1 - l2 * l2) / (2 * far)
        h = math.sqrt(max(0, l1 * l1 - x * x))
        knee = start + axis * x + out * h
        end = start + a
        normal = norm(b.sign * s * np.cross(axis, out))
        n = b.names
        points, ways, ups, rests = [start, knee], [knee - start, end - knee], [normal, normal], [b.up, b.up]
        if b.rear:
            points.append(end)
            ways.append(joint - end if self.stretched[kind, s] < .992 else shank)
            ups.append(norm(normal * (1 - twist) + up * twist))
            rests.append(b.floor)
            joint = end + norm(ways[2]) * b.long[2]
        else:
            joint = end
        points.append(joint)
        ways.append(ahead)
        ups.append(up)
        rests.append(b.floor)
        before = base
        for i, name in enumerate(n):
            m = frame(ways[i], ups[i]) @ frame(b.dirs[i], rests[i]).T
            self.d[name] = place(m, b.nodes[i], points[i] - b.nodes[i])
            soft = halfway(before, self.d[name])
            self.d[name.replace(str(s), '_soft' + str(s))] = place(soft, b.nodes[i], points[i] - b.nodes[i])
            before = self.d[name]
        curls = curl if np.ndim(curl) else [curl] * len(b.toes)
        if ground and pins is None:
            pins = world_joint, math.degrees(math.atan2(foot[0, 0], -foot[1, 0]))
        for j, ((name, root, middle, tip), (_, out_flat), c) in enumerate(zip(b.toes, b.flat, curls)):
            lean = math.degrees(math.atan2((tip - root) @ b.side, (tip - root) @ b.e))
            hinge = np.cross(b.floor, b.e)
            first = before @ place(turn(b.floor, s * lean * (spread - 1)) @ turn(hinge, c * .55), root)
            second = first @ place(turn(hinge, c * .6), middle)
            here = at(before, root)

            def to(target, way, down=True):
                """Two bones from the palm to a place on the ground, for a toe that comes down in the direction `way`."""
                l1, l2 = np.linalg.norm(middle - root), np.linalg.norm(tip - middle)
                steep = max(0, -norm(way)[2])                      # a toe that stands on end needs the height of its disc
                if down:
                    target = vec(target[0], target[1], frog.pad * (1 + 2.2 * steep * steep))
                gap = target - here
                far = np.linalg.norm(gap)
                e, part = gap / far, far / (l1 + l2)
                far = min(far, (l1 + l2) * .9995)
                rise = norm(Z - e[2] * e + before[:3, :3] @ b.floor * .15)
                x = (far * far + l1 * l1 - l2 * l2) / (2 * far)
                bend = here + e * x + rise * math.sqrt(max(0, l1 * l1 - x * x))
                rest = norm(tip - root)
                one = frame(bend - here, before[:3, :3] @ b.floor) @ frame(rest, b.floor).T
                two = frame(here + e * far - bend, before[:3, :3] @ b.floor * .3 + Z) @ frame(rest, b.floor).T
                return place(one, root, here - root), place(two, middle, bend - middle), part

            if floor:
                end = at(second, tip)
                steep = max(0, -norm(end - here)[2])
                deep = frog.pad * (1 + 2.2 * steep * steep) - end[2]
                if deep > 0:                                        # a loose toe bends when it meets the ground
                    first, second, _ = to(end, end - here)
            if ground:
                spot, yaw = pins
                level = sole(yaw)
                target = flip @ (vec(spot[0], spot[1], 0) + level[:, 0] * out_flat[0] * .985 + level[:, 1] * out_flat[1] + Z * frog.pad)
                if ground < 1:
                    # Letting go: the tip leaves its place for where a loose toe would have it.
                    held, tips, _ = to(mix(at(second, tip), target, ground), target - here, False)
                    firm = float(smooth(0, .5, ground))
                    held = place(halfway(first, held, firm), root, here - root)
                    tips = place(halfway(second, tips, firm), middle, at(held, middle) - middle)
                else:
                    held, tips, part = to(target, target - here)
                if j == 2 and ground == 1:          # the longest one leaves the ground last
                    self.slip = max(getattr(self, 'slip', 0), part)
                first, second = held, tips
            self.d[name], self.d[name + '_tip'] = first, second
        return joint

    def planted(self, kind, spot, yaw, lift=0.0):
        """Palm of a foot that stands at `spot`, peeled off the ground from the heel by `lift` degrees; its toes stay."""
        frog = self.frog
        b = frog.limbs[kind, 1]
        root, tip = b.flat[2]
        toe = np.linalg.norm(tip - root)
        low = frog.under[kind]
        up = toe * .62 * float(smooth(20, 80, lift))                    # then the roots of the toes come up too
        pitch = lift + math.degrees(math.asin(min(.5, (low - frog.pad) / b.palm)))
        high = low + up
        gone = toe - math.sqrt(max(1e-9, toe * toe - (high - frog.pad) ** 2)) + (toe - math.sqrt(toe * toe - (low - frog.pad) ** 2)) * -1
        joint = spot + heading(yaw) * (root[0] + gone * .9 - root[0] * math.cos(math.radians(pitch)))
        joint[2] = high + root[0] * math.sin(math.radians(pitch))
        return joint, sole(yaw, pitch)

    def stand(self, kind, s, spot, yaw, lift=0.0, shank=None, pole=None, spread=1.0):
        joint, foot = self.planted(kind, spot, yaw, lift)
        if kind == 'leg':
            shank = self.reachable(s, joint, SHANK if shank is None else shank)
        self.limb(kind, s, joint, foot, shank, pole, 0, spread, ground=1, pins=(spot, yaw))

    def reachable(self, s, joint, shank):
        """Turns the third bone towards the hip just as much as the leg needs to reach the foot."""
        b = self.frog.limbs['leg', s]
        hip = np.diag([s, 1.0, 1.0]) @ at(self.d['body'], b.nodes[0])
        straight = norm(joint - hip)
        shank = norm(shank)

        def far(part):
            return np.linalg.norm(joint - norm(shank * (1 - part) + straight * part) * b.long[2] - hip)

        most = b.reach * .975
        if far(0) <= most:
            return shank
        low, high = 0.0, 1.0
        for _ in range(30):
            mid = (low + high) / 2
            low, high = (low, mid) if far(mid) <= most else (mid, high)
        return norm(shank * (1 - high) + straight * high)


KNEE = vec(.62, -1.0, .55)
ELBOW = vec(.80, .75, .25)
SHANK = norm(vec(.52, -.84, -.06))


def elbow(joint):
    """An arm that is swept back carries its elbow above it, so that its back stays outside."""
    back = float(smooth(-.05, .24, joint[1]))
    return norm(mix(norm(ELBOW), norm(vec(.45, -.15, 1.0)), back))


# ---------------------------------------------------------------- sitting

SIT = {'height': .190, 'pitch': 17.0, 'head': -6.0, 'hips': 5.0}
SIT_FOOT = {'leg': (.330, .215, 40.0), 'arm': (.212, -.235, 14.0)}      # x, y and yaw


def seat(frog, kind):
    x, y, yaw = SIT_FOOT[kind]
    return frog.spot(kind, x, y), yaw


def sitting(frog, **more):
    k = dict(height=SIT['height'] + frog.sits, pitch=SIT['pitch'], hips=(SIT['hips'], 0), head=(SIT['head'], 0, 0))
    for name, value in more.items():
        k[name] = np.add(k.get(name, 0), value) if name in k else value
    return Pose(frog, **k)


# ---------------------------------------------------------------- walking

WALK_SECONDS = 1.2
WALK_LENGTH = 1.18                              # body lengths in one cycle
STANCE = {'leg': .78, 'arm': .71}               # part of the cycle that a foot is on the ground
STARTS = {('leg', 1): 0.0, ('arm', 1): .30, ('leg', -1): .5, ('arm', -1): .80}
LANDS = {'leg': (.440, .275, 50.0), 'arm': (.330, -.505, 8.0)}          # x, y and yaw of a foot as it lands
WALK_KNEE = vec(.80, -1.0, .60), vec(1.0, -.15, .42)
WALK_TARSUS = Track([(0, heading(48, 12)), (.35, heading(66, 20)), (.7, heading(96, 34)), (1, heading(140, 50))])
WALK_PEEL = {'leg': Track([(0, 0), (.45, 0), (.80, 34), (1, 74)]), 'arm': Track([(0, 0), (.55, 0), (.82, 26), (1, 62)])}
SURGE = .050


def walk_length(frog):
    return WALK_LENGTH * (.25 + .75 * frog.legs)


def walk(frog, u):
    def wave(peak, times=1):
        return math.cos(2 * math.pi * (times * u - peak))

    k = frog.legs
    shoulders, pelvis = 5.0 * wave(.78), -9.0 * wave(.99)
    # It surges as the hind leg pushes and a hand reaches out, and almost stops while a hind foot swings.
    surge = SURGE * k * math.sin(4 * math.pi * (u - .17))
    pose = Pose(frog, height=(.246 + .007 * wave(.60, 2)) * (.3 + .7 * k) + frog.walks, shift=(.012 * wave(.12), -surge, 0),
                pitch=5.0 + 1.6 * wave(.05, 2), yaw=shoulders, roll=3.0 * wave(.13), hips=(2, pelvis - shoulders),
                head=(-4 - 1.0 * wave(.05, 2), -.75 * shoulders, -2.2 * wave(.13)))
    pose.eyes(0, .04)
    pose.breathe(.4 * max(0, wave(.1, 4)) ** 2, .25 * wave(.4))
    length = walk_length(frog)
    for (kind, s), begins in STARTS.items():
        rear = kind == 'leg'
        t = (u - begins) % 1.0
        x, y, yaw = LANDS[kind]
        land = frog.spot(kind, x, y)
        stance = STANCE[kind]
        peel = WALK_PEEL[kind]
        if t <= stance:
            # On the ground a foot goes back exactly as fast as the frog goes forward.
            part = t / stance
            pose.stand(kind, s, land + vec(0, t * length, 0), yaw, peel(part), WALK_TARSUS(part) if rear else None,
                       mix(*WALK_KNEE, part) if rear else None)
            continue
        part = (t - stance) / (1 - stance)
        last, first = land + vec(0, stance * length, 0), land
        a, foot_a = pose.planted(kind, last, yaw, peel(1))
        b, foot_b = pose.planted(kind, first, yaw)
        # It leaves the ground as it was moving, whips forward, and is set down gently.
        go = float(smooth(0, .94, part)) * .55 + .45 * float(smooth(-.05, 1, part))
        go = (go - .45 * float(smooth(-.05, 1, 0))) / (1 - .45 * float(smooth(-.05, 1, 0)))
        swing = math.sin(math.pi * part)
        joint = a + (b - a) * go + vec(.035 if rear else .030, 0, 0) * swing
        joint[2] += (.105 if rear else .070) * k * math.sin(math.pi * part ** .85) ** 1.15 if 0 < part < 1 else 0
        foot = halfway(foot_a, foot_b, float(smooth(.05, .85, part)))
        foot = foot @ turn((0, 1, 0), (18 * (1 - part) - 16 * part) * swing)
        curl = (34 * (1 - part) - 16 * part) * swing
        shank = knee = None
        if rear:
            shank = norm(WALK_TARSUS(1) * (1 - go) + WALK_TARSUS(0) * go + vec(.35, .25, -.25) * swing)
            shank = pose.reachable(s, joint, shank)
            knee = mix(WALK_KNEE[1], WALK_KNEE[0], go) + vec(.15, 0, .15) * swing
        # The toes hold on until the last moment and feel for the ground before the palm comes down.
        hold = 1 - float(smooth(0, .34, part)) if part < .5 else float(smooth(.82, 1, part))
        pins = (last + vec(0, part * (1 - stance) * length, 0) if part < .5 else first - vec(0, (1 - part) * (1 - stance) * length, 0), yaw)
        pose.limb(kind, s, joint, foot, shank, knee, curl, 1 + (.16 if part > .5 else -.30) * swing * abs(2 * part - 1), ground=hold, pins=pins)
    return pose


# ---------------------------------------------------------------- sitting and looking about

IDLE_SECONDS = 12.0
PUMPS = [(.25, 7, .27, .85), (3.05, 4, .31, .7), (4.75, 9, .25, .95), (8.95, 3, .33, .65), (10.15, 5, .28, .8)]    # start, how many, seconds each, size
BREATHS = [(.10, .8), (2.05, 1.0), (4.30, .75), (6.15, 1.0), (7.95, .7), (9.75, .9)]


def idle(frog, u):
    """12 seconds of sitting: pumping throat, breathing flanks, two blinks, a glance and a shift of weight."""
    t = u * IDLE_SECONDS

    def bump(start, up, hold, down):
        return float(smooth(start, start + up, t) * (1 - smooth(start + up + hold, start + up + hold + down, t)))

    throat = 0.0
    for start, count, every, size in PUMPS:
        for i in range(count):
            k = (t - start - i * every * (1 + .10 * math.sin(2.4 * i + start))) / every
            if 0 < k < 1:
                throat += size * (1 + .28 * math.sin(1.7 * i + start)) * math.sin(math.pi * k ** .8) ** 2
    breath = sum(bump(start, .55, .12, 1.0) * size for start, size in BREATHS)
    shut = max(bump(2.62, .10, .07, .20), bump(8.05, .09, .05, .16), .97 * bump(8.44, .10, .10, .26))
    glance = bump(3.6, .34, 2.5, .5)
    lean = bump(5.1, .75, 3.1, .95)
    pose = sitting(frog, shift=(.013 * lean, -.0055 * lean, .002 * breath + .006 * lean), pitch=.5 * breath + 1.5 * lean,
                   yaw=-1.5 * lean + 1.2 * glance, roll=1.8 * lean, hips=(-.6 * breath, 1.0 * lean),
                   head=(1.8 * glance + .35 * breath, 7.5 * glance - 2.2 * lean, -1.6 * glance))
    pose.eyes(shut, max(shut, .12 * throat))
    pose.breathe(throat - .25 * breath, breath)
    flick = bump(5.35, .10, .05, .16)               # two toes of a hind foot resettle as the weight moves
    for kind, s in frog.limbs:
        pose.stand(kind, s, *seat(frog, kind))
        if flick and kind == 'leg' and s == -1:
            limb = frog.limbs[kind, s]
            for (name, root, middle, tip), angle in zip(limb.toes[3:], (-15, -22)):
                hinge = np.cross(limb.floor, limb.e)
                for n, about, part in ((name, root, 1), (name + '_tip', root, 1)):
                    m = pose.d[limb.names[-1]]
                    axis, centre = m[:3, :3] @ hinge, at(m, about)
                    pose.d[n] = place(turn(norm(axis), angle * flick * part), centre) @ pose.d[n]
    return pose


# ---------------------------------------------------------------- hopping

HOP_SECONDS = 1.0
OFF, DOWN, TUCKED = .25, .75, .835          # leaves the ground, front feet land, hind feet land
LIFTED = .158                               # the hands let go of the ground
# The trunk from its sitting place, in body lengths, for a frog whose legs are 1.
hop_shift = [Track([(0, (0, 0, 0)), (.085, (0, .036, -.016)), (.125, (0, -.010, .020)), (.165, (0, -.260, .190)),
                    (.21, (0, -.660, .490)), (OFF, (0, -1.040, .770))]).slope(-1, (0, -8.6, 6.2)),
             Track([(OFF, (0, -1.040, .770)), (.42, (0, -.860, .710)), (.60, (0, -.290, .370)), (DOWN, (0, .070, .110))])
             .slope(0, (0, -3.4, 3.2)).slope(-1, (0, .85, -.95)),
             Track([(DOWN, (0, .070, .110)), (.80, (0, .030, .034)), (.845, (0, -.008, -.012)), (.91, (0, -.014, .009)),
                    (.96, (0, .002, -.002)), (1, (0, 0, 0))]).slope(0, (0, -1.8, -2.2))]
hop_pitch = Track([(0, 0), (.085, -4), (.13, 5), (.17, 14), (.21, 20), (OFF, 22), (.32, 17), (.45, 1), (.60, -18), (DOWN, -27),
                   (.80, -17), (.85, -5), (.915, 2.4), (.965, -.4), (1, 0)])
hop_hips = Track([(0, 0), (.085, 3), (.15, 0), (.21, -10), (.27, -12), (.40, -8), (.62, 4), (DOWN, 3), (.85, 3), (.93, -1), (1, 0)])
hop_head = Track([(0, 0), (.085, 4), (.17, -5), (OFF, -10), (.40, -4), (.60, 10), (DOWN, 14), (.84, 2), (.90, -3), (.96, .5), (1, 0)])
hop_eyes = Track([(0, 0), (.10, .10), (.20, .35), (.30, .1), (.70, 0), (.80, .35), (.87, .5), (.97, 0), (1, 0)])
hop_flanks = Track([(0, 0), (.085, .9), (.2, -.6), (.4, 0), (.75, .1), (.845, 1.4), (.92, -.3), (1, 0)])
push_lift = Track([(0, 0), (.125, 0), (.17, 22), (.21, 56), (OFF, 84)])
push_heel = Track([(0, 0), (.10, 0), (.15, .15), (.20, .50), (OFF, 1)])
push_knee = Track([(0, KNEE), (.10, KNEE), (OFF, (1.0, -.60, .35))])


def hop_trunk(frog, u):
    part = 0 if u <= OFF else 1 if u <= DOWN else 2
    k = frog.legs if part < 2 else mix(frog.legs, 1, float(smooth(DOWN, TUCKED, u)))
    pose = sitting(frog, shift=hop_shift[part](u) * k, pitch=hop_pitch(u), hips=(hop_hips(u), 0), head=(hop_head(u), 0, 0))
    pose.eyes(0, hop_eyes(u))
    pose.breathe(0, hop_flanks(u))
    return pose


def into(pose, base, p):
    """From the world into the resting space of a part of the body."""
    return at(np.linalg.inv(pose.d[base]), p)


def pushing(frog, pose, u):
    """Hind leg while its foot is on the ground before take-off."""
    spot, yaw = seat(frog, 'leg')
    joint, foot = pose.planted('leg', spot, yaw, push_lift(u))
    straight = norm(joint - at(pose.d['body'], frog.limbs['leg', 1].nodes[0]))
    part = push_heel(u)
    shank = pose.reachable(1, joint, norm(SHANK * (1 - part) + straight * part))
    return joint, foot, shank, push_knee(u)


def flight(frog):
    """Paths of the feet through the air, as seen from the hips and the shoulders."""
    leg, arm = frog.limbs['leg', 1], frog.limbs['arm', 1]
    hip, shoulder = leg.nodes[0], arm.nodes[0]
    a, b = hop_trunk(frog, OFF), hop_trunk(frog, TUCKED)
    ra, rb = a.d['body'][:3, :3], b.d['body'][:3, :3]
    joint, foot, shank, knee = pushing(frog, a, OFF)
    flat, sole_flat = b.planted('leg', *seat(frog, 'leg'))
    k = frog.legs
    o = lambda *p: vec(*p) * k
    legs = {
        'heel': Track([(OFF, into(a, 'body', joint - shank * leg.long[2]) - hip), (.32, o(.130, .860, -.150)), (.41, o(.160, .760, -.170)),
                       (.52, o(.260, .450, -.190)), (.64, o(.245, .190, -.185)), (.74, o(.200, .060, -.130)),
                       (TUCKED, into(b, 'body', flat - SHANK * leg.long[2]) - hip)]),
        'shank': Track([(OFF, ra.T @ shank), (.32, norm(vec(.12, .96, -.22))), (.41, norm(vec(.20, .94, -.28))),
                        (.52, norm(vec(.55, .72, -.45))), (.63, norm(vec(.86, .05, -.50))), (.74, norm(vec(.72, -.62, -.30))),
                        (TUCKED, rb.T @ SHANK)]),
        'foot': Turns([(OFF, ra.T @ foot), (.32, frame(vec(.16, .95, -.10), vec(.75, .0, .55))),
                       (.41, frame(vec(.22, .95, -.18), vec(.70, .05, .65))), (.52, frame(vec(.62, .70, -.42), vec(.45, .2, .85))),
                       (.63, frame(vec(.90, -.10, -.42), vec(.42, .05, .90))), (.74, frame(vec(.72, -.70, .05), vec(.05, .10, .99))),
                       (TUCKED, rb.T @ sole_flat)]),
        'knee': Track([(OFF, ra.T @ knee), (.34, (1, -.15, .25)), (.52, (1, -.45, .30)), (.66, (.8, -.9, .45)), (TUCKED, rb.T @ KNEE)]),
        'curl': Track([(OFF, 0), (.32, 14), (.45, 30), (.62, 26), (.755, -12), (TUCKED, 0)]),
        'spread': Track([(OFF, .92), (.33, .50), (.50, .55), (.66, .8), (.77, 1.1), (TUCKED, 1)]),
    }
    a, b = hop_trunk(frog, LIFTED), hop_trunk(frog, DOWN)
    ra, rb = a.d['chest'][:3, :3], b.d['chest'][:3, :3]
    spot, yaw = seat(frog, 'arm')
    joint, foot = a.planted('arm', spot, yaw, 58)
    flat, sole_flat = b.planted('arm', spot, yaw)
    k = frog.arms
    arms = {
        'joint': Track([(LIFTED, into(a, 'chest', joint) - shoulder), (.225, o(.130, .100, -.290)), (.31, o(.115, .260, -.180)),
                        (.40, o(.135, .230, -.210)), (.50, o(.170, .020, -.290)), (.60, o(.150, -.215, -.240)),
                        (.68, o(.120, -.290, -.190)), (DOWN, into(b, 'chest', flat) - shoulder)]),
        'foot': Turns([(LIFTED, ra.T @ foot), (.225, frame(vec(.15, .30, -.95), vec(.35, -.90, -.2))),
                       (.31, frame(vec(.10, .90, -.35), vec(.75, -.25, -.45))), (.40, frame(vec(.15, .80, -.55), vec(.75, -.45, -.4))),
                       (.50, frame(vec(.25, .05, -.95), vec(.45, -.88, .05))), (.60, frame(vec(.25, -.88, -.40), vec(.12, -.40, .90))),
                       (.68, frame(vec(.28, -.95, -.02), vec(.0, 0, 1))), (DOWN, rb.T @ sole_flat)]),
        'curl': Track([(LIFTED, 0), (.24, 24), (.33, 30), (.50, 26), (.62, -4), (.69, -14), (DOWN, 0)]),
        'spread': Track([(LIFTED, 1), (.31, .6), (.48, .65), (.66, 1.25), (DOWN, 1), (.80, 1)]),
    }
    return legs, arms


def hop(frog, u):
    if not hasattr(frog, 'paths'):
        frog.paths = flight(frog)
    pose = hop_trunk(frog, u)
    base, chest = pose.d['body'][:3, :3], pose.d['chest'][:3, :3]
    hip, shoulder = frog.limbs['leg', 1].nodes[0], frog.limbs['arm', 1].nodes[0]
    f, g = frog.paths
    for s in SIDES:
        if u <= OFF:
            joint, foot, shank, knee = pushing(frog, pose, u)
            pose.limb('leg', s, joint, foot, shank, knee, ground=1, pins=seat(frog, 'leg'))
        elif u < TUCKED:
            shank = base @ norm(f['shank'](u))
            heel = at(pose.d['body'], hip + f['heel'](u))
            hold = max(1 - float(smooth(OFF, .35, u)), float(smooth(.79, TUCKED, u)))
            pose.limb('leg', s, heel + shank * frog.limbs['leg', s].long[2], base @ f['foot'](u), shank, base @ f['knee'](u),
                      f['curl'](u), f['spread'](u), ground=hold, pins=seat(frog, 'leg'), floor=u > DOWN)
        else:
            pose.stand('leg', s, *seat(frog, 'leg'))
        if u < LIFTED:
            pose.stand('arm', s, *seat(frog, 'arm'), lift=58 * float(smooth(.10, LIFTED, u)))
        elif u < DOWN:
            hold = max(1 - float(smooth(LIFTED, .235, u)), float(smooth(.71, DOWN, u)))
            pose.limb('arm', s, at(pose.d['chest'], shoulder + g['joint'](u)), chest @ g['foot'](u), None, chest @ elbow(g['joint'](u)),
                      g['curl'](u), g['spread'](u), ground=hold, pins=seat(frog, 'arm'), floor=False)
        else:
            pose.stand('arm', s, *seat(frog, 'arm'))
    return pose


# ---------------------------------------------------------------- swimming

SWIM_SECONDS = 1.6
swim_shift = Track([(0, (0, .025, 0)), (.16, (0, .075, -.005)), (.33, (0, .115, -.015)), (.46, (0, -.050, .008)), (.56, (0, -.100, .010)),
                    (.78, (0, -.045, .005))], True)
swim_pitch = Track([(0, 1), (.18, 4), (.34, 8), (.46, 0), (.58, -2), (.80, 0)], True)
swim_hips = Track([(0, -4), (.18, 0), (.33, 4), (.45, -2), (.55, -6), (.80, -5)], True)
swim_leg = {
    'heel': Track([(0, (.120, .870, -.085)), (.09, (.150, .760, -.085)), (.20, (.250, .400, -.075)), (.31, (.250, .130, -.070)),
                   (.345, (.275, .140, -.070)), (.395, (.470, .430, -.080)), (.445, (.400, .710, -.085)), (.52, (.150, .880, -.090)),
                   (.62, (.095, .892, -.090)), (.85, (.098, .888, -.090))], True),
    'shank': Track([(0, norm(vec(.05, .97, -.16))), (.10, norm(vec(.20, .95, -.16))), (.20, norm(vec(.62, .76, -.12))),
                    (.30, norm(vec(.93, -.05, -.08))), (.35, norm(vec(.97, -.12, -.08))), (.40, norm(vec(.93, .35, -.08))),
                    (.455, norm(vec(.60, .78, -.12))), (.53, norm(vec(.10, .97, -.16))), (.63, norm(vec(-.03, .98, -.16))),
                    (.85, norm(vec(-.02, .98, -.16)))], True),
    'foot': Turns([(0, frame(vec(.06, .97, -.10), vec(.62, .05, .78))), (.11, frame(vec(.28, .94, -.10), vec(.50, .05, .85))),
                   (.21, frame(vec(.72, .66, -.10), vec(.25, -.05, .95))), (.31, frame(vec(.80, -.60, -.02), vec(.05, -.25, .95))),
                   (.355, frame(vec(.86, -.50, -.05), vec(.0, -.62, .78))), (.405, frame(vec(.99, -.05, -.10), vec(.05, -.72, .68))),
                   (.46, frame(vec(.86, .50, -.12), vec(.35, -.55, .75))), (.54, frame(vec(.25, .96, -.10), vec(.62, -.12, .77))),
                   (.64, frame(vec(.0, .98, -.10), vec(.66, .05, .75))), (.85, frame(vec(.02, .98, -.10), vec(.64, .05, .77)))], True),
    'knee': Track([(0, (1, -.10, .10)), (.20, (1, -.45, .14)), (.32, (.85, -.85, .14)), (.42, (1, -.30, .12)), (.56, (1, -.05, .10))], True),
    'curl': Track([(0, 10), (.12, 20), (.25, 12), (.35, -12), (.42, -20), (.50, 0), (.62, 11)], True),
    'spread': Track([(0, .50), (.14, .52), (.26, .8), (.35, 1.30), (.43, 1.32), (.52, .8), (.62, .46)], True),
}
swim_arm = {
    'joint': Track([(0, (.080, .345, -.060)), (.12, (.110, .270, -.100)), (.22, (.180, .010, -.150)), (.32, (.105, -.215, -.170)),
                    (.38, (.115, -.250, -.150)), (.46, (.225, .015, -.130)), (.54, (.110, .300, -.090)), (.64, (.070, .355, -.055))], True),
    'foot': Turns([(0, frame(vec(.02, .97, -.16), vec(.92, .0, .30))), (.12, frame(vec(.12, .90, -.38), vec(.90, -.05, .15))),
                   (.22, frame(vec(.62, .20, -.72), vec(.62, -.60, .40))), (.32, frame(vec(.15, -.93, -.28), vec(.25, -.25, .92))),
                   (.38, frame(vec(.28, -.92, -.25), vec(.25, -.20, .94))), (.46, frame(vec(.78, .15, -.58), vec(.35, -.80, .45))),
                   (.54, frame(vec(.12, .92, -.35), vec(.88, -.20, .20))), (.64, frame(vec(.0, .98, -.14), vec(.92, .0, .32)))], True),
    'curl': Track([(0, 14), (.22, 22), (.34, 0), (.46, -5), (.60, 14)], True),
    'spread': Track([(0, .55), (.22, .6), (.36, .95), (.46, 1.0), (.60, .55)], True),
}


def swim(frog, u):
    pose = Pose(frog, height=.20, shift=swim_shift(u), pitch=swim_pitch(u), hips=(swim_hips(u), 0), head=(-1 - .3 * swim_hips(u), 0, 0))
    pose.eyes(0, .10)
    base, chest = pose.d['body'][:3, :3], pose.d['chest'][:3, :3]
    for s in SIDES:
        lag = u - .006 * s          # not quite both at once
        f = swim_leg
        shank = base @ norm(f['shank'](lag))
        limb = frog.limbs['leg', s]
        heel = at(pose.d['body'], frog.limbs['leg', 1].nodes[0] + frog.off('leg', f['heel'](lag)))
        pose.limb('leg', s, heel + shank * limb.long[2], base @ f['foot'](lag), shank, base @ f['knee'](lag), f['curl'](lag), f['spread'](lag), floor=False)
        f = swim_arm
        pose.limb('arm', s, at(pose.d['chest'], frog.limbs['arm', 1].nodes[0] + frog.off('arm', f['joint'](lag))), chest @ f['foot'](lag),
                  None, chest @ elbow(f['joint'](lag)), f['curl'](lag), f['spread'](lag), floor=False)
    return pose


# ---------------------------------------------------------------- hunting

HUNT_SECONDS = 3.4
CATCH = 1.125                   # the tongue is on the prey
# After high-speed pictures of a green tree frog (Hyla cinerea; K. Nishikawa 1999, Phil. Trans. R. Soc. B 354, figures 2-4).
# Its tongue is short, so it throws its whole body forward, by half a body length in 0.1 s, while the hind feet stay where
# they are. The mouth opens at the last moment, within 0.01 s, and the tongue is out 0.02 s later. The hands come down in
# front, the back arches, the head bends down and the hands push the prey in. Here the strike itself is about half as fast,
# so that it can be seen.
hunt_shift = Track([(0, (0, 0, 0)), (.30, (0, -.006, .006)), (.62, (0, .030, -.006)), (.93, (0, .046, -.011)), (.985, (0, .010, .000)),
                    (1.05, (0, -.210, .060)), (1.10, (0, -.400, .084)), (1.135, (0, -.465, .078)), (1.20, (0, -.470, .040)),
                    (1.28, (0, -.440, .026)), (1.42, (0, -.370, .036)), (1.80, (0, -.300, .034)), (2.05, (0, -.170, .022)),
                    (2.32, (0, -.020, .000)), (2.50, (0, 0, 0)), (HUNT_SECONDS, (0, 0, 0))])
hunt_pitch = Track([(0, 0), (.30, 1.5), (.93, -3.5), (1.05, -6), (1.12, -10), (1.22, -19), (1.40, -13), (1.80, -11), (2.10, -5), (2.40, .6), (2.60, 0), (HUNT_SECONDS, 0)])
hunt_head = Track([(0, 0), (.16, 0), (.30, 4), (.62, 2), (.93, 5), (1.04, 6), (1.09, 15), (1.135, 13), (1.20, -4), (1.30, -17), (1.48, -10), (1.60, -15), (1.85, -12),
                   (2.10, -2), (2.45, 1.5), (2.75, 0), (HUNT_SECONDS, 0)])
hunt_hips = Track([(0, 0), (.62, 2), (.93, 4), (1.10, -7), (1.25, 5), (1.45, 9), (1.85, 6), (2.35, 0), (HUNT_SECONDS, 0)])
hunt_gape = Track([(0, 0), (1.035, 0), (1.075, 44), (1.10, 51), (1.14, 50), (1.19, 31), (1.25, 9), (1.30, 5), (1.36, 9), (1.42, 1.5), (1.50, 7), (1.60, 0), (HUNT_SECONDS, 0)])
hunt_tongue = Track([(0, 0), (1.06, 0), (1.115, 1), (1.135, 1), (1.205, 0), (HUNT_SECONDS, 0)])
hunt_shut = Track([(0, 0), (1.15, 0), (1.27, .95), (1.44, 1), (1.56, .1), (1.66, .85), (1.80, .9), (1.94, 0), (2.36, 0), (2.46, 1), (2.56, 1), (2.76, 0), (HUNT_SECONDS, 0)])
hunt_throat = Track([(0, 0), (.10, .7), (.22, 0), (1.45, 0), (1.62, 1.3), (1.78, .1), (2.42, 0), (2.54, 1.5), (2.72, 0), (3.0, .8), (3.2, 0), (HUNT_SECONDS, 0)])
hunt_heel = Track([(0, 0), (.95, 0), (1.05, 10), (1.13, 34), (1.25, 32), (1.80, 18), (2.20, 0), (HUNT_SECONDS, 0)])


def hand_over(pose, s, last, first, yaw, part, rise, peel=50):
    """A hand that goes from one place on the ground to another."""
    a, foot_a = pose.planted('arm', last, yaw, peel)
    b, foot_b = pose.planted('arm', first, yaw)
    go, swing = float(smooth(0, 1, part)), math.sin(math.pi * part)
    joint = mix(a, b, go) + Z * rise * swing
    foot = halfway(foot_a, foot_b, float(smooth(.1, .9, part)))
    hold = 1 - float(smooth(0, .3, part)) if part < .5 else float(smooth(.8, 1, part))
    pose.limb('arm', s, joint, foot, None, None, (30 * (1 - part) - 14 * part) * swing, 1 + .15 * swing, ground=hold, pins=(last if part < .5 else first, yaw))


def hunt(frog, u):
    """Played once: it sees the prey, gathers itself, strikes, wipes its mouth, swallows with its eyes and sits as before."""
    t = u * HUNT_SECONDS
    k = frog.legs
    pose = sitting(frog, shift=hunt_shift(t) * vec(k, k, 1), pitch=hunt_pitch(t), hips=(hunt_hips(t), 0), head=(hunt_head(t), 0, 0))
    closed = hunt_shut(t)
    pose.eyes(closed, closed)
    pose.jaws(hunt_gape(t), hunt_tongue(t))
    pose.breathe(hunt_throat(t), 0)
    spot, yaw = seat(frog, 'leg')
    for s in SIDES:
        joint, foot = pose.planted('leg', spot, yaw, hunt_heel(t))
        straight = norm(joint - at(pose.d['body'], frog.limbs['leg', 1].nodes[0]))
        part = float(smooth(6, 40, hunt_heel(t))) * .55
        pose.limb('leg', s, joint, foot, pose.reachable(1, joint, norm(SHANK * (1 - part) + straight * part)), mix(KNEE, vec(1.0, -.60, .35), part),
                  ground=1, pins=(spot, yaw))
        if s == 1 and .42 < t < .96:                # a hind toe twitches while it takes aim
            limb = frog.limbs['leg', s]
            name, root, *_ = limb.toes[3]
            m = pose.d[limb.names[-1]]
            tap = 16 * max(0, math.sin((t - .42) / .54 * 3 * math.pi)) ** 2
            for n in (name, name + '_tip'):
                pose.d[n] = place(turn(norm(m[:3, :3] @ np.cross(limb.floor, limb.e)), -tap), at(m, root)) @ pose.d[n]
    home, yaw = seat(frog, 'arm')
    ahead = home + vec(-.02, -.37 * k, 0)
    for s in SIDES:
        up, down = (1.00, 1.20) if s == 1 else (1.01, 1.23)
        back, there = (2.06, 2.30) if s == 1 else (1.86, 2.10)
        wipe, wiped = (1.34, 1.80) if s == 1 else (9, 9)
        if t < up:
            pose.stand('arm', s, home, yaw, 50 * float(smooth(up - .06, up, t)))
        elif t < down:
            hand_over(pose, s, home, ahead, yaw, (t - up) / (down - up), .085)
        elif t < wipe if s == 1 else t < back:
            peel = wipe if s == 1 else back
            pose.stand('arm', s, ahead, yaw, 50 * float(smooth(peel - .08, peel, t)))
        elif s == 1 and t < back + .24:
            # One hand wipes the prey in from the cheek to the lips, twice, and goes home.
            head = pose.d['head']
            face = Track([(1.34, (0, 0, 0)), (1.50, (.176, -.375, -.075)), (1.62, (.138, -.478, -.066)), (1.71, (.174, -.385, -.078)), (1.83, (.138, -.480, -.066)), (1.98, (.190, -.390, -.130))])
            front = Track([(1.50, 0), (1.62, 1), (1.71, .1), (1.83, 1), (1.98, .2)])(t)       # beside the cheek or before the lips
            a, foot_a = pose.planted('arm', ahead, yaw, 50)
            b, foot_b = pose.planted('arm', home, yaw)
            rub = at(head, face(max(t, 1.50)) + vec(0, 0, frog.bind))
            hand = head[:3, :3] @ frame(norm(mix(vec(-.40, -.86, .28), vec(-.86, -.36, .30), front)), mix(vec(.86, -.42, .05), vec(.40, -.90, .05), front))
            on = float(smooth(1.33, 1.53, t)) * (1 - float(smooth(1.88, back + .24, t)))
            away = t > 1.7
            joint = mix(b if away else a, rub, on)
            foot = halfway(foot_b if away else foot_a, hand, on)
            hold = float(smooth(back + .16, back + .24, t)) if away else 1 - float(smooth(1.34, 1.40, t))
            pose.limb('arm', s, joint, foot, None, mix(ELBOW, vec(1.0, .35, -.10), on), -3 * on, 1 - .25 * on, ground=hold, pins=(home if away else ahead, yaw))
        elif t < there:
            hand_over(pose, s, ahead, home, yaw, (t - back) / (there - back), .060)
        else:
            pose.stand('arm', s, home, yaw)
    return pose


CLIPS = {'hunt': (HUNT_SECONDS, hunt), 'idle': (IDLE_SECONDS, idle), 'hop': (HOP_SECONDS, hop), 'swim': (SWIM_SECONDS, swim), 'walk': (WALK_SECONDS, walk)}


# ---------------------------------------------------------------- how the skin follows the bones

def weigh(frog, co, normal, edges, distances, jaw=None):
    """Weights for each point: rows of points, columns in the order of frog.bones. `distances` gives how far each point
    is from the surface of the trunk, the legs and the arms alone; `jaw`, how much it belongs to the lower jaw."""
    n = len(co)
    co = co + vec(0, 0, frog.bind)
    names = list(frog.bones)
    col = {b: i for i, b in enumerate(names)}
    w = np.zeros((n, len(names)))
    a, b = edges.T
    count = np.bincount(np.r_[a, b], minlength=n).clip(1)
    trunk_d, leg_d, arm_d = distances
    order = list(frog.limbs)
    part = np.zeros((n, 4))
    for i, (kind, s) in enumerate(order):
        d, other = (leg_d, arm_d) if kind == 'leg' else (arm_d, leg_d)
        wide = .055 if kind == 'leg' else .036
        part[:, i] = smooth(-wide, wide, trunk_d - d + (.012 if kind == 'leg' else 0)) * (co[:, 0] * s > 0) * (d < other)
    length = np.linalg.norm(co[a] - co[b], axis=1)
    near = np.exp(-(length / .02) ** 2) + .05
    total_near = np.zeros(n)
    np.add.at(total_near, a, near)
    np.add.at(total_near, b, near)
    for _ in range(30):
        total = np.zeros_like(part)
        np.add.at(total, a, part[b] * near[:, None])
        np.add.at(total, b, part[a] * near[:, None])
        part = .5 * part + .5 * total / total_near[:, None]
    trunk = np.ones(n)
    part = smooth(.03, .97, part)

    def split(u):
        return np.maximum(0, 1 - 2 * u), 1 - np.abs(2 * u - 1), np.maximum(0, 2 * u - 1)

    for i, key in enumerate(order):
        l = frog.limbs[key]
        before, soft, rest = split(part[:, i])
        trunk = np.minimum(trunk, before)
        w[:, col[l.names[0].replace(str(l.s), '_soft' + str(l.s))]] += soft
        widths = [0, .075, .046, .034] if l.rear else [0, .058, .034]
        for j in range(1, len(l.names)):
            along = (co - l.nodes[j]) @ norm(l.dirs[j - 1] + l.dirs[j])
            # Inside the bend the skin turns sharply, so that a folded leg closes on itself without gaps.
            inside = smooth(-.012, .020, (co - l.nodes[j]) @ norm(l.dirs[j] - l.dirs[j - 1]))
            wide = widths[j] * (1 - .72 * inside)
            if l.dirs[j - 1] @ l.dirs[j] < -.3:         # a leg that is folded in the resting model: whichever bone is nearer
                along = (from_bone(co, l.nodes[j - 1], l.nodes[j]) - from_bone(co, l.nodes[j], l.nodes[j + 1])) / 2
                wide = widths[j] * .4
            x, y, z = split(smooth(-wide, wide, along))
            w[:, col[l.names[j - 1]]] += rest * x
            w[:, col[l.names[j].replace(str(l.s), '_soft' + str(l.s))]] += rest * y
            rest = rest * z
        close = []
        for name, root, middle, tip in l.toes:
            d = tip - root
            t = ((co - root) @ d) / (d @ d)
            close.append((np.linalg.norm(co - root - np.clip(t, -.1, 1.1)[:, None] * d, axis=1), t * np.linalg.norm(d)))
        dist = np.array([c[0] for c in close])
        share = np.exp(-((dist - dist.min(0)) / .0065) ** 2)
        share /= share.sum(0)
        for (name, root, middle, tip), sh, (_, t) in zip(l.toes, share, close):
            u = smooth(-.022, .026, t)
            v = smooth(-.022, .022, t - np.linalg.norm(middle - root))
            w[:, col[name]] += rest * sh * u * (1 - v)
            w[:, col[name + '_tip']] += rest * sh * u * v
            w[:, col[l.names[-1]]] += rest * sh * (1 - u)
    x, y, z = co.T
    front = 1 - smooth(.02, .24, y)
    skull = 1 - smooth(-.265, -.130, y)
    gular = (smooth(-.455, -.36, y) * (1 - smooth(-.20, -.10, y)) * (1 - smooth(.055, .14, np.abs(x))) * smooth(.05, .55, -normal[:, 2]))
    if jaw is not None:
        gular = gular * (jaw > .02)         # not the palate
    flank = np.exp(-((y - .03) / .09) ** 2) * smooth(.30, .85, np.abs(normal[:, 0])) * np.exp(-((z - frog.bind + .03) / .09) ** 2) * .85
    w[:, col['body']] += trunk * (1 - front)
    middle = trunk * front * (1 - skull)
    for s in SIDES:
        f = flank * (s * x > 0)
        w[:, col[f'flank{s}']] += middle * f
        middle = middle * (1 - f)
        big = frog.m['eye_size']
        brow = 1 - smooth(big * 1.15, big * 1.8, np.linalg.norm(co - mirror(frog.eye, s) - vec(0, 0, .006), axis=1))
        w[:, col[f'brow{s}']] += trunk * skull * (1 - gular) * brow
    w[:, col['chest']] += middle
    brows = w[:, col['brow-1']] + w[:, col['brow1']]
    w[:, col['throat']] += trunk * skull * gular
    w[:, col['head']] += trunk * skull * (1 - gular) - brows
    if jaw is not None:
        w[:, col['chin']] = w[:, col['throat']] * jaw
        w[:, col['throat']] *= 1 - jaw
        for b in ('head', 'chest', 'brow-1', 'brow1', 'flank-1', 'flank1', 'body'):
            w[:, col['Jaw']] += w[:, col[b]] * jaw
            w[:, col[b]] *= 1 - jaw
    return tidy(w)


def clear_the_ground(frog, co, weights):
    """Lifts the body until its own skin just touches the ground when the frog sits, and is clear of it when it walks."""
    names = list(frog.bones)
    body = [i for i, n in enumerate(names) if not n.startswith(('toe', 'finger', 'ankle', 'wrist', 'elbow', 'eye', 'lid', 'knee'))]
    near = np.nonzero(weights[:, body].sum(1) > .5)[0][::3]
    q, w = np.c_[co[near] + vec(0, 0, frog.bind), np.ones(len(near))], weights[near]

    def lowest(pose):
        return float(sum(w[:, i] * (q @ pose.d[n][2]) for i, n in enumerate(names) if w[:, i].any()).min())
    for _ in range(4):
        frog.sits -= lowest(idle(frog, 0)) + .002
        frog.walks = max(0, frog.walks + .035 - min(lowest(walk(frog, u)) for u in np.arange(0, .5, .1)))
    print(f'sits {frog.sits:+.3f} and walks {frog.walks:+.3f} body lengths higher than the first tree frog', flush=True)


def from_bone(co, a, b):
    e = b - a
    t = np.clip((co - a) @ e / (e @ e), 0, 1)
    return np.linalg.norm(co - a - t[:, None] * e, axis=1)


def tidy(w):
    """Four bones for each point at most."""
    w = w.clip(0)
    low = np.sort(w, 1)[:, -4][:, None]
    w = np.where(w < low, 0, w)
    w[w < .004] = 0
    return w / w.sum(1, keepdims=True)


# ---------------------------------------------------------------- in Blender

def eyelids(frog, material, uv_at, patch=.022):
    """Half shells that hide inside the eye and turn over it."""
    out = []
    around, rings, size = 32, 9, frog.m['eye_size'] * 1.035
    for s in SIDES:
        gaze, centre = mirror(frog.gaze, s), mirror(frog.shape.eye, s)
        across = norm(np.cross(Z, gaze))
        upright = np.cross(gaze, across)
        for part in ('lid_up', 'lid_low'):
            verts, tex, faces = [], [], []
            for r in range(rings + 1):
                a = math.pi / 2 * r / rings
                for i in range(around):
                    b = 2 * math.pi * i / around
                    way = -gaze * math.cos(a) + (across * math.cos(b) + upright * math.sin(b)) * math.sin(a)
                    verts.append(centre + way * size)
                    tex.append(uv_at + vec(math.cos(b), math.sin(b)) * patch * r / rings)
            for r in range(rings):
                for i in range(around):
                    j = (i + 1) % around
                    q = [r * around + i, r * around + j, (r + 1) * around + j, (r + 1) * around + i]
                    if r == 0:
                        q = [q[0], q[2], q[3]]
                    p = [verts[k] for k in q[:3]]
                    if np.cross(p[1] - p[0], p[2] - p[0]) @ (p[0] - centre) < 0:
                        q = q[::-1]
                    faces.append(q)
            me = bpy.data.meshes.new(part)
            me.from_pydata([tuple(v) for v in verts], [], faces)
            layer = me.uv_layers.new(name='UVMap')
            for loop in me.loops:
                layer.data[loop.index].uv = tex[loop.vertex_index]
            me.shade_smooth()
            me.materials.append(material)
            ob = bpy.data.objects.new(f'{part}{s}', me)
            bpy.context.scene.collection.objects.link(ob)
            out.append(ob)
    return out


def give_bones(frog, skin, whole, weights, size, name, tongue={}):
    """Joins skin and the pieces that are carried whole ({object: bone}) and binds them to a new skeleton."""
    names = list(frog.bones)
    groups = [skin.vertex_groups.new(name=n) for n in names]
    for i, g in enumerate(groups):
        ids = np.nonzero(weights[:, i])[0]
        for v, q in zip(ids.tolist(), weights[ids, i].tolist()):
            g.add([v], q, 'REPLACE')
    for ob, b in whole.items():
        ob.vertex_groups.new(name=b).add(range(len(ob.data.vertices)), 1.0, 'REPLACE')
    for ob, share in tongue.items():
        for i in range(5):
            g = ob.vertex_groups.new(name=f'Tongue{i + 1}')
            for v in np.nonzero(share[:, i])[0].tolist():
                g.add([v], float(share[v, i]), 'REPLACE')
    bpy.ops.object.select_all(action='DESELECT')
    for ob in (*whole, *tongue, skin):
        ob.select_set(True)
    bpy.context.view_layer.objects.active = skin
    bpy.ops.object.join()
    me = skin.data
    co = np.empty(len(me.vertices) * 3, np.float32)
    me.vertices.foreach_get('co', co)
    co = co.reshape(-1, 3) + vec(0, 0, frog.bind)
    # Without a clip the frog stands on the ground with its nose up, about as long and as high as when it sits: engines take
    # the size of an animal from this shape.
    frog.stance = place(turn((1, 0, 0), -SIT['pitch'] - 3), frog.middle)
    frog.stance[2, 3] -= (co @ frog.stance[2, :3] + frog.stance[2, 3]).min()
    co = (co @ frog.stance[:3, :3].T + frog.stance[:3, 3]) * size
    me.vertices.foreach_set('co', co.astype(np.float32).ravel())
    me.update()
    rig = bpy.data.objects.new(name, bpy.data.armatures.new(name))
    bpy.context.scene.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode='EDIT')
    for n, (parent, head, tail) in frog.bones.items():
        q = rig.data.edit_bones.new(n)
        q.head, q.tail = tuple(at(frog.stance, head) * size), tuple(at(frog.stance, tail) * size)
        q.align_roll((0, 0, 1))
        if parent:
            q.parent = rig.data.edit_bones[parent]
    bpy.ops.object.mode_set(mode='OBJECT')
    skin.parent = rig
    m = skin.modifiers.new('bones', 'ARMATURE')
    m.object = rig
    return rig


def bone_matrices(rig, frog, size):
    rest = {b.name: np.array(b.matrix_local) for b in rig.data.bones}
    back = {n: np.linalg.inv(m) for n, m in rest.items()}
    away = np.linalg.inv(frog.stance)

    def local(pose):
        d = {n: m @ away for n, m in pose.d.items()}
        for m in d.values():
            m[:3, 3] *= size
        return {n: back[n] @ (d[n] if p is None else np.linalg.inv(d[p]) @ d[n]) @ rest[n] for n, (p, *_) in frog.bones.items()}
    return local


def strike(rig, frog, size, pose):
    """Puts the skeleton into a pose."""
    for n, m in bone_matrices(rig, frog, size)(pose).items():
        rig.pose.bones[n].matrix_basis = Matrix(m.tolist())
    bpy.context.view_layer.update()


def record(rig, frog, size, clips=None):
    """Turns the poses into one action for each clip."""
    local = bone_matrices(rig, frog, size)
    rig.animation_data_create()
    for q in rig.pose.bones:
        q.rotation_mode = 'QUATERNION'
    actions, tightest = {}, {}
    for clip, (seconds, move) in (clips or CLIPS).items():
        action = bpy.data.actions.new(clip)
        action.use_fake_user = True
        rig.animation_data.action = action
        count = round(seconds * FPS)
        out = {name: np.zeros((count + 1, 10)) for name in frog.bones}
        for f in range(count + 1):
            pose = move(frog, 0.0 if f == count else f / count)
            tightest[clip] = max(tightest.get(clip, 0), max(pose.stretched.values()))
            for name, m in local(pose).items():
                loc, rot, scale = Matrix(m.tolist()).decompose()
                row = out[name]
                if f and np.dot(row[f - 1, 3:7], rot) < 0:
                    rot.negate()
                row[f] = *loc, *rot, *scale
        for name, rows in out.items():
            for path, columns in (('location', range(0, 3)), ('rotation_quaternion', range(3, 7)), ('scale', range(7, 10))):
                if path == 'scale' and name not in ('throat', 'chin') and not name.startswith('lid'):
                    continue
                for i, c in enumerate(columns):
                    curve = action.fcurve_ensure_for_datablock(rig, f'pose.bones["{name}"].{path}', index=i, group_name=name)
                    curve.keyframe_points.add(count + 1)
                    curve.keyframe_points.foreach_set('co', np.c_[np.arange(count + 1), rows[:, c]].ravel())
                    curve.keyframe_points.foreach_set('interpolation', [1] * (count + 1))
                    curve.update()
        actions[clip] = action
    print('longest reach of any limb:', {k: round(float(v), 3) for k, v in tightest.items()}, flush=True)
    return actions



# ---------------------------------------------------------------- a whole frog

def grow(name, measurements, look, length=.40, triangles=52000, size=2048, step=.0034):
    """Makes a frog from measurements (frog_body.TREE_FROG) and colours (frog_skin.TREE_FROG_SKIN), with skeleton and clips."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    folder = tempfile.mkdtemp(prefix='frog_')
    clay, shape, parts = frog_body.sculpt(measurements, step)
    skin = frog_skin.solid(clay, parts['open'], triangles, shape)
    co, jaw = frog_mouth.close_up(clay, parts, frog_skin.points(skin.data))
    skin.data.vertices.foreach_set('co', co.astype(np.float32).ravel())
    skin.data.update()
    frog_skin.dress(skin, clay, shape, parts, look, folder, size)
    iris = frog_skin.material('eye', frog_skin.iris(look, folder), .07)
    frog = Frog(measurements)
    whole = {}
    for s in SIDES:
        whole[frog_skin.eyeball(f'eye{s}', mirror(shape.eye, s), mirror(shape.gaze, s), measurements['eye_size'], iris)] = f'eye{s}'
    me = skin.data
    co = frog_skin.points(me)
    normal, edges = np.empty(len(co) * 3, np.float32), np.empty(len(me.edges) * 2, int)
    me.vertices.foreach_get('normal', normal)
    me.edges.foreach_get('vertices', edges)
    far = [frog_skin.sample(clay, parts[k], co) for k in ('body', 'leg', 'arm')]
    weights = weigh(frog, co, normal.reshape(-1, 3), edges.reshape(-1, 2), far, jaw)
    clear_the_ground(frog, co, weights)
    # The eyelids take their skin from the top of the head.
    above = int(np.argmin(np.linalg.norm(co - vec(.035, -.255, .10), axis=1)))
    uv = np.array(me.uv_layers[0].data[next(q.index for q in me.loops if q.vertex_index == above)].uv)
    whole.update({ob: ob.name for ob in eyelids(frog, me.materials[0], uv)})
    tongue, along = frog_mouth.tongue(look, folder)
    rig = give_bones(frog, skin, whole, weights, length, measurements.get('name', name), {tongue: along})
    skin.name = skin.data.name = name
    return finish(rig, frog, length)


def fit(name, source, points, length=.40, spin=0):
    """Puts the skeleton into a frog that was modelled elsewhere, a .blend or .glb. See FROGS.md for `points`."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
    from animals_common import Animal
    animal = Animal(name, source=source, length=length, spin=spin)
    p = {k: np.array(v, float) for k, v in points.items()}
    snout, vent = (vec(0, *p[k]) if len(p[k]) == 2 else p[k] for k in ('snout', 'vent'))
    one = np.linalg.norm(vent - snout)                                          # its body length
    level = turn((1, 0, 0), -math.degrees(math.atan2(vent[2] - snout[2], vent[1] - snout[1])))
    move = lambda q: (np.asarray(q, float) - (snout + vent) / 2) @ level.T / one
    floor = level @ Z
    legs, arms = move(p['leg']), move(p['arm'])

    def digits(start, pairs):
        out = [(move(a), move((a * .48 + b * .52)), move(b)) for a, b in pairs]
        way = np.mean([a for a, _, _ in out], 0) - start
        way = way - way @ floor * floor
        return out, way, np.linalg.norm(way)
    toes, foot, sole_long = digits(legs[-1], p['toes'])
    fingers, hand, palm = digits(arms[-1], p['fingers'])
    size = float(p['eye_size']) / one
    m = {**TREE_FROG, 'name': name, 'mouth': False, 'leg_joints': legs, 'arm_joints': arms, 'toe_points': toes, 'finger_points': fingers,
         'foot_way': foot, 'hand_way': hand, 'sole': sole_long, 'palm': palm, 'floor': floor,
         'eye': move(p['eye']), 'eye_size': size, 'gaze': level @ p['gaze'] if 'gaze' in p else TREE_FROG['gaze']}
    if 'neck' in p:
        m['neck'] = move(vec(0, *p['neck']))

    # The model in body lengths, level, each place once.
    me = animal.mesh.data
    me.transform(Matrix([[*(level[i] / one), -(level[i] @ (snout + vent) / 2) / one] for i in range(3)] + [[0, 0, 0, 1]]))
    all_co = frog_skin.points(me)
    same, a, b = animal.links()
    count = same.max() + 1
    co, normal = np.zeros((count, 3)), np.zeros((count, 3))
    co[same] = all_co
    each = np.empty(len(all_co) * 3, np.float32)
    me.vertices.foreach_get('normal', each)
    np.add.at(normal, same, each.reshape(-1, 3))
    normal /= np.linalg.norm(normal, axis=1, keepdims=True) + 1e-9
    side = np.abs(co) * vec(1, 0, 0) + co * vec(0, 1, 1)

    # How far each point is from the trunk, the legs and the arms alone.
    wide = frog_body.curve(TREE_FROG['width'])(side[:, 1]) * float(p['width']) / one / .197
    high = frog_body.curve(TREE_FROG['top'])(side[:, 1]) * float(p['height']) / one / .123
    trunk_mid = np.interp(side[:, 1], (-.5, 0, .5), (0, float(move(vec(0, *p['middle']))[2]) if 'middle' in p else 0, 0))
    wide, high = np.maximum(wide, .01), np.maximum(high, .01)
    trunk = (np.hypot(side[:, 0] / wide, (side[:, 2] - trunk_mid) / high) - 1) * np.minimum(wide, high)
    trunk = np.where(np.abs(side[:, 1]) > .5, np.maximum(trunk, np.abs(side[:, 1]) - .5), trunk)

    def from_limb(joints, digits_):
        pieces = [(joints[i], joints[i + 1]) for i in range(len(joints) - 1)]
        pieces += [(joints[-1], q[0]) for q in digits_] + [(q[0], q[2]) for q in digits_]
        d = np.array([from_bone(side, *q) for q in pieces])
        owner = d.argmin(0)
        thick = []
        for i, (q0, q1) in enumerate(pieces):
            t = (side - q0) @ (q1 - q0) / ((q1 - q0) @ (q1 - q0))
            mine = d[i][(owner == i) & (t > .35) & (t < .75) & (d[i] < .10)]
            thick.append(np.median(mine) if len(mine) > 5 else .02)
        return (d - np.array(thick)[:, None]).min(0)
    far = [trunk, from_limb(legs, toes), from_limb(arms, fingers)]
    # Heights of toes and palms above the ground they stand on.
    down = lambda q, near: float(np.percentile((q - side[np.linalg.norm(side - q, axis=1) < near]) @ floor, 97))
    m['toe_height'] = float(np.clip(np.median([down(q[2], .03) for q in toes + fingers]), .004, .03))
    m['palm_height'] = {'leg': float(np.clip(down(legs[-1], .035), .008, .04)), 'arm': float(np.clip(down(arms[-1], .035), .008, .04))}

    frog = Frog(m)
    weights = weigh(frog, co, normal, np.stack([a, b], 1), far)[same]
    clear_the_ground(frog, all_co, weights)
    # Eyes that are pieces of their own turn and close; other eyes only sink.
    part, names, whole = animal.parts(), list(frog.bones), {}
    for s in SIDES:
        eye = mirror(m['eye'], s)
        loose = [k for k in np.unique(part) if k != np.bincount(part).argmax()
                 and np.linalg.norm(all_co[part == k] - eye, axis=1).max() < size * 1.7]
        for k in loose:
            weights[part == k] = 0
            weights[part == k, names.index(f'eye{s}')] = 1
        whole[s] = bool(loose)
    lids = {}
    if all(whole.values()):
        body = np.bincount(part).argmax()
        face = min((f for f in me.polygons if part[f.vertices[0]] == body),
                   key=lambda f: np.linalg.norm(np.array(f.center) - m['eye'] - vec(-.02, 0, size * 1.45)))
        me.uv_layers[0].name = 'UVMap'
        uv = np.mean([me.uv_layers[0].data[i].uv for i in face.loop_indices], 0)
        lids = {ob: ob.name for ob in eyelids(frog, me.materials[face.material_index], uv, .002)}
    rig = give_bones(frog, animal.mesh, lids, weights, length, name)
    animal.mesh.name = me.name = name
    print(f'body {one:.3f} long, legs {frog.legs:.2f} and arms {frog.arms:.2f} of the tree frog\'s, eyes move: {all(whole.values())}', flush=True)
    return finish(rig, frog, length)


def finish(rig, frog, length):
    """Adds the clips and shows the frog sitting."""
    scene = bpy.context.scene
    scene.render.fps = FPS
    actions = record(rig, frog, length)
    scene.frame_start, scene.frame_end = 0, round(IDLE_SECONDS * FPS)
    rig.animation_data.action = actions['idle']
    scene.frame_set(0)
    far = walk_length(frog) * length
    print(f'one walk cycle: {far:.4f} forward in {WALK_SECONDS} s, so {far / WALK_SECONDS:.4f} a second', flush=True)
    caught = hunt(frog, CATCH / HUNT_SECONDS).tip * length
    print(f'hunt: {CATCH} s after the start the tongue reaches {-caught[1]:.3f} ahead of the middle, {caught[2]:.3f} above the ground', flush=True)
    return rig, frog


def save(path):
    """Writes path.glb and path.blend."""
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.export_scene.gltf(
        filepath=path + '.glb', export_format='GLB', export_animation_mode='ACTIONS', export_force_sampling=True,
        export_image_format='AUTO', export_jpeg_quality=95, export_tangents=True, export_cameras=False, export_lights=False,
        export_yup=True, export_influence_nb=4)
    bpy.ops.wm.save_as_mainfile(filepath=path + '.blend')
