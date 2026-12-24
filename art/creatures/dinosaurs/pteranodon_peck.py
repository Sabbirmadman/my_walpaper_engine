"""Adds the clip "peck" to the Pteranodon: standing on all fours as it walks,
it brings its beak down to the ground in two bites and lifts its head again.
The other clips that lower the head are drawn for the air.

    python art/creatures/dinosaurs/pteranodon_peck.py

Changes engine/assets/dino/pteranodon.glb in place; running it again redraws
the clip."""

import json
import math
import struct
from pathlib import Path

import numpy as np

FILE = Path(__file__).resolve().parents[3] / "engine/assets/dino/pteranodon.glb"
# The joints that bend, and each one's share of the way down.
BEND = {
    "spine_dorsal_01": 0.07,
    "notarium": 0.08,
    "neck_C8_C9": 0.2,
    "neck_C7": 0.17,
    "neck_C6": 0.14,
    "neck_C5": 0.11,
    "neck_C4": 0.08,
    "neck_C3": 0.07,
    "skull": 0.08,
}
SECONDS = 3.0
FRAMES = 37
SIZES = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}
TYPES = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}


def load():
    data = FILE.read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + size])
    return doc, bytearray(data[20 + size + 8 :])


def save(doc, blob):
    doc["buffers"][0]["byteLength"] = len(blob)
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    blob += b"\0" * (-len(blob) % 4)
    head = struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob))
    body = struct.pack("<I4s", len(text), b"JSON") + text
    body += struct.pack("<I4s", len(blob), b"BIN\0") + bytes(blob)
    FILE.write_bytes(head + body)


def read(doc, blob, i):
    accessor = doc["accessors"][i]
    view = doc["bufferViews"][accessor["bufferView"]]
    kind, parts = TYPES[accessor["componentType"]], SIZES[accessor["type"]]
    start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
    step = view.get("byteStride", parts * kind().itemsize)
    rows = [np.frombuffer(bytes(blob[start + n * step : start + n * step + parts * kind().itemsize]), kind)
            for n in range(accessor["count"])]
    return np.array(rows)


def write(doc, blob, values, kind):
    values = np.asarray(values, np.float32)
    blob += b"\0" * (-len(blob) % 4)
    view = {"buffer": 0, "byteOffset": len(blob), "byteLength": values.nbytes}
    blob += values.tobytes()
    doc["bufferViews"].append(view)
    accessor = {"bufferView": len(doc["bufferViews"]) - 1, "componentType": 5126,
                "count": len(values), "type": kind}
    if kind == "SCALAR":
        accessor["min"], accessor["max"] = [float(values.min())], [float(values.max())]
    doc["accessors"].append(accessor)
    return len(doc["accessors"]) - 1


def times(a, b):
    """Turns `b`, then `a`; each as x, y, z, w."""
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return np.array([
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ])


def matrix(place, turn, size):
    x, y, z, w = turn
    out = np.identity(4)
    out[:3, :3] = np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]) * size
    out[:3, 3] = place
    return out


