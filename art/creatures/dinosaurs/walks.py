"""Redraws the legs of the walk clips so that each foot lands, stays exactly
where it is while the body goes over it, and lifts clearly for the next step.
The rest of the body moves as before. Prints the stride for each scene file:
how far one round of the clip carries the animal, in body lengths.

    python art/creatures/dinosaurs/walks.py [names]

A foot that stays down moves back through the model at one even speed, so an
engine that plays the clip as fast as the animal goes shows no sliding."""

import io
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import glb_clips  # noqa: E402
from glb_clips import Model, about, times  # noqa: E402

ASSETS = Path(__file__).resolve().parents[3] / "engine/assets/dino"
FRAMES = 40

# Each leg as its upper joint, the one below, and the foot, and when in the
# round it lifts. Without a foot joint the lower one carries the sole.
# A four-footed walk goes left hind, left fore, right hind, right fore.
QUADRUPED = dict(duty=0.7, reach=0.24, lift=0.16)
BIPED = dict(duty=0.62, reach=0.34, lift=0.24)
SAUROPOD = dict(QUADRUPED, legs=[
    ("Bone.l.004", "Bone.l.005", "Bone.l.006", 0.0), ("Bone.l", "Bone.l.001", "Bone.l.002", 0.25),
    ("Bone.r.004", "Bone.r.005", "Bone.r.006", 0.5), ("Bone.r", "Bone.r.001", "Bone.r.002", 0.75)])
STEGOSAURUS = dict(QUADRUPED, legs=[
    ("UpperLeg.L", "LowerLeg.L", "BackFoot.L", 0.0), ("UpperArm.L", "LowerArm.L", "Foot.L", 0.25),
    ("UpperLeg.R", "LowerLeg.R", "BackFoot.R", 0.5), ("UpperArm.R", "LowerArm.R", "Foot.R", 0.75)])
TRICERATOPS = dict(QUADRUPED, legs=[
    ("thigh.L", "shin.L", "foot.L", 0.0), ("upperarm.L", "forearm.L", None, 0.25),
    ("thigh.R", "shin.R", "foot.R", 0.5), ("upperarm.R", "forearm.R", None, 0.75)])
PARASAUROLOPHUS = dict(QUADRUPED, legs=[
    ("leg2.L", "leg3.L", "leg4.L", 0.0), ("arm2.L", "arm3.L", "arm4.L", 0.25),
    ("leg2.R", "leg3.R", "leg4.R", 0.5), ("arm2.R", "arm3.R", "arm4.R", 0.75)])
RAPTOR = dict(BIPED, legs=[
    ("UpperLeg.L", "LowerLeg.L", "Foot.L", 0.0), ("UpperLeg.R", "LowerLeg.R", "Foot.R", 0.5)])
# On the ground a pterosaur walks on its hind feet and its folded hands.
PTERANODON = dict(QUADRUPED, duty=0.66, legs=[
    ("femur.L", "tibiotarsus.L", "pes_digit_III_phalanx.L", 0.0), ("humerus.L", "forearm.L", "digit_II_phalanx.L", 0.25),
    ("femur.R", "tibiotarsus.R", "pes_digit_III_phalanx.R", 0.5), ("humerus.R", "forearm.R", "digit_II_phalanx.R", 0.75)])

WALKERS = {
    "argentinosaurus": SAUROPOD, "argentinosaurus_baby": SAUROPOD,
    "stegosaurus": STEGOSAURUS, "stegosaurus_baby": STEGOSAURUS,
    "triceratops": TRICERATOPS, "triceratops_baby": TRICERATOPS,
    "parasaurolophus": PARASAUROLOPHUS, "parasaurolophus_young": PARASAUROLOPHUS,
    "raptor": RAPTOR, "pteranodon": PTERANODON,
}


def back(turn):
    return turn * np.array([-1, -1, -1, 1])


def spin(turn, way):
    """`way` turned by the rotation `turn`."""
    return times(times(turn, np.array([*way, 0.0])), back(turn))[:3]


def between(a, b):
    """The smallest turn that takes the direction `a` to `b`."""
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
    out = np.array([*np.cross(a, b), 1.0 + float(a @ b)])
    return out / np.linalg.norm(out)


def read_clip(model, name):
    tracks = {}
    clip = next(a for a in model.doc["animations"] if a["name"] == name)
    for channel in clip["channels"]:
        sampler = clip["samplers"][channel["sampler"]]
        at = model.read(sampler["input"])[:, 0].astype(float)
        values = model.read(sampler["output"]).astype(float)
        if sampler.get("interpolation") == "CUBICSPLINE":
            values = values[1::3]
        tracks[channel["target"]["node"], channel["target"]["path"]] = (at, values)
    return tracks


def moment(tracks, t):
    turns, places = {}, {}
    for (node, path), (at, values) in tracks.items():
        value = np.array([np.interp(t, at, values[:, c]) for c in range(values.shape[1])])
        if path == "rotation":
            turns[node] = value / np.linalg.norm(value)
        elif path == "translation":
            places[node] = value
    return turns, places


