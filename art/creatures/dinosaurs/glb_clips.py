"""Reads a skinned GLB and draws new clips into it: poses are made by tipping
joints forward or back, and the mesh is posed here to see where it ends up."""

import json
import math
import struct
from pathlib import Path

import numpy as np

SIZES = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}
TYPES = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}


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


def about(axis, angle):
    turn = np.zeros(4)
    turn[axis] = math.sin(angle / 2)
    turn[3] = math.cos(angle / 2)
    return turn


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
    """A GLB with one skinned mesh. `stand` is the clip whose first moment is
    the pose that new ones start from."""

    def __init__(self, file, stand):
        self.file = Path(file)
        data = self.file.read_bytes()
        size = struct.unpack_from("<I", data, 12)[0]
        self.doc = json.loads(data[20 : 20 + size])
        self.blob = bytearray(data[20 + size + 8 :])
        self.nodes = self.doc["nodes"]
        self.parent = {c: i for i, node in enumerate(self.nodes) for c in node.get("children", [])}
        clip = next(a for a in self.doc["animations"] if a["name"] == stand)
        self.stand = {}
        for channel in clip["channels"]:
            target, sampler = channel["target"], clip["samplers"][channel["sampler"]]
            self.stand[target["node"], target["path"]] = self.read(sampler["output"])[0].astype(float)
        self.order = sorted(range(len(self.nodes)), key=self.depth)

        skin = self.doc["skins"][0]
        self.joints = skin["joints"]
        self.bind = self.read(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        points, which, weights = [], [], []
        for mesh in self.doc["meshes"]:
            for part in mesh["primitives"]:
                attributes = part["attributes"]
                points.append(self.read(attributes["POSITION"]))
                which.append(self.read(attributes["JOINTS_0"]).astype(int))
                weight = self.read(attributes["WEIGHTS_0"]).astype(float)
                weights.append(weight / weight.sum(axis=1, keepdims=True))
        self.points = np.concatenate(points).astype(float)
        self.which, self.weights = np.concatenate(which), np.concatenate(weights)
        # The joint that moves each point the most.
        self.most = self.which[np.arange(len(self.points)), self.weights.argmax(axis=1)]

    def depth(self, node):
        return 0 if node not in self.parent else 1 + self.depth(self.parent[node])

    def read(self, i):
        accessor = self.doc["accessors"][i]
        view = self.doc["bufferViews"][accessor["bufferView"]]
        kind, parts = TYPES[accessor["componentType"]], SIZES[accessor["type"]]
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        wide = parts * kind().itemsize
        step = view.get("byteStride", wide)
        rows = [np.frombuffer(bytes(self.blob[start + n * step : start + n * step + wide]), kind)
                for n in range(accessor["count"])]
        values = np.array(rows)
        if accessor.get("normalized"):
            values = values / np.iinfo(kind).max
        return values

    def joint(self, name):
        """The node whose name, without the number at its end, is `name`."""
        found = [i for i, node in enumerate(self.nodes) if node.get("name", "").rsplit("_", 1)[0] == name]
        assert len(found) == 1, (name, found)
        return found[0]

    def part(self, node, path, default):
        found = self.stand.get((node, path))
        return np.array(found if found is not None else self.nodes[node].get(path, default), float)

    def pose(self, turns, places={}):
        """Where every node is, and how it is turned, with the rotations in
        `turns` and the translations in `places` instead of the standing ones."""
        at, turned = {}, {}
        for i in self.order:
            own = turns.get(i)
            if own is None:
                own = self.part(i, "rotation", [0, 0, 0, 1])
            place = places.get(i)
            if place is None:
                place = self.part(i, "translation", [0, 0, 0])
            local = matrix(place, own, self.part(i, "scale", [1, 1, 1]))
            up = self.parent.get(i)
            at[i] = local if up is None else at[up] @ local
            turned[i] = own if up is None else times(turned[up], own)
        return at, turned

    def tipped(self, tips, places={}):
        """Rotations that tip each node in `tips` by (forward, sideways)
        angles, measured in the world and carried on to what hangs from it."""
        turns, above = {}, {}
        for i in self.order:
            up = self.parent.get(i)
            over = above.get(up, np.array([0.0, 0.0, 0.0, 1.0]))
            own = self.part(i, "rotation", [0, 0, 0, 1])
            if i in tips:
                forward, side = tips[i]
                tip = times(about(1, side), about(0, forward))
                back = over * np.array([-1, -1, -1, 1])
                own = times(times(times(back, tip), over), own)
                turns[i] = own
            above[i] = times(over, own)
        return turns

    def skin(self, turns, places={}):
        """Where every point of the mesh is in that pose."""
        at, _ = self.pose(turns, places)
        moves = np.array([at[j] @ self.bind[k] for k, j in enumerate(self.joints)])
        whole = np.c_[self.points, np.ones(len(self.points))]
        out = np.zeros((len(whole), 4))
        for c in range(4):
            out += self.weights[:, c : c + 1] * np.einsum("nij,nj->ni", moves[self.which[:, c]], whole)
        return out[:, :3]

    def of(self, *names):
        """Which points are moved mostly by joints whose names start so."""
        wanted = [k for k, j in enumerate(self.joints)
                  if self.nodes[j].get("name", "").startswith(names)]
        return np.isin(self.most, wanted)

    def forget(self, names):
        """Takes out the clips called `names`, and their data if nothing else
        came after it."""
        self.doc["animations"] = [a for a in self.doc["animations"] if a["name"] not in names]
        used = set()
        for mesh in self.doc["meshes"]:
            for part in mesh["primitives"]:
                used.update(part["attributes"].values())
                used.add(part.get("indices"))
        used.update(skin.get("inverseBindMatrices") for skin in self.doc["skins"])
        for animation in self.doc["animations"]:
            for sampler in animation["samplers"]:
                used.update([sampler["input"], sampler["output"]])
        accessors, views = self.doc["accessors"], self.doc["bufferViews"]
        images = {image.get("bufferView") for image in self.doc.get("images", [])}
        while len(accessors) - 1 not in used and accessors[-1]["bufferView"] == len(views) - 1:
            if len(views) - 1 in images:
                break
            accessors.pop()
            del self.blob[views.pop().get("byteOffset", 0) :]

    def write(self, values, kind):
        values = np.asarray(values, np.float32)
        self.blob += b"\0" * (-len(self.blob) % 4)
        view = {"buffer": 0, "byteOffset": len(self.blob), "byteLength": values.nbytes}
        self.blob += values.tobytes()
        self.doc["bufferViews"].append(view)
        accessor = {"bufferView": len(self.doc["bufferViews"]) - 1, "componentType": 5126,
                    "count": len(values), "type": kind}
        if kind == "SCALAR":
            accessor["min"], accessor["max"] = [float(values.min())], [float(values.max())]
        self.doc["accessors"].append(accessor)
        return len(self.doc["accessors"]) - 1

    def add(self, name, moments, poses):
        """A clip with a pose, as (turns, places), at each of `moments` seconds.
        What no pose moves stays as it stands."""
        turned = sorted({i for turns, _ in poses for i in turns})
        placed = sorted({i for _, places in poses for i in places})
        animation = {"name": name, "samplers": [], "channels": []}

        def channel(node, path, at, values):
            kind = "VEC4" if path == "rotation" else "VEC3"
            animation["samplers"].append({"input": at, "output": self.write(values, kind)})
            animation["channels"].append(
                {"sampler": len(animation["samplers"]) - 1, "target": {"node": node, "path": path}})

        all_of = self.write(moments, "SCALAR")
        ends = self.write([0, moments[-1]], "SCALAR")
        moving = {(i, "rotation") for i in turned} | {(i, "translation") for i in placed}
        for (node, path), value in self.stand.items():
            if (node, path) not in moving:
                channel(node, path, ends, [value, value])
        for i in turned:
            channel(i, "rotation", all_of,
                    [turns.get(i, self.part(i, "rotation", [0, 0, 0, 1])) for turns, _ in poses])
        for i in placed:
            channel(i, "translation", all_of,
                    [places.get(i, self.part(i, "translation", [0, 0, 0])) for _, places in poses])
        self.doc["animations"].append(animation)

    def save(self):
        self.doc["buffers"][0]["byteLength"] = len(self.blob)
        text = json.dumps(self.doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        blob = bytes(self.blob) + b"\0" * (-len(self.blob) % 4)
        head = struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob))
        body = struct.pack("<I4s", len(text), b"JSON") + text
        body += struct.pack("<I4s", len(blob), b"BIN\0") + blob
        self.file.write_bytes(head + body)
