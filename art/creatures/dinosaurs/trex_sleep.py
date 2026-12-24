"""Adds the T. rex's lying down: "lie" (it settles from standing), "sleep"
(head on the ground, breathing), "look" (still lying, it lifts its head and
looks to both sides) and "rise" (it gets up again).

    python art/creatures/dinosaurs/trex_sleep.py

Changes engine/assets/dino/trex.glb in place; running it again redraws them.
The lying pose is found by trying: how far the hips sink and each joint tips,
so that belly, feet, chin and tail rest on the ground and nothing goes under."""

import math
from pathlib import Path

import numpy as np

from glb_clips import Model

FILE = Path(__file__).resolve().parents[3] / "engine/assets/dino/trex.glb"

# What is looked for, and the most each may be, in degrees (the hips: units).
MOST = {"hips": 0.17, "thigh": 95, "shin": 110, "foot": 100, "back": 14, "neck": 75, "head": 50,
        "tail": 40, "end": 40}


def tips(model, pose, look=0.0, turn=0.0, breath=0.0):
    """Each joint's (forward, sideways) tip for the lying `pose`. `look` lifts
    the head from the ground, from 0 to 1, and `turn` swings it to a side."""
    out = {}

    def spread(names, angle, side=0.0):
        for name in names:
            out[model.joint(name)] = (math.radians(angle / len(names)), math.radians(side / len(names)))

    for side in "LR":
        spread([f"DEF-thigh.{side}"], pose["thigh"])
        spread([f"DEF-shin.{side}"], pose["shin"])
        spread([f"DEF-metatarsus.{side}"], pose["foot"])
    spread(["DEF-spine.01", "DEF-spine.02", "DEF-spine.03"], pose["back"] + breath)
    spread(["DEF-neck.01", "DEF-neck.02", "DEF-neck.03", "DEF-neck.04"],
           pose["neck"] * (1 - look) - 32 * look, turn * 0.7)
    spread(["DEF-head"], pose["head"] * (1 - look) + 10 * look, turn * 0.3)
    # Lying down it shuts its mouth, which stands open.
    spread(["DEF-jaw"], -20 * min(pose["hips"] / 0.08, 1.0))
    spread(["DEF-tail.01", "DEF-tail.02", "DEF-tail.03"], pose["tail"])
    spread(["DEF-tail.05", "DEF-tail.06", "DEF-tail.07", "DEF-tail.08"], pose["end"])
    return out


def posed(model, pose, part=1.0, **more):
    """Turns and places for a share of the way from standing to lying."""
    pelvis = model.joint("DEF-pelvis")
    at = model.part(pelvis, "translation", [0, 0, 0])
    share = {name: value * part for name, value in pose.items()}
    turns = model.tipped(tips(model, share, **more))
    return turns, {pelvis: at - np.array([0, share["hips"], 0])}


def fault(model, pose, groups):
    points = model.skin(*posed(model, pose))
    height = points[:, 1]
    low = lambda name: height[groups[name]].min()
    wrong = sum((low(name) - rest) ** 2 * weight for name, rest, weight in (
        ("belly", 0.004, 5.0), ("feet", 0.0, 8.0), ("chin", 0.004, 4.0), ("tip", 0.004, 1.5)))
    # Nothing goes into the ground.
    under = np.minimum(height + 0.002, 0.0)
    wrong += (under**2).sum() * 2.0 + under.min() ** 2 * 20.0
    # The feet stay about where they were, a little ahead of the hips.
    standing = groups["standing"]
    wrong += (points[groups["feet"], 2].mean() - standing - 0.02) ** 2 * 0.4
    return wrong


def find(model):
    groups = {
        "belly": model.of("DEF-pelvis", "DEF-spine"),
        "feet": model.of("DEF-metatarsus", "DEF-toe", "DEF-f_", "DEF-foot"),
        "chin": model.of("DEF-head", "DEF-jaw"),
        "tip": model.of("DEF-tail"),
    }
    groups["standing"] = model.skin({})[groups["feet"], 2].mean()
    assert all(groups[name].any() for name in ("belly", "feet", "chin", "tip")), "a part has no points"
    random = np.random.default_rng(5)
    best, least = None, math.inf
    # A few starts, then one joint at a time in ever smaller steps.
    for start in range(4):
        pose = {name: 0.0 for name in MOST}
        if start:
            pose = {name: float(random.uniform(-most, most)) * 0.6 for name, most in MOST.items()}
        pose["hips"] = 0.12
        own, step = fault(model, pose, groups), 0.3
        while step > 0.01:
            better = False
            for name, most in MOST.items():
                for way in (step, -step):
                    tried = dict(pose)
                    tried[name] = float(np.clip(tried[name] + way * most, 0 if name == "hips" else -most, most))
                    score = fault(model, tried, groups)
                    if score < own:
                        pose, own, better = tried, score, True
                        break
            if not better:
                step *= 0.6
        if own < least:
            best, least = pose, own
    points = model.skin(*posed(model, best))
    print("lying:", {name: round(value, 3) for name, value in best.items()})
    print("lowest:", {name: round(float(points[groups[name], 1].min()), 3)
                      for name in ("belly", "feet", "chin", "tip")}, "whole", round(float(points[:, 1].min()), 3))
    return best


def smooth(part):
    part = min(max(part, 0.0), 1.0)
    return part * part * (3 - 2 * part)


def clip(model, name, seconds, frames, pose_at):
    moments = [seconds * i / (frames - 1) for i in range(frames)]
    model.add(name, moments, [pose_at(moment / seconds) for moment in moments])


def main():
    model = Model(FILE, "idle")
    model.forget(["lie", "sleep", "look", "rise"])
    pose = find(model)
    clip(model, "lie", 2.6, 27, lambda t: posed(model, pose, smooth(t)))
    clip(model, "rise", 2.2, 23, lambda t: posed(model, pose, 1 - smooth(t)))
    clip(model, "sleep", 6.0, 25, lambda t: posed(model, pose, breath=1.6 * math.sin(t * 2 * math.pi)))

    def looking(t):
        up = smooth(min(t / 0.2, (1 - t) / 0.25))
        side = math.sin(min(max((t - 0.2) / 0.55, 0.0), 1.0) * 2 * math.pi) * 45
        return posed(model, pose, look=up, turn=side * up)

    clip(model, "look", 4.0, 41, looking)
    model.save()


if __name__ == "__main__":
    main()