def redraw(name, kind):
    model = Model(ASSETS / (name + ".glb"), "idle")
    walk = read_clip(model, "walk")
    seconds = max(at[-1] for at, _ in walk.values())
    # Bones keep their lengths: some walks stretch them, or bend a joint in
    # between, such as an ankle, which is held as it stands.
    for upper, lower, foot, _ in kind["legs"]:
        for end, top in ((lower, upper), (foot, lower)):
            if not end:
                continue
            walk.pop((model.joint(end), "translation"), None)
            between_them = model.parent[model.joint(end)]
            while between_them != model.joint(top):
                walk.pop((between_them, "translation"), None)
                walk.pop((between_them, "rotation"), None)
                between_them = model.parent[between_them]
    stand, stood = model.pose({})
    points = model.skin({})
    # As the engine measures an animal: the mesh as it is bound.
    # As the engine measures it: standing, not as the mesh was bound.
    long = np.ptp(model.skin({})[:, 2])

    legs = []
    for upper, lower, foot, phase in kind["legs"]:
        a, b = model.joint(upper), model.joint(lower)
        c = model.joint(foot) if foot else None
        if c is None:
            # The sole: the lowest of what the lower joint moves.
            mine = points[model.most == model.joints.index(b)]
            sole = mine[mine[:, 1] < mine[:, 1].min() + 0.2 * np.ptp(mine[:, 1])].mean(0)
        else:
            sole = stand[c][:3, 3].copy()
        top, knee = stand[a][:3, 3], stand[b][:3, 3]
        leg = np.linalg.norm(knee - top) + np.linalg.norm(sole - knee)
        # Which way its knee points, standing.
        line = (sole - top) / np.linalg.norm(sole - top)
        pole = (knee - top) - line * ((knee - top) @ line)
        if np.linalg.norm(pole) < 0.02 * leg:
            # A straight leg bends its knee forwards behind, backwards in front.
            pole = np.array([0.0, 0.0, 1.0 if top[2] < 0 else -1.0])
        inside = np.linalg.inv(stand[b]) @ np.array([*sole, 1.0])
        legs.append(dict(a=a, b=b, c=c, phase=phase, sole=sole, pole=pole / np.linalg.norm(pole),
                         inside=inside, long=leg))

    # One stride for all legs, from the shortest.
    shortest = min(leg["long"] for leg in legs)
    half = kind["reach"] * shortest
    duty = kind["duty"]
    height = kind["lift"] * shortest
    # The body comes down a little, so that straight legs have room to reach.
    drop = max(leg["long"] - math.sqrt(max(leg["long"] ** 2 - half**2, 0.0)) for leg in legs) + 0.01 * shortest
    root = model.joints[0]
    while model.parent.get(root) in model.joints:
        root = model.parent[root]

    moments = [seconds * k / FRAMES for k in range(FRAMES + 1)]
    # How far the walk carries the hips and shoulders off from where they stand.
    astray = np.mean([model.pose(*moment(walk, t % seconds))[0][leg["a"]][:3, 3] - stand[leg["a"]][:3, 3]
                      for t in moments for leg in legs], axis=0) * [0.0, 1.0, 1.0]
    poses, short, soles = [], 0.0, []
    # Lower until every foot reaches all of its way.
    for attempt in range(8):
      if attempt:
          if short < 0.002 * shortest:
              break
          drop += 1.5 * short + 0.002 * shortest
      poses, short, soles = [], 0.0, []
      for t in moments:
          turns, places = moment(walk, t % seconds)
          above = model.parent.get(root)
          frame = np.identity(3) if above is None else model.pose(turns, places)[0][above][:3, :3]
          places[root] = places.get(root, model.part(root, "translation", [0, 0, 0])) \
              + np.linalg.solve(frame, -astray - [0.0, drop, 0.0])
          at, turned = model.pose(turns, places)
          for leg in legs:
              part = (t / seconds + leg["phase"]) % 1.0
              if part < duty:
                  ahead, up = half - 2 * half * part / duty, 0.0
              else:
                  u = (part - duty) / (1 - duty)
                  ahead, up = -half + 2 * half * u * u * (3 - 2 * u), height * math.sin(math.pi * u)
              a, b, c = leg["a"], leg["b"], leg["c"]
              top, knee = at[a][:3, 3], at[b][:3, 3]
              end = at[c][:3, 3] if c is not None else (at[b] @ leg["inside"])[:3]
              goal = leg["sole"] + [0.0, up, ahead]
              one, two = np.linalg.norm(knee - top), np.linalg.norm(end - knee)
              off = goal - top
              far = np.linalg.norm(off)
              reach = min(max(far, abs(one - two) * 1.001), (one + two) * 0.9999)
              short = max(short, far - reach)
              way = off / far
              along = (one**2 - two**2 + reach**2) / (2 * reach)
              out = leg["pole"] - way * (leg["pole"] @ way)
              new_knee = top + way * along + out / np.linalg.norm(out) * math.sqrt(max(one**2 - along**2, 0.0))
              first = between(knee - top, new_knee - top)
              then = between(spin(first, end - knee), top + way * reach - new_knee)
              upper = times(first, turned[a])
              lower = times(then, times(first, turned[b]))
              turns[a] = times(back(turned[model.parent[a]]), upper)
              turns[b] = times(back(times(upper, times(back(turned[a]), turned[model.parent[b]]))), lower)
              if c is not None:
                  # The sole stays level, as it stood.
                  turns[c] = times(back(times(lower, times(back(turned[b]), turned[model.parent[c]]))), stood[c])
          poses.append((turns, places))
          soles.append([(at_[:3, 3] if leg["c"] is not None else (at_ @ leg["inside"])[:3])
                        for leg in legs
                        for at_ in [model.pose(turns, places)[0][leg["c"] if leg["c"] is not None else leg["b"]]]])

    # How far the soles stray from an even backward glide while they are down.
    speed = 2 * half / (duty * seconds)
    worst = 0.0
    for i, leg in enumerate(legs):
        for k in range(FRAMES):
            first = (moments[k] / seconds + leg["phase"]) % 1.0
            then = first + 1.0 / FRAMES
            if then < duty:
                step = soles[k + 1][i] - soles[k][i]
                wrong = np.linalg.norm(step - [0.0, 0.0, -speed * seconds / FRAMES])
                worst = max(worst, wrong / (speed * seconds / FRAMES))

    # Keeps one stand pose for what the walk doesn't move.
    model.forget(["walk"])
    model.add("walk", moments, poses)
    model.save()
    print(f"{name:22} stride {2 * half / duty / long:.3f}  round {seconds:.2f}s  lift {height / shortest:.0%}  "
          f"drop {drop / shortest:.1%}  short {short / shortest:.1%}  stray {worst:.0%}")