class Model:
    def __init__(self, doc, blob):
        self.doc, self.blob = doc, blob
        self.nodes = doc["nodes"]
        self.parent = {c: i for i, node in enumerate(self.nodes) for c in node.get("children", [])}
        walk = next(a for a in doc["animations"] if a["name"] == "walk")
        # The first moment of the walk is how it stands.
        self.stand = {}
        for channel in walk["channels"]:
            target, sampler = channel["target"], walk["samplers"][channel["sampler"]]
            self.stand[target["node"], target["path"]] = read(doc, blob, sampler["output"])[0]

    def part(self, node, path, default):
        found = self.stand.get((node, path))
        return np.array(found if found is not None else self.nodes[node].get(path, default), float)

    def turn(self, node):
        return self.part(node, "rotation", [0, 0, 0, 1])

    def world(self, node, turns):
        at = np.identity(4)
        turn = np.array([0.0, 0.0, 0.0, 1.0])
        chain = [node]
        while chain[-1] in self.parent:
            chain.append(self.parent[chain[-1]])
        for i in reversed(chain):
            own = turns.get(i, self.turn(i))
            at = at @ matrix(self.part(i, "translation", [0, 0, 0]), own, self.part(i, "scale", [1, 1, 1]))
            turn = times(turn, own)
        return at, turn

    def bent(self, joints, angle):
        """Each bending joint tipped forward by its share of `angle`, about the
        axis from side to side."""
        turns = {}
        for i, share in joints:
            over = turns.get(self.parent[i], self.turn(self.parent[i]))
            _, above = self.world(self.parent[i], turns) if over is not None else (None, None)
            tip = np.array([math.sin(angle * share / 2), 0, 0, math.cos(angle * share / 2)])
            back = above * np.array([-1, -1, -1, 1])
            turns[i] = times(times(times(back, tip), above), self.turn(i))
        return turns

    def head(self, joints, turns):
        """The lowest point of the head."""
        skin = self.doc["skins"][0]
        bind = read(self.doc, self.blob, skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        attributes = self.doc["meshes"][0]["primitives"][0]["attributes"]
        points = read(self.doc, self.blob, attributes["POSITION"])
        which = read(self.doc, self.blob, attributes["JOINTS_0"])
        weights = read(self.doc, self.blob, attributes["WEIGHTS_0"])
        skull = skin["joints"].index(joints[-1][0])
        mine = ((which == skull) * weights).sum(axis=1) > 0.5
        move = self.world(joints[-1][0], turns)[0] @ bind[skull]
        moved = points[mine] @ move[:3, :3].T + move[:3, 3]
        return moved[:, 1].min()


def main():
    doc, blob = load()
    model = Model(doc, blob)
    joints = []
    for name, share in BEND.items():
        found = [i for i, node in enumerate(model.nodes) if node.get("name", "").rsplit("_", 1)[0] == name]
        assert len(found) == 1, (name, found)
        joints.append((found[0], share))
    # The angle that brings the beak just to the ground, whichever way that is.
    low = {a: model.head(joints, model.bent(joints, math.radians(a))) for a in range(-200, 201, 5)}
    reaching = [a for a, y in low.items() if y < 0.012]
    best = min(reaching, key=abs) if reaching else min(low, key=low.get)
    print("standing", round(low[0], 3), "bent by", best, "degrees", round(low[best], 3))

    moments = [i / (FRAMES - 1) for i in range(FRAMES)]
    turns = {i: [] for i, _ in joints}
    for moment in moments:
        down = min(1.0, moment / 0.25, (1 - moment) / 0.25)
        down = down * down * (3 - 2 * down)
        # Two bites while the head is down.
        if 0.25 < moment < 0.75:
            down -= 0.16 * math.sin((moment - 0.25) * 4 * math.pi) ** 2
        bent = model.bent(joints, math.radians(best) * down)
        for i, _ in joints:
            turns[i].append(bent[i])

    doc["animations"] = [a for a in doc["animations"] if a["name"] != "peck"]
    animation = {"name": "peck", "samplers": [], "channels": []}

    def add(node, path, times_at, values, kind):
        animation["samplers"].append({"input": times_at, "output": write(doc, blob, values, kind)})
        animation["channels"].append(
            {"sampler": len(animation["samplers"]) - 1, "target": {"node": node, "path": path}})

    moving = write(doc, blob, [m * SECONDS for m in moments], "SCALAR")
    ends = write(doc, blob, [0, SECONDS], "SCALAR")
    for (node, path), value in model.stand.items():
        if path != "rotation" or node not in turns:
            add(node, path, ends, [value, value], "VEC3" if len(value) == 3 else "VEC4")
    for node, values in turns.items():
        add(node, "rotation", moving, values, "VEC4")
    doc["animations"].append(animation)
    save(doc, blob)


if __name__ == "__main__":
    main()