# A two-legged walk as large animals walk it, drawn from the standing pose.
# The ball of the foot lands, stays put while the body goes over it, and the
# heel comes up to push off before the foot is carried forward again. The body
# is highest over the standing leg and leans to it, hips and shoulders turn
# against each other, the head stays level and the tail swings the other way.
THEROPODS = {
    "trex": dict(
        seconds=3.0, stride=0.34, duty=0.65, lift=0.17,
        sides=(".L", ".R"), hip="DEF-thigh", knee="DEF-shin", ankle="DEF-metatarsus",
        toes=["DEF-toe.I.01", "DEF-toe.II.01", "DEF-toe.III.01", "DEF-toe.IV.01"], ball="DEF-toe.III.01",
        pelvis="DEF-pelvis", spine=["DEF-spine.01", "DEF-spine.02", "DEF-spine.03", "DEF-spine.04"],
        neck=["DEF-neck.01", "DEF-neck.02", "DEF-neck.03", "DEF-neck.04"], head="DEF-head",
        tail=[f"DEF-tail.{i:02}" for i in range(1, 13)], arms=["DEF-upperarm"],
        bob=0.12, sway=0.085, roll=5.5, yaw=7.5, heave=8.0, work=15.0, wave=4.5, lag=0.065,
        jaw=("DEF-jaw", -20), corner=0.62, turns=(60.0, 2.4)),
    # Small and light: quicker steps, a higher foot, less weight to move over.
    "raptor": dict(
        seconds=1.3, stride=0.28, duty=0.6, lift=0.45, fold={"LowerArm": -35},
        sides=(".L", ".R"), hip="UpperLeg", knee="LowerLeg", ankle="Ankle",
        toes=["PinkyToe1", "MiddleToe1", "BigToe1"], ball="Foot",
        pelvis="Root", spine=["Spine_1", "Spine_2", "Spine_3"], neck=["Neck_1", "Neck_2", "Neck_3"], head="Head",
        tail=[f"Tail_{i}" for i in range(1, 11)], arms=["UpperArm"],
        bob=0.024, sway=0.035, roll=2.0, yaw=4.0),
}
X, Y, Z = 0, 1, 2


def rolled(angle, axis):
    """A turn of `angle` degrees about one of the model's axes."""
    return about(axis, math.radians(angle))


def along(u, keys):
    """The value at `u`, gliding from one key, (where, value), to the next."""
    for (a, v), (b, w) in zip(keys, keys[1:]):
        if u <= b:
            k = min(max((u - a) / (b - a), 0.0), 1.0)
            return v + (w - v) * k * k * (3 - 2 * k)
    return keys[-1][1]


def fold_arms(model, bones):
    """Holds the arms up in every clip, where they hang to the ground: the
    engine takes what touches it for a leg. `bones` is {name: degrees}."""
    turns = {}
    for name, angle in bones.items():
        for side in (".L", ".R"):
            turns[model.joint(name + side)] = (math.radians(angle), 0.0)
    for node, turned in model.tipped(turns).items():
        stood = model.part(node, "rotation", [0, 0, 0, 1])
        more = times(turned, stood * np.array([-1, -1, -1, 1]))
        for clip in model.doc["animations"]:
            for channel in clip["channels"]:
                if channel["target"] != {"node": node, "path": "rotation"}:
                    continue
                sampler = clip["samplers"][channel["sampler"]]
                values = [times(more, value) for value in model.read(sampler["output"]).astype(float)]
                sampler["output"] = model.write(values, "VEC4")
        model.stand[node, "rotation"] = turned


def darken_mouth(model, back_of):
    """Darkens the red inside of the mouth behind `back_of` of the head's
    length: it shows at the corner of a shut mouth, and reads as open."""
    head = model.of("DEF-head", "DEF-jaw", "DEF-tongue")
    z = model.points[:, 2]
    low, high = z[head].min(), z[head].max()
    # Not the eyes, which are red too and sit high.
    y = model.points[:, 1]
    hind = head & (z < low + back_of * (high - low)) & (y < y[head].min() + 0.65 * np.ptp(y[head]))
    part = model.doc["meshes"][0]["primitives"][0]
    glb_clips.SIZES["VEC2"] = 2
    uv = model.read(part["attributes"]["TEXCOORD_0"]).astype(float)
    index = model.read(part["indices"]).astype(int).reshape(-1, 3)
    material = model.doc["materials"][part["material"]]
    source = model.doc["textures"][material["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]
    view = model.doc["bufferViews"][model.doc["images"][source]["bufferView"]]
    start, length = view.get("byteOffset", 0), view["byteLength"]
    image = Image.open(io.BytesIO(bytes(model.blob[start : start + length]))).convert("RGB")
    mask = Image.new("L", image.size, 0)
    for corners in index[hind[index].all(axis=1)]:
        ImageDraw.Draw(mask).polygon([tuple(uv[i] * image.size) for i in corners], fill=255, outline=255)
    pixels = np.array(image).astype(float)
    red = (np.array(mask) > 0) & (pixels[..., 0] > 1.5 * pixels[..., 1]) & (pixels[..., 0] > 1.3 * pixels[..., 2])
    pixels[red] = pixels[red] * 0.12 + np.array([40.0, 30.0, 22.0])
    for quality in range(92, 40, -4):
        out = io.BytesIO()
        Image.fromarray(pixels.astype(np.uint8)).save(out, "JPEG", quality=quality)
        if out.tell() <= length:
            break
    assert out.tell() <= length
    model.blob[start : start + out.tell()] = out.getvalue()
    view["byteLength"] = out.tell()
    model.blob[start + out.tell() : start + length] = bytes(length - out.tell())


def bend(model, turns, places, hip, knee, end_joint, goal, pole):
    """Turns a leg's two bones so that `end_joint` is at `goal`, the knee
    towards `pole`. Says how far the goal was out of reach."""
    at, turned = model.pose(turns, places)
    top, mid, end = at[hip][:3, 3], at[knee][:3, 3], at[end_joint][:3, 3]
    one, two = np.linalg.norm(mid - top), np.linalg.norm(end - mid)
    off = goal - top
    far = np.linalg.norm(off)
    got = min(max(far, abs(one - two) * 1.001), (one + two) * 0.999)
    way = off / far
    there = (one**2 - two**2 + got**2) / (2 * got)
    out = pole - way * (pole @ way)
    bent = top + way * there + out / np.linalg.norm(out) * math.sqrt(max(one**2 - there**2, 0.0))
    first = between(mid - top, bent - top)
    then = between(spin(first, end - mid), top + way * got - bent)
    upper = times(first, turned[hip])
    lower = times(then, times(first, turned[knee]))
    turns[hip] = times(back(turned[model.parent[hip]]), upper)
    turns[knee] = times(back(times(upper, times(back(turned[hip]), turned[model.parent[knee]]))), lower)
    return far - got


def theropod(name, kind):
    model = Model(ASSETS / (name + ".glb"), "idle")
    model.forget(["walk", "start", "stop", "turn_left", "turn_right"])
    marks = model.doc["asset"].setdefault("extras", {})
    if "fold" in kind and not marks.get("arms folded"):
        fold_arms(model, kind["fold"])
        marks["arms folded"] = True
    if "corner" in kind and not marks.get("mouth darkened"):
        darken_mouth(model, kind["corner"])
        marks["mouth darkened"] = True
    stand, stood = model.pose({})
    where = {i: stand[i][:3, 3].copy() for i in stand}
    # As the engine measures it: standing, not as the mesh was bound.
    whole = model.skin({})
    long = np.ptp(whole[:, 2])
    # What the engine turns it about, when it turns on the spot: its middle.
    middle = np.array([(whole[:, 0].min() + whole[:, 0].max()) / 2, 0.0, (whole[:, 2].min() + whole[:, 2].max()) / 2])
    duty, seconds = kind["duty"], kind["seconds"]
    pelvis = model.joint(kind["pelvis"])
    legs = []
    for side, phase in zip(kind["sides"], (0.0, 0.5)):
        hip, knee, ankle, ball = (model.joint(kind[part] + side) for part in ("hip", "knee", "ankle", "ball"))
        chain = [where[i] for i in (hip, knee, ankle, ball)]
        size = sum(np.linalg.norm(b - a) for a, b in zip(chain, chain[1:]))
        line = (where[ankle] - where[hip]) / np.linalg.norm(where[ankle] - where[hip])
        pole = (where[knee] - where[hip]) - line * ((where[knee] - where[hip]) @ line)
        legs.append(dict(hip=hip, knee=knee, ankle=ankle, ball=ball, phase=phase, size=size,
                         toes=[model.joint(t + side) for t in kind["toes"]], pole=pole / np.linalg.norm(pole)))
    leg = legs[0]["size"]
    cycle = kind["stride"] * long
    half = cycle * duty / 2
    height = kind["lift"] * leg
    speed = cycle / seconds

    def turn(turns, places, node, quat):
        """Turns a node by `quat`, measured in the model, on top of what it has."""
        _, turned = model.pose(turns, places)
        above = model.parent.get(node)
        over = turned[above] if above is not None else np.array([0.0, 0.0, 0.0, 1.0])
        own = turns.get(node, model.part(node, "rotation", [0, 0, 0, 1]))
        turns[node] = times(times(back(over), quat), times(over, own))

    def set_world(turns, places, node, quat):
        _, turned = model.pose(turns, places)
        turns[node] = times(back(turned[model.parent[node]]), quat)

    def posed(t, feet, drop, amount=1.0, bend_to=0.0):
        """The pose at the share `t` of a round, with each foot as `feet` says:
        (ahead, up, heel, curl, swivel). `amount` is how much the body moves as
        in walking; `bend_to` turns it towards that side, head first."""
        turns, places = {}, {}
        # Over the standing leg it is highest, and leans to it.
        over = math.cos(2 * math.pi * (t - duty / 2))
        bob = amount * kind["bob"] * leg * math.cos(4 * math.pi * (t - duty / 2))
        sway = amount * kind["sway"] * leg * over
        # Turning, the hips keep still and the wave runs from the head back.
        yaw = -kind["yaw"] * math.cos(2 * math.pi * t) * amount * (0.4 if bend_to else 1.0)
        roll = amount * kind["roll"] * over

        def lead(late):
            """How far a part is ahead of the hips, the further back the later."""
            return bend_to * (1.0 + 0.35 * math.cos(4 * math.pi * (t - late)))

        above = model.parent.get(pelvis)
        frame = np.identity(3) if above is None else stand[above][:3, :3]
        places[pelvis] = model.part(pelvis, "translation", [0, 0, 0]) \
            + np.linalg.solve(frame, np.array([sway, bob - drop, 0.0]))
        turn(turns, places, pelvis, times(rolled(yaw, Y), rolled(roll, Z)))
        # The chest goes against the hips, and dips just after them.
        heave = amount * kind.get("heave", 0.0) * math.cos(4 * math.pi * (t - duty / 2 - 0.08))
        for bone in kind["spine"]:
            turn(turns, places, model.joint(bone), times(
                rolled((-1.5 * yaw + 10.0 * lead(0.2)) / len(kind["spine"]), Y),
                times(rolled(-1.4 * roll / len(kind["spine"]), Z), rolled(heave / len(kind["spine"]), X))))
        # The neck takes out what the body does, so that the eyes stay level.
        neck = [model.joint(bone) for bone in kind["neck"]]
        reach = np.linalg.norm(where[model.joint(kind["head"])] - where[neck[0]])
        nod = math.degrees(bob / reach)
        # And it works against the body with each step, so that it bends.
        work = -amount * kind.get("work", 0.0) * math.cos(4 * math.pi * (t - duty / 2 - 0.14))
        for bone in neck:
            turn(turns, places, bone, times(
                rolled((0.5 * yaw + 22.0 * lead(0.1)) / len(neck), Y),
                rolled((0.7 * nod + work - heave) / len(neck), X)))
        turn(turns, places, model.joint(kind["head"]),
             times(rolled(12.0 * lead(0.0), Y), rolled(0.3 * nod - 0.7 * work, X)))
        if "jaw" in kind:
            # It stands with its mouth open, and walks with it closed.
            turn(turns, places, model.joint(kind["jaw"][0]), rolled(kind["jaw"][1], X))
        # The tail swings against the hips, each joint a little later. Turning,
        # it stays behind and swings out last.
        for k, bone in enumerate(kind["tail"]):
            lag = kind.get("lag", 0.035) * k
            behind = -34.0 * lead(0.3 + lag / 2) / len(kind["tail"])
            turn(turns, places, model.joint(bone), times(
                rolled(amount * 0.26 * kind["yaw"] * math.cos(2 * math.pi * (t - lag)) + behind, Y),
                rolled(amount * kind.get("wave", 0.55) * math.cos(4 * math.pi * (t - duty / 2 - lag)), X)))
        for side, phase in zip(kind["sides"], (0.5, 0.0)):
            for bone in kind["arms"]:
                turn(turns, places, model.joint(bone + side),
                     rolled(amount * 5 * math.cos(2 * math.pi * (t + phase)), X))

        short, soles = 0.0, []
        for one_leg, (ahead, up, heel, curl, swivel) in zip(legs, feet):
            hip, knee, ankle, ball = (one_leg[k] for k in ("hip", "knee", "ankle", "ball"))
            around = rolled(swivel, Y)
            lean = times(around, rolled(heel, X))
            toe_goal = middle + spin(around, where[ball] - middle) + [0.0, up, ahead]
            goal = toe_goal - spin(lean, where[ball] - where[ankle])
            short = max(short, bend(model, turns, places, hip, knee, ankle, goal, spin(around, one_leg["pole"])))
            set_world(turns, places, ankle, times(lean, stood[ankle]))
            for toe in one_leg["toes"]:
                set_world(turns, places, toe, times(times(around, rolled(curl, X)), stood[toe]))
            soles.append(model.pose(turns, places)[0][ball][:3, 3])
        return turns, places, short, soles

    def draw(name_, length, frames, at):
        """Draws a clip from `at(share)`, which gives what `posed` takes, and
        sinks the hips as far as the feet need to reach."""
        moments = [length * k / frames for k in range(frames + 1)]
        drop = 0.02 * leg
        for attempt in range(10):
            poses, short, soles = [], 0.0, []
            for k in range(frames + 1):
                t, feet, amount, bend_to = at(k / frames)
                turns, places, missed, now = posed(t, feet, drop * amount, amount, bend_to)
                short = max(short, missed)
                poses.append((turns, places))
                soles.append(now)
            if short < 0.002 * leg:
                break
            drop += 1.2 * short + 0.002 * leg
        model.add(name_, moments, poses)
        return moments, soles, short, drop

    def stepping(t, phase):
        """Where a foot is in its round: whether down, and how far through."""
        part = (t + phase) % 1.0
        return (True, part / duty) if part < duty else (False, (part - duty) / (1 - duty))

    # The heel settles, and comes up late to push off.
    heel_down = [(0, -6), (0.15, 0), (0.55, 0), (1.0, 38)]
    heel_up = [(0, 38), (0.3, 50), (0.8, -12), (1.0, -6)]
    curled = [(0, 0), (0.3, 38), (0.6, 20), (0.85, -10), (1.0, 0)]
    ease = lambda u: u * u * (3 - 2 * u)

    def walking(t, phase):
        down, u = stepping(t, phase)
        if down:
            return half - 2 * half * u, 0.0, along(u, heel_down), 0.0, 0.0
        return (-half + 2 * half * ease(u), height * math.sin(math.pi * u) ** 1.2,
                along(u, heel_up), along(u, curled), 0.0)

    moments, soles, short, drop = draw(
        "walk", seconds, 48, lambda k: (k % 1.0, [walking(k % 1.0, l["phase"]) for l in legs], 1.0, 0.0))
    frames = len(moments) - 1
    worst = 0.0
    for i, one_leg in enumerate(legs):
        for k in range(frames):
            first = (moments[k] / seconds + one_leg["phase"]) % 1.0
            if first + 1.0 / frames < duty:
                wrong = np.linalg.norm(soles[k + 1][i] - soles[k][i] - [0.0, 0.0, -cycle / frames])
                worst = max(worst, wrong / (cycle / frames))
    print(f"{name:22} stride {kind['stride']:.3f}  round {seconds:.2f}s  speed {speed:.3f} a second in the model  "
          f"drop {drop / leg:.1%}  short {short / leg:.1%}  stray {worst:.0%}  "
          f"left foot down 0 to {duty:.2f}, right 0.50 to {(0.5 + duty) % 1:.2f}")

    if "turns" in kind:
        angle, length = kind["turns"]
        for name_, side in (("turn_left", 1.0), ("turn_right", -1.0)):
            def turning(k, side=side):
                t = k % 1.0
                feet = []
                for one_leg in legs:
                    down, u = stepping(t, one_leg["phase"])
                    reach = side * angle * duty / 2
                    if down:
                        # Planted: it falls behind as the body comes round.
                        feet.append((0.0, 0.0, 0.0, 0.0, reach - 2 * reach * u))
                    else:
                        feet.append((0.0, 0.8 * height * math.sin(math.pi * u) ** 1.2,
                                     along(u, [(0, 0), (0.3, 30), (0.8, -8), (1.0, 0)]),
                                     along(u, curled) * 0.7, -reach + 2 * reach * ease(u)))
                return t, feet, 0.8, side
            _, _, short, _ = draw(name_, length, 48, turning)
            print(f"{name:22} {name_}: {angle} degrees a round of {length:.2f}s ({angle / length:.0f} a second), "
                  f"short {short / leg:.1%}")

        # Off from standing: the right foot stays, the left one steps out, and
        # the body gathers speed until the walk's first moment.
        ahead_first = walking(0.0, legs[1]["phase"])[0]
        length = 2 * -ahead_first / speed

        def starting(k):
            gone = speed * length * k * k / 2
            left = (half * ease(k), height * math.sin(math.pi * k) ** 1.2 * 0.8,
                    along(k, [(0, 0), (0.3, 35), (0.75, -12), (1.0, -6)]), along(k, curled), 0.0)
            right = (-gone, 0.0, along(k, [(0, 0), (0.6, 0), (1.0, walking(0.0, legs[1]["phase"])[2])]), 0.0, 0.0)
            return 0.0, [left, right], ease(k), 0.0

        draw("start", length, 24, starting)
        print(f"{name:22} start: {length:.2f}s, speed rising evenly from 0 to the walk's; ends at its moment 0")

        # And to a stand from the walk's first moment: the left foot stays, the
        # right one is brought up beside it, and the body loses speed.
        stop_length = 2 * half / speed

        def stopping(k):
            gone = speed * stop_length * (k - k * k / 2)
            u = min(k / 0.8, 1.0)
            back_ = ahead_first
            left = (half - gone, 0.0, along(k, [(0, -6), (0.15, 0), (1.0, 0)]), 0.0, 0.0)
            right = (back_ * (1 - ease(u)), height * math.sin(math.pi * u) ** 1.2 * 0.7,
                     along(u, [(0, walking(0.0, legs[1]["phase"])[2]), (0.3, 30), (0.8, -8), (1.0, 0)]),
                     along(u, curled) * 0.6, 0.0)
            return 0.0, [left, right], 1.0 - ease(k), 0.0

        draw("stop", stop_length, 32, stopping)
        print(f"{name:22} stop: {stop_length:.2f}s, speed falling evenly from the walk's to 0; begins at its moment 0")
    model.save()


# A four-legged walk as heavy animals walk it: left hind, left fore, right
# hind, right fore, with three feet down nearly all the time. Hips and shoulders
# rise, lean and turn each with their own legs, so the back is never stiff. The
# middle of the back bends with them (`flex`), the neck dips as a fore foot takes
# the weight (`work`) and swings (`swing`), and a wave runs down the tail, to the
# sides (`wag`) and up and down (`wave`), each joint `lag` of a round later.
QUAD = dict(duty=0.74, lift=0.17, bob=0.032, sway=0.06, roll=5.0, yaw=6.0,
            flex=4.0, work=5.0, swing=7.0, wag=3.8, wave=1.6, lag=0.08, push=32)
QUADRUPEDS = {
    "triceratops": dict(
        QUAD, seconds=2.4, stride=0.133, pelvis="pelvis", waist="spine", chest="chest", neck=["neck"],
        head="head", tail=[f"tail{i}" for i in range(1, 6)],
        legs=[("thigh.L", "shin.L", "foot.L", 0.0), ("upperarm.L", "forearm.L", "hand.L", 0.25),
              ("thigh.R", "shin.R", "foot.R", 0.5), ("upperarm.R", "forearm.R", "hand.R", 0.75)]),
    "argentinosaurus": dict(
        QUAD, seconds=4.0, stride=0.092, lift=0.16, bob=0.022, sway=0.05, roll=4.0, yaw=4.5,
        flex=3.0, work=6.0, swing=9.0, wag=2.4, wave=0.9, lag=0.06, pelvis="Bone", waist="Bone.001", chest="Bone.002",
        neck=[f"Bone.{i:03}" for i in range(3, 11)], head="Bone.011",
        tail=["Bone.012"] + [f"Bone.{i:03}" for i in range(14, 22)],
        legs=[("Bone.l.004", "Bone.l.005", "Bone.l.006", 0.0), ("Bone.l", "Bone.l.001", "Bone.l.002", 0.25),
              ("Bone.r.004", "Bone.r.005", "Bone.r.006", 0.5), ("Bone.r", "Bone.r.001", "Bone.r.002", 0.75)]),
}
# The young have their parents' bones. They step quicker, so they keep up.
for grown, seconds in (("triceratops", 1.1), ("argentinosaurus", 1.7)):
    QUADRUPEDS[grown + "_baby"] = dict(QUADRUPEDS[grown], seconds=seconds)


def quadruped(name, kind):
    model = Model(ASSETS / (name + ".glb"), "idle")
    model.forget(["walk"])
    stand, stood = model.pose({})
    where = {i: stand[i][:3, 3].copy() for i in stand}
    points = model.skin({})
    # As the engine measures it: standing, not as the mesh was bound.
    long = np.ptp(model.skin({})[:, 2])
    duty, seconds = kind["duty"], kind["seconds"]
    pelvis, waist, chest = (model.joint(kind[part]) for part in ("pelvis", "waist", "chest"))
    legs = []
    for upper, lower, foot, phase in kind["legs"]:
        hip, knee, ankle = (model.joint(part) for part in (upper, lower, foot))
        # What it stands on: the front of the lowest of what the foot moves.
        under = {ankle}
        for i in model.order:
            if model.parent.get(i) in under:
                under.add(i)
        mine = points[np.isin(model.most, [model.joints.index(i) for i in under if i in model.joints])]
        sole = mine[mine[:, 1] < mine[:, 1].min() + 0.12 * np.ptp(mine[:, 1])]
        toe = np.array([where[ankle][0], sole[:, 1].min(), np.percentile(sole[:, 2], 85)])
        line = (where[ankle] - where[hip]) / np.linalg.norm(where[ankle] - where[hip])
        pole = (where[knee] - where[hip]) - line * ((where[knee] - where[hip]) @ line)
        size = np.linalg.norm(where[knee] - where[hip]) + np.linalg.norm(where[ankle] - where[knee])
        if np.linalg.norm(pole) < 0.02 * size:
            pole = np.array([0.0, 0.0, 1.0 if where[hip][2] < 0 else -1.0])
        legs.append(dict(hip=hip, knee=knee, ankle=ankle, phase=phase, toe=toe, size=size,
                         pole=pole / np.linalg.norm(pole)))
    leg = min(one_leg["size"] for one_leg in legs)
    cycle = kind["stride"] * long
    half = cycle * duty / 2
    height = kind["lift"] * leg
    frames = 64
    moments = [seconds * k / frames for k in range(frames + 1)]

    def turn(turns, places, node, quat):
        _, turned = model.pose(turns, places)
        above = model.parent.get(node)
        over = turned[above] if above is not None else np.array([0.0, 0.0, 0.0, 1.0])
        own = turns.get(node, model.part(node, "rotation", [0, 0, 0, 1]))
        turns[node] = times(times(back(over), quat), times(over, own))

    drop = 0.02 * leg
    for attempt in range(10):
        poses, short, soles = [], 0.0, []
        for moment_ in moments:
            t = (moment_ / seconds) % 1.0
            turns, places = {}, {}

            def body(late):
                """Bob, lean and turn of the end whose left foot lands at `late`."""
                over = math.cos(2 * math.pi * (t - late - duty / 2))
                return (kind["bob"] * leg * math.cos(4 * math.pi * (t - late - duty / 2)), over,
                        -kind["yaw"] * math.cos(2 * math.pi * (t - late)), kind["roll"] * over)

            bob, over, yaw, roll = body(0.0)
            front_bob, _, front_yaw, front_roll = body(0.25)
            above = model.parent.get(pelvis)
            frame = np.identity(3) if above is None else stand[above][:3, :3]
            places[pelvis] = model.part(pelvis, "translation", [0, 0, 0]) \
                + np.linalg.solve(frame, np.array([kind["sway"] * leg * over, bob - drop, 0.0]))
            turn(turns, places, pelvis, times(rolled(yaw, Y), rolled(roll, Z)))
            # The shoulders do their own, and ride up and down on the waist.
            apart = where[chest][2] - where[pelvis][2]
            pitch = -math.degrees((front_bob - bob) / apart)
            # The back bends to the side as the hind legs pass under it.
            flex = kind["flex"] * math.sin(2 * math.pi * (t - duty / 2))
            turn(turns, places, waist, times(rolled(flex, Y), rolled(pitch, X)))
            turn(turns, places, chest, times(rolled(front_yaw - yaw - flex, Y), rolled(front_roll - roll, Z)))
            # A fore foot lands at 0.25 and 0.75: the head goes on down after it.
            neck = [model.joint(bone) for bone in kind["neck"]]
            for j, bone in enumerate(neck):
                late = 0.35 + 0.1 * j / len(neck)
                dip = kind["work"] * math.cos(4 * math.pi * (t - late))
                swing = kind["swing"] * math.cos(2 * math.pi * (t - late))
                turn(turns, places, bone, times(
                    rolled((-0.8 * front_yaw + swing) / len(neck), Y),
                    times(rolled(-front_roll / len(neck), Z), rolled((dip - 0.6 * pitch) / len(neck), X))))
            # The head gives back a part of it, so the eyes don't go all the way.
            turn(turns, places, model.joint(kind["head"]), times(
                rolled(-0.6 * kind["swing"] * math.cos(2 * math.pi * (t - 0.45)), Y),
                rolled(-0.4 * pitch - 0.5 * kind["work"] * math.cos(4 * math.pi * (t - 0.45)), X)))
            for k, bone in enumerate(kind["tail"]):
                lag = kind["lag"] * k
                turn(turns, places, model.joint(bone), times(
                    rolled(kind["wag"] * math.cos(2 * math.pi * (t - lag)), Y),
                    rolled(kind["wave"] * math.cos(4 * math.pi * (t - duty / 2 - lag)), X)))

            now = []
            for one_leg in legs:
                part = (t - one_leg["phase"]) % 1.0
                hip, knee, ankle = (one_leg[k] for k in ("hip", "knee", "ankle"))
                if part < duty:
                    u = part / duty
                    ahead, up = half - 2 * half * u, 0.0
                    heel = along(u, [(0, -3), (0.12, 0), (0.7, 0), (1.0, kind["push"])])
                else:
                    u = (part - duty) / (1 - duty)
                    ahead = -half + 2 * half * u * u * (3 - 2 * u)
                    up = height * math.sin(math.pi * u) ** 1.2
                    heel = along(u, [(0, kind["push"]), (0.35, kind["push"] + 10), (0.8, -8), (1.0, -3)])
                lean = rolled(heel, X)
                goal = one_leg["toe"] + [0.0, up, ahead] - spin(lean, one_leg["toe"] - where[ankle])
                short = max(short, bend(model, turns, places, hip, knee, ankle, goal, one_leg["pole"]))
                _, turned = model.pose(turns, places)
                turns[ankle] = times(back(turned[model.parent[ankle]]), times(lean, stood[ankle]))
                at = model.pose(turns, places)[0][ankle][:3, 3]
                now.append(at + spin(lean, one_leg["toe"] - where[ankle]))
            poses.append((turns, places))
            soles.append(now)
        if short < 0.002 * leg:
            break
        drop += 1.2 * short + 0.002 * leg

    worst = 0.0
    for i, one_leg in enumerate(legs):
        for k in range(frames):
            first = (moments[k] / seconds - one_leg["phase"]) % 1.0
            if first + 1.0 / frames < duty:
                wrong = np.linalg.norm(soles[k + 1][i] - soles[k][i] - [0.0, 0.0, -cycle / frames])
                worst = max(worst, wrong / (cycle / frames))
    model.add("walk", moments, poses)
    model.save()
    down = ", ".join(f"{upper} {phase:.2f} to {(phase + duty) % 1:.2f}" for upper, _, _, phase in kind["legs"])
    print(f"{name:22} stride {kind['stride']:.3f}  round {seconds:.2f}s  speed {cycle / seconds:.3f} a second in "
          f"the model  drop {drop / leg:.1%}  short {short / leg:.1%}  stray {worst:.0%}  down: {down}")


if __name__ == "__main__":
    for name in sys.argv[1:] or [*THEROPODS, *QUADRUPEDS]:
        if name in QUADRUPEDS:
            quadruped(name, QUADRUPEDS[name])
        elif name in THEROPODS:
            theropod(name, THEROPODS[name])
        else:
            redraw(name, WALKERS[name])
