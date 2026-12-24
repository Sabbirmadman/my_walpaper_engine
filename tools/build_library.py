"""Turns the downloaded scans into the engine's model library.

Each file in engine/assets/library holds parts named a, b, c... that stand on
the ground at a size that suits a tank. Each part comes three times: a is for
close up, a-1 has about a third of its triangles and a-2 a tenth, for further
away. Moss, of which there is most, has two more.

    blender --background --factory-startup --python tools/build_library.py -- [names] [--to folder]

The scans' pictures came without their see-through parts, so leaves that rely
on them would be drawn as solid cards with the picture's background. The
outlines are found again from the pictures themselves, see `outline_*`.
"""

import heapq
import json
import math
import os
import random
import shutil
import struct
import sys
import tempfile
import time
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

ASSETS = Path(__file__).resolve().parent.parent / "engine" / "assets"
OUT = ASSETS / "library"
LETTERS = "abcdefghijklmnop"
# Triangles of the simpler copies, as a share of the full one.
SHARES = (0.35, 0.10)
# Small plants keep this many, or they would fall apart.
FEWEST = 160


# Pieces


def load(name):
    """The scan's pieces, by name."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    file = next((ASSETS / "models" / name).glob("*.gltf"))
    bpy.ops.import_scene.gltf(filepath=str(file))
    pieces = {o.name: o for o in bpy.data.objects if o.type == "MESH"}
    for piece in pieces.values():
        turn = piece.matrix_world.to_3x3().to_4x4()
        piece.parent = None
        piece.data.transform(turn)
        piece.matrix_world = Matrix.Identity(4)
        # The engine would multiply the leaves' colour by these.
        while piece.data.color_attributes:
            piece.data.color_attributes.remove(piece.data.color_attributes[0])
    return dict(sorted(pieces.items()))


def box(piece):
    points = [v.co for v in piece.data.vertices]
    return Vector(map(min, zip(*points))), Vector(map(max, zip(*points)))


def weight(piece):
    return sum(len(p.vertices) - 2 for p in piece.data.polygons)


def copy_of(piece):
    copy = piece.copy()
    copy.data = piece.data.copy()
    bpy.context.scene.collection.objects.link(copy)
    return copy


def made(name, material, points, normals, uvs, faces, tones=None):
    """A new piece. All lists but the faces have one entry for each corner point.
    `tones` are what the picture's colours are multiplied by."""
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(p) for p in points], [], [tuple(f) for f in faces])
    corners = np.empty(len(mesh.loops), dtype=np.int32)
    mesh.loops.foreach_get("vertex_index", corners)
    mesh.uv_layers.new(name="UVMap").data.foreach_set("uv", np.asarray(uvs, dtype=np.float32)[corners].ravel())
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    mesh.normals_split_custom_set_from_vertices([tuple(n) for n in normals])
    if tones is not None:
        shown = np.ones((len(points), 4), dtype=np.float32)
        shown[:, :3] = np.clip(np.asarray(tones, dtype=np.float32), 0, 1)
        mesh.color_attributes.new("Color", "BYTE_COLOR", "POINT").data.foreach_set("color", shown.ravel())
    mesh.materials.append(material)
    piece = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(piece)
    return piece


def join(pieces):
    first = pieces[0]
    if len(pieces) > 1:
        with bpy.context.temp_override(object=first, active_object=first, selected_objects=pieces, selected_editable_objects=pieces):
            bpy.ops.object.join()
    return first


def ground(piece, sink):
    """Centres it, with `sink` of its height under the ground."""
    low, high = box(piece)
    middle = (low + high) / 2
    piece.data.transform(Matrix.Translation((-middle.x, -middle.y, -low.z - sink * (high.z - low.z))))


# Fewer triangles


def lighten(piece, triangles):
    now = weight(piece)
    if now <= triangles:
        return
    before = piece.data.copy()
    # Points that are double where the picture is cut would drift apart.
    work = bmesh.new()
    work.from_mesh(piece.data)
    bmesh.ops.remove_doubles(work, verts=work.verts, dist=1e-6)
    work.to_mesh(piece.data)
    work.free()
    now = weight(piece)
    change = piece.modifiers.new("lighten", "DECIMATE")
    change.ratio = triangles / now
    with bpy.context.temp_override(object=piece, active_object=piece, selected_objects=[piece]):
        bpy.ops.object.modifier_apply(modifier=change.name)
    keep_light(piece, before)
    bpy.data.meshes.remove(before)


def keep_light(piece, before):
    """Lets the lightened piece catch light just as it did before."""
    before.calc_loop_triangles()
    corners = [Vector(n.vector) for n in before.corner_normals]
    triangles = list(before.loop_triangles)
    points = [v.co.copy() for v in before.vertices]
    tree = BVHTree.FromPolygons(points, [tuple(t.vertices) for t in triangles])
    mesh = piece.data
    normals = [Vector((0, 0, 1))] * len(mesh.loops)
    for face in mesh.polygons:
        face.use_smooth = True
        for loop in face.loop_indices:
            at = mesh.vertices[mesh.loops[loop].vertex_index].co
            # A little inside the face, so that both sides of a seam keep their own.
            near, _, index, _ = tree.find_nearest(at.lerp(face.center, 0.05))
            if index is None:
                continue
            triangle = triangles[index]
            shares = weights_in([points[v] for v in triangle.vertices], near)
            normal = sum((corners[l] * s for l, s in zip(triangle.loops, shares)), Vector())
            if normal.length < 1e-6 or normal.dot(face.normal) < -0.3:
                normal = face.normal
            normals[loop] = normal.normalized()
    mesh.normals_split_custom_set(normals)


def weights_in(corners, at):
    a, b, c = corners
    u, v, w = b - a, c - a, at - a
    uu, uv, vv, wu, wv = u.dot(u), u.dot(v), v.dot(v), w.dot(u), w.dot(v)
    size = uu * vv - uv * uv
    if abs(size) < 1e-20:
        return (1 / 3, 1 / 3, 1 / 3)
    s, t = (vv * wu - uv * wv) / size, (uu * wv - uv * wu) / size
    return (1 - s - t, s, t)


def loose_parts(mesh):
    """The vertices and faces of each leaf, stem and flower."""
    root = list(range(len(mesh.vertices)))

    def find(i):
        while root[i] != i:
            root[i] = root[root[i]]
            i = root[i]
        return i

    # Points in the same place belong together even where the picture is cut.
    same = {}
    for v in mesh.vertices:
        root[v.index] = same.setdefault(tuple(round(c, 5) for c in v.co), v.index)
    for face in mesh.polygons:
        first = find(face.vertices[0])
        for other in face.vertices[1:]:
            root[find(other)] = first
    parts = {}
    for v in mesh.vertices:
        parts.setdefault(find(v.index), ([], []))[0].append(v.index)
    for face in mesh.polygons:
        parts[find(face.vertices[0])][1].append(face.index)
    return [part for part in parts.values() if part[1]]


def simpler(piece, share, least=7):
    """A copy with a share of the triangles. When there are too few for every
    leaf, some leaves go and the others grow to fill the gaps."""
    mesh = piece.data
    full = weight(piece)
    # Below a certain size it saves nothing more to leave things out.
    goal = max(int(full * share), min(int(full * SHARES[0]), FEWEST))
    leaves, stems = [], []
    for points, faces in loose_parts(mesh):
        at = [mesh.vertices[i].co for i in points]
        spread = max((max(axis) - min(axis) for axis in zip(*at)), default=0)
        area = sum(mesh.polygons[f].area for f in faces)
        (stems if area < 0.05 * spread * spread else leaves).append((area, points, faces))
    if len(leaves) + len(stems) == 1:
        copy = copy_of(piece)
        lighten(copy, goal)
        return copy

    def taken(parts):
        """A new piece with only these parts."""
        some = copy_of(piece)
        inside = {i for _, points, _ in parts for i in points}
        cut_away(some, set(range(len(mesh.vertices))) - inside)
        return some

    made_of = []
    pixels = shown_pixels(mesh)
    # Flat leaves and flowers with a drawn outline only need a few squares.
    cards, plain = Growth(), []
    for leaf in leaves:
        flat = card(mesh, leaf[2], pixels, len(leaf[2]) * share)
        if flat:
            cards.add(*flat)
        else:
            plain.append(leaf)
    if cards.faces:
        made_of.append(cards.piece("cards", mesh.materials[0]))
        goal = max(goal - weight(made_of[-1]), goal // 4)
        leaves = plain
    # Thin stems would crumple to nothing, so they become two crossed strips.
    thin = [stem for stem in stems if len(stem[2]) <= 60]
    if thin:
        growth = Growth()
        for area, points, _ in thin:
            growth.add(*strip(mesh, points, area, 2 if share > 0.2 else 1))
        made_of.append(growth.piece("strips", mesh.materials[0]))
        goal -= weight(made_of[-1])
    # Branches and flowers would lose out to the leaves, which are far larger.
    branches = [stem for stem in stems if len(stem[2]) > 60]
    if branches and (leaves or made_of):
        most = sum(len(stem[2]) for stem in branches) * SHARES[0]
        made_of.append(simple_branches(mesh, branches, min(most, max(goal * (0.45 if leaves else 1), 90))))
        goal -= weight(made_of[-1])
    elif branches:
        leaves = branches
    is_flower = blossoms(mesh, [faces for *_, faces in leaves], pixels)
    flowers = [leaf for leaf, yes in zip(leaves, is_flower) if yes]
    leaves = [leaf for leaf, yes in zip(leaves, is_flower) if not yes]
    if flowers:
        made_of.append(taken(flowers))
        lighten(made_of[-1], int(min(max(weight(made_of[-1]) * share, len(flowers) * 16), goal * 0.4)) if leaves else goal)
        goal -= weight(made_of[-1])
    keep = max(goal // least, 3)
    if leaves:
        rand = random.Random(7)
        # Large leaves matter most for the outline, but not only they stay.
        leaves = [leaf for _, leaf in sorted(((-leaf[0] * rand.uniform(0.5, 1.0), leaf) for leaf in leaves), key=lambda pair: pair[0])]
        some = taken(leaves[:keep])
        grow = min(math.sqrt(sum(leaf[0] for leaf in leaves) / sum(leaf[0] for leaf in leaves[:keep])), 1.5)
        if grow > 1.02:
            enlarge(some, grow, [mesh.vertices[i].co for _, points, _ in stems for i in points])
        lighten(some, max(goal, 12))
        made_of.append(some)
    return join(made_of)


def enlarge(piece, grow, stems):
    """Makes each leaf larger, from where it is held."""
    holds = KDTree(max(len(stems), 1))
    for i, at in enumerate(stems):
        holds.insert(at, i)
    holds.balance()
    points = piece.data.vertices
    for own, _ in loose_parts(piece.data):
        foot = min((points[i].co for i in own), key=lambda at: holds.find(at)[2] if stems else at.z).copy()
        for i in own:
            points[i].co = foot + (points[i].co - foot) * grow


def simple_branches(mesh, branches, triangles):
    """Three-sided twigs along the middle of the given ones. Merely lightened,
    twigs would tear and leave the leaves hanging in the air."""
    neighbours = {}
    spots, uvs = {}, {}
    for v in mesh.vertices:
        spots[v.index] = tuple(round(c, 5) for c in v.co)
    uv = mesh.uv_layers[0].data
    for _, _, faces in branches:
        for f in faces:
            loops = list(mesh.polygons[f].loop_indices)
            keys = [spots[mesh.loops[l].vertex_index] for l in loops]
            for i, key in enumerate(keys):
                uvs.setdefault(key, tuple(uv[loops[i]].uv))
                neighbours.setdefault(key, set()).update(keys[:i] + keys[i + 1 :])
    # How far along the twig each point is, from the lowest one.
    trees = []
    for _, points, _ in branches:
        start = min((spots[i] for i in points), key=lambda at: at[2])
        away, queue = {start: 0.0}, [(0.0, start)]
        while queue:
            far, at = heapq.heappop(queue)
            if far > away[at]:
                continue
            for other in neighbours[at]:
                way = far + math.dist(at, other)
                if way < away.get(other, math.inf):
                    away[other] = way
                    heapq.heappush(queue, (way, other))
        trees.append(away)
    longest = max(max(away.values()) for away in trees)
    chains = [chain for away in trees for chain in twigs(away, neighbours, longest / 60)]
    slack = longest * 0.002
    while True:
        links = [link for chain in chains for link in straighter(chain, slack)]
        if len(links) * 6 <= triangles or len(links) == len(chains):
            break
        slack *= 1.3
    growth = Growth()
    for (low, wide_low), (high, wide_high) in links:
        way = Vector(high) - Vector(low)
        if way.length < 1e-6:
            continue
        side = way.cross(Vector((0.31, 0.2, 0.93)) if abs(way.normalized().z) < 0.8 else Vector((1, 0.4, 0))).normalized()
        round_it = [Matrix.Rotation(k * math.tau / 3, 3, way.normalized()) @ side for k in range(3)]
        points = [Vector(low) + out * wide_low for out in round_it] + [Vector(high) + out * wide_high for out in round_it]
        near = [uvs[min(uvs, key=lambda key: math.dist(key, end))] for end in (low, high)]
        if abs(near[0][1] - near[1][1]) > 1.5 or abs(near[0][0] - near[1][0]) > 0.3:
            near[1] = near[0]
        growth.add(points, round_it * 2, [near[0]] * 3 + [near[1]] * 3, [(k, (k + 1) % 3, 3 + (k + 1) % 3, 3 + k) for k in range(3)])
    return growth.piece("branches", mesh.materials[0])


def twigs(away, neighbours, step):
    """The middle line of a twig, cut where it branches. Each line is a list
    of places with the thickness there."""
    ring = {at: int(far / step) for at, far in away.items()}
    group = {}
    for at in away:
        if at in group:
            continue
        group[at] = at
        queue = [at]
        while queue:
            for other in neighbours[queue.pop()]:
                if other not in group and ring[other] == ring[at]:
                    group[other] = at
                    queue.append(other)
    members, below = {}, {}
    for at, name in group.items():
        members.setdefault(name, []).append(at)
        for other in neighbours[at]:
            if ring[other] < ring[at]:
                under = below.setdefault(name, {})
                under[group[other]] = under.get(group[other], 0) + 1
    middle = {name: Vector(np.mean(points, axis=0)) for name, points in members.items()}
    parent = {name: max(under, key=under.get) for name, under in below.items()}
    thick = {}
    for name, down in parent.items():
        way = (middle[name] - middle[down]).normalized()
        for one in (name, down):
            off = [Vector(p) - middle[one] for p in members[one]]
            thick[one] = min(thick.get(one, math.inf), sum((v - way * v.dot(way)).length for v in off) / len(off))
    usual = float(np.median([t for t in thick.values() if t > 0] or [step * 0.2]))
    above = {}
    for name, down in parent.items():
        above.setdefault(down, []).append(name)
    chains = []
    for down, names in above.items():
        if down in parent and len(names) == 1:
            continue
        for name in names:
            chain = [down, name]
            while len(above.get(chain[-1], ())) == 1:
                chain += above[chain[-1]]
            # Stubs that come from the shape of a joint aren't twigs.
            if len(chain) > 2 or down not in parent:
                places = [middle[n] for n in chain]
                # The outermost ones reach to the very foot and tip.
                for end, inner in ((0, 1), (-1, -2)):
                    if end == -1 or down not in parent:
                        way = (places[end] - places[inner]).normalized()
                        places[end] = places[end] + way * max((Vector(p) - places[end]).dot(way) for p in members[chain[end]])
                chains.append([(place, min(max(thick.get(n, usual), usual * 0.5), usual * 2)) for place, n in zip(places, chain)])
    return chains


def straighter(chain, slack):
    """Links along a line that leave out bends smaller than `slack`."""
    (low, _), (high, _) = chain[0], chain[-1]
    way = high - low
    worst, at = 0, 0
    for i, (place, _) in enumerate(chain[1:-1], 1):
        part = max(min((place - low).dot(way) / max(way.length_squared, 1e-12), 1), 0)
        off = (place - low - way * part).length
        if off > worst:
            worst, at = off, i
    if worst <= slack:
        return [(chain[0], chain[-1])]
    return straighter(chain[: at + 1], slack) + straighter(chain[at:], slack)


def shown_pixels(mesh):
    """The colours of a piece's own picture, bottom row first."""
    nodes = mesh.materials[0].node_tree.nodes
    image = next(n.image for n in nodes if n.type == "TEX_IMAGE" and n.image.colorspace_settings.name == "sRGB")
    wide, high = image.size
    data = np.empty(wide * high * 4, dtype=np.float32)
    image.pixels.foreach_get(data)
    return data.reshape(high, wide, 4)


def card(mesh, faces, pixels, triangles):
    """A leaf as a few gently bent squares, if its picture has the outline."""
    uv = mesh.uv_layers[0].data
    loops = [l for f in faces for l in mesh.polygons[f].loop_indices]
    places = np.array([uv[l].uv for l in loops])
    low, high = places.min(0), places.max(0)
    size = np.maximum(high - low, 1e-6)
    turn = np.floor(low)
    if (np.floor(high - 1e-6) != turn).any() or max(size) > 0.6:
        return None
    count = np.array(pixels.shape[1::-1])
    x0, y0 = ((low - turn) * count).astype(int)
    x1, y1 = np.ceil((high - turn) * count).astype(int)
    drawn = (pixels[y0:y1, x0:x1, 3] > 0.4).mean()
    corners = [np.array([uv[l].uv for l in mesh.polygons[f].loop_indices]) - low for f in faces]
    covered = sum(abs(np.cross(b - a, c - a)) / 2 for a, b, c in (k[:3] for k in corners)) / size.prod()
    # Solid pictures have no outline, and others may show a neighbour too.
    if drawn > 0.93 or drawn > covered * 1.04:
        return None

    def terms(at):
        u, v = ((np.asarray(at) - low) / size * 2 - 1).T
        return np.stack([np.ones_like(u), u, v, u * u, u * v, v * v], axis=1)

    points = np.array([mesh.vertices[mesh.loops[l].vertex_index].co for l in loops])
    normals = np.array([mesh.corner_normals[l].vector for l in loops])
    bend, *_ = np.linalg.lstsq(terms(places), points, rcond=None)
    light, *_ = np.linalg.lstsq(terms(places), normals, rcond=None)
    off = np.linalg.norm(terms(places) @ bend - points, axis=1)
    if np.sqrt((off**2).mean()) > 0.06 * np.ptp(points, axis=0).max():
        return None
    long, short = next((a, b) for a, b in ((4, 4), (4, 3), (3, 2), (2, 2), (2, 1)) if a * b * 2 <= max(triangles, 4))
    across, up = (long, short) if size[0] > size[1] else (short, long)
    grid = [(low + size * (i / across, j / up)) for j in range(up + 1) for i in range(across + 1)]
    where, lit = terms(grid) @ bend, terms(grid) @ light
    lit /= np.maximum(np.linalg.norm(lit, axis=1, keepdims=True), 1e-6)
    quads = [(j * (across + 1) + i, j * (across + 1) + i + 1, (j + 1) * (across + 1) + i + 1, (j + 1) * (across + 1) + i) for j in range(up) for i in range(across)]
    a, b, _, d = quads[len(quads) // 2]
    if np.cross(where[b] - where[a], where[d] - where[a]) @ lit[a] < 0:
        quads = [q[::-1] for q in quads]
    return [Vector(p) for p in where], [Vector(n) for n in lit], [tuple(g) for g in grid], quads


def blossoms(mesh, parts, pixels):
    """For each part, whether its picture is a flower rather than a leaf."""
    high, wide = pixels.shape[:2]
    uv = mesh.uv_layers[0].data
    found = []
    for faces in parts:
        middles = [sum((uv[i].uv for i in mesh.polygons[f].loop_indices), Vector((0, 0))) / 3 for f in faces]
        shades = np.array([pixels[int(m.y % 1 * (high - 1)), int(m.x % 1 * (wide - 1)), :3] for m in middles]).mean(0)
        found.append(min(shades[0], shades[2]) > shades[1])
    return found


def strip(mesh, points, area, bends):
    """Points, normals, picture places and faces of two crossed strips along a stem."""
    uv = mesh.uv_layers[0].data
    inside = set(points)
    places = {mesh.loops[i].vertex_index: tuple(uv[i].uv) for p in mesh.polygons for i in p.loop_indices if mesh.loops[i].vertex_index in inside}
    at = {i: mesh.vertices[i].co.copy() for i in points}
    first = min(at, key=lambda i: at[i].z)
    last = max(at, key=lambda i: (at[i] - at[first]).length)
    way = at[last] - at[first]
    rings = [[] for _ in range(bends + 1)]
    for i in at:
        rings[round(max(min((at[i] - at[first]).dot(way) / way.length_squared, 1), 0) * bends)].append(i)
    # A tube's area is its length times about three times its width.
    wide = max(area / way.length / 3, way.length * 0.012)
    side = way.cross(Vector((0.3, 0.2, 1)) if abs(way.normalized().z) < 0.8 else Vector((1, 0.4, 0))).normalized()
    ends = []
    for n, ring in enumerate(rings):
        middle = sum((at[i] for i in ring), Vector()) / len(ring) if ring else at[first] + way * n / bends
        if n in (0, bends):
            tip = at[first] if n == 0 else at[last]
            middle += way * ((tip - middle).dot(way) / way.length_squared)
        ends.append((middle, places[ring[0]] if ring else ends[-1][1]))
    out = [], [], [], []
    for across in (side, side.cross(way).normalized()):
        face = across.cross(way).normalized()
        for n, (middle, place) in enumerate(ends):
            for sign in (-0.5, 0.5):
                out[0].append(middle + across * wide * sign)
                out[1].append((face + across * sign).normalized())
                out[2].append(place)
            if n:
                end = len(out[0]) - 1
                out[3].append((end - 3, end - 2, end, end - 1))
    return out


def cut_away(piece, gone):
    normals = {}
    mesh = piece.data
    corner = [Vector(n.vector) for n in mesh.corner_normals]
    work = bmesh.new()
    work.from_mesh(mesh)
    work.verts.ensure_lookup_table()
    left = [f.index for f in work.faces if not any(v.index in gone for v in f.verts)]
    for face in left:
        normals[face] = [corner[l] for l in mesh.polygons[face].loop_indices]
    bmesh.ops.delete(work, geom=[work.verts[i] for i in gone], context="VERTS")
    work.to_mesh(mesh)
    work.free()
    mesh.normals_split_custom_set([n for face in left for n in normals[face]])


def levels(pieces):
    """Each piece with its simpler copies. A piece is one mesh or a list of them."""
    rows = []
    for piece in pieces:
        parts = piece if isinstance(piece, list) else [piece]
        fewer = [join([simpler(part, share) for part in parts]) for share in SHARES]
        rows.append([join(parts), *fewer])
    return rows


# Pictures, as arrays of numbers from 0 to 1 with the top row first


def picture(ending):
    """The scan's picture whose name ends that way: diff, nor or arm."""
    return read(next(f for i in bpy.data.images if ending in (f := Path(bpy.path.abspath(i.filepath))).name))


def texture(name, kind):
    """One of the engine's repeating pictures: color, normal or arm."""
    return read(ASSETS / "textures" / name / f"{kind}.jpg")


def read(file):
    image = bpy.data.images.load(str(file))
    wide, high = image.size
    data = np.empty(wide * high * 4, dtype=np.float32)
    image.pixels.foreach_get(data)
    bpy.data.images.remove(image)
    return data.reshape(high, wide, 4)[::-1, :, :3].copy()


def blur(data, reach):
    if data.ndim == 3:
        return np.stack([blur(data[..., i], reach) for i in range(data.shape[2])], axis=2)
    size = 2 * reach + 1
    for axis in (0, 1):
        edges = [(reach + 1, reach) if i == axis else (0, 0) for i in range(2)]
        sums = np.pad(data, edges, mode="edge").cumsum(axis, dtype=np.float64)
        count = sums.shape[axis]
        data = (np.take(sums, range(size, count), axis) - np.take(sums, range(count - size), axis)) / size
    return data.astype(np.float32)


def ramp(data, low, high):
    part = np.clip((data - low) / (high - low), 0, 1)
    return part * part * (3 - 2 * part)


def half(data):
    return (data[::2, ::2] + data[1::2, ::2] + data[::2, 1::2] + data[1::2, 1::2]) / 4


def spread_color(color, sure):
    """Fills the places that aren't `sure` with the colour of the nearest ones
    that are, so that nothing else can bleed into the edges of a leaf."""
    steps = [(color * sure[..., None], sure)]
    while min(steps[-1][1].shape) > 1:
        steps.append((half(steps[-1][0]), half(steps[-1][1])))
    filled = steps[-1][0] / np.maximum(steps[-1][1], 1e-6)[..., None]
    for total, known in reversed(steps[:-1]):
        filled = filled.repeat(2, axis=0).repeat(2, axis=1)
        filled = blur(filled, 1) if min(known.shape) > 4 else filled
        trust = np.clip(known * 4, 0, 1)[..., None]
        filled = filled * (1 - trust) + total / np.maximum(known, 1e-6)[..., None] * trust
    return filled


def to_light(color):
    return np.where(color <= 0.04045, color / 12.92, ((color + 0.055) / 1.055) ** 2.4)


def from_light(light):
    light = np.clip(light, 0, 1)
    return np.where(light <= 0.0031308, light * 12.92, 1.055 * light ** (1 / 2.4) - 0.055)


def greenness(color):
    """1 for leaves, from yellow to bluish green, and 0 for petals, wood and soil."""
    red, green, blue = np.moveaxis(color, 2, 0)
    return ramp(green - np.maximum(red * 0.86, blue * 1.05), 0.0, 0.05)


def freshen(color, wanted, alpha=None, strength=0.8, ripe=1.0):
    """Moves the leaves' usual colour towards the wanted one (0 to 255, as
    painters give it) and keeps all their differences. `ripe` below 1 takes
    the red out of yellow leaves."""
    color = color.copy()
    if ripe < 1:
        red, green, blue = np.moveaxis(color, 2, 0)
        yellow = ramp(np.minimum(red, green) - blue, 0.2, 0.4) * ramp(red - green * 0.85, 0.0, 0.1)
        color[..., 0] *= 1 - yellow * (1 - ripe)
    leaf = greenness(color)
    if alpha is not None:
        leaf = leaf * alpha
    light = to_light(color)
    usual = (light * leaf[..., None]).sum((0, 1)) / leaf.sum()
    gain = (to_light(np.array(wanted) / 255.0) / usual) ** strength
    print("COLOUR", (from_light(usual) * 255).round(), "gain", gain.round(2))
    part = blur(leaf, 2)[..., None]
    return from_light(light * (1 + (gain - 1) * part)).astype(np.float32)


def greener(color, where, amount):
    """Takes `amount` of the red out of whatever is redder than a leaf."""
    color = color.copy()
    red, green, blue = np.moveaxis(color, 2, 0)
    extra = np.maximum(red - green * 0.8, 0) * where * amount
    color[..., 0] -= extra
    color[..., 1] += extra * 0.35
    return color


def outline_dark(color, low=0.045, high=0.12):
    """The outline of leaves that were photographed on black."""
    return ramp(blur(color.max(2), 1), low, high)


def outline_busy(color, normal):
    """The outline of leaves whose picture was filled up around them with
    stretched copies of their edge: those streaks only vary in one direction."""
    xx = yy = xy = 0
    for layer in [*np.moveaxis(color, 2, 0), normal[..., 0], normal[..., 1]]:
        down, right = np.gradient(blur(layer * 255, 1))
        xx, yy, xy = xx + right * right, yy + down * down, xy + right * down
    xx, yy, xy = blur(xx, 4), blur(yy, 4), blur(xy, 4)
    least = (xx + yy) / 2 - np.sqrt((xx - yy) ** 2 / 4 + xy**2)
    found = (least > 3.0).astype(np.float32)
    found = np.maximum(found, blur(found, 7) > 0.6)
    # The search looks a few points around each place, so it finds too much.
    return ramp(blur(found, 4), 0.62, 0.92)


def stored(name, data, kind, alpha=None, quality=90):
    high, wide = data.shape[:2]
    full = np.ones((high, wide, 4), dtype=np.float32)
    full[..., :3] = np.clip(data, 0, 1)
    if alpha is not None:
        full[..., 3] = np.clip(alpha, 0, 1)
    image = bpy.data.images.new(name, wide, high, alpha=alpha is not None)
    image.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    image.pixels.foreach_set(full[::-1].ravel())
    folder = Path(tempfile.mkdtemp())
    image.filepath_raw = str(folder / f"{name}.{'png' if alpha is not None else 'jpg'}")
    image.file_format = "PNG" if alpha is not None else "JPEG"
    image.save(quality=quality)
    image.source = "FILE"
    return image


def leaf_material(name, color, alpha, normal, rough, one_sided=False, smooth=0.35, coarse=False):
    """Leaves with a clean outline, from pictures of any even size."""
    solid = alpha.min() > 0.99
    sure = np.clip(alpha * 1.02 - 0.02, 0, 1) ** 4
    color = spread_color(color, sure)
    normal = spread_color(normal, sure)
    rough = np.clip(spread_color(rough[..., None], sure)[..., 0], smooth, 0.95)
    rough = half(rough) if coarse else rough
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    material.use_backface_culling = one_sided
    nodes, links = material.node_tree.nodes, material.node_tree.links
    surface = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
    surface.inputs["Metallic"].default_value = 0

    def shown(image):
        node = nodes.new("ShaderNodeTexImage")
        node.image = image
        return node

    picture = shown(stored(f"{name}-color", color, "color", None if solid else alpha))
    links.new(picture.outputs["Color"], surface.inputs["Base Color"])
    if not solid:
        links.new(picture.outputs["Alpha"], surface.inputs["Alpha"])
    split = nodes.new("ShaderNodeSeparateColor")
    links.new(shown(stored(f"{name}-rough", np.stack([np.ones_like(rough), rough, np.zeros_like(rough)], 2), "data")).outputs["Color"], split.inputs[0])
    links.new(split.outputs["Green"], surface.inputs["Roughness"])
    relief = nodes.new("ShaderNodeNormalMap")
    links.new(shown(stored(f"{name}-normal", normal, "data")).outputs["Color"], relief.inputs["Color"])
    links.new(relief.outputs["Normal"], surface.inputs["Normal"])
    return material


# Files


def export(name, rows, pixels, cutout=False, one_sided=False, tones=False, packed=False, losses=()):
    """`rows` holds each piece with its simpler copies."""
    keep = {piece for row in rows for piece in row}
    for other in list(bpy.data.objects):
        if other not in keep:
            bpy.data.objects.remove(other)
    for i, piece in enumerate(keep):
        piece.name = f"part-{i}"
        piece.data.name = f"part-{i}"
    listing = {}
    for letter, row in zip(LETTERS, rows):
        for level, piece in enumerate(row):
            piece.name = piece.data.name = f"{letter}-{level}" if level else letter
        low, high = box(row[0])
        listing[letter] = {
            "size": [round(high.x - low.x, 2), round(high.z - low.z, 2), round(high.y - low.y, 2)],
            "triangles": [weight(piece) for piece in row],
        }
    for image in bpy.data.images:
        if image.size[0] > pixels:
            image.scale(pixels, pixels * image.size[1] // image.size[0])
    file = Path(tempfile.mkdtemp()) / f"{name}.glb"
    bpy.ops.export_scene.gltf(
        filepath=str(file), export_format="GLB", export_yup=True, export_animations=False, export_apply=True,
        export_image_format="AUTO", export_jpeg_quality=90, export_tangents=True,
        export_vertex_color="ACTIVE" if tones else "NONE",
    )
    if cutout:
        cut_out(file, one_sided)
    if packed:
        pack(file)
    if losses:
        tell_losses(file, losses)
    put(file, OUT / f"{name}.glb")
    print("LIBRARY", json.dumps({"file": f"library/{name}.glb", "megabytes": round((OUT / f"{name}.glb").stat().st_size / 1e6, 1), "parts": listing}))


def put(file, place):
    """Swaps the finished file in at once: the engine may be reading it."""
    place.parent.mkdir(parents=True, exist_ok=True)
    new = place.with_suffix(".new")
    shutil.copyfile(file, new)
    for _ in range(20):
        try:
            os.replace(new, place)
            return
        except PermissionError:
            time.sleep(0.5)
    raise SystemExit(f"{place} is in use, the new one is {new}")


def rewrite(file, change):
    """Lets `change` work on the description in a GLB file."""
    data = file.read_bytes()
    length = struct.unpack_from("<I", data, 12)[0]
    scene = json.loads(data[20 : 20 + length])
    change(scene)
    text = json.dumps(scene, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    rest = data[20 + length :]
    file.write_bytes(struct.pack("<4sIIII", b"glTF", 2, 20 + len(text) + len(rest), len(text), 0x4E4F534A) + text + rest)


def cut_out(file, one_sided):
    """Leaves have hard edges rather than see-through ones, and two sides."""

    def change(scene):
        for material in scene["materials"]:
            material.update(alphaMode="MASK", alphaCutoff=0.4, doubleSided=not one_sided)

    rewrite(file, change)


def tell_losses(file, losses):
    """Says beside each simpler copy how much it has lost, in units of the file.
    The engine shows it from where that is no larger than a point of the picture."""

    def change(scene):
        for node in scene["nodes"]:
            level = node["name"].partition("-")[2]
            if level:
                node["extras"] = {"loss": losses[int(level) - 1]}

    rewrite(file, change)


def pack(file):
    """Shares the points that both sides of a leaf have in common, and stores
    colours and corners in fewer bytes."""
    data = file.read_bytes()
    length = struct.unpack_from("<I", data, 12)[0]
    scene = json.loads(data[20 : 20 + length])
    old, new, views = data[28 + length :], bytearray(), []
    parts = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}
    kinds = {5126: np.float32, 5125: np.uint32, 5123: np.uint16, 5121: np.uint8}

    def keep(raw, **more):
        new.extend(b"\0" * (-len(new) % 4))
        views.append({"buffer": 0, "byteOffset": len(new), "byteLength": len(raw), **more})
        new.extend(raw)
        return len(views) - 1

    def values(number):
        about = scene["accessors"][number]
        view = scene["bufferViews"][about["bufferView"]]
        start = view.get("byteOffset", 0) + about.get("byteOffset", 0)
        wide = parts[about["type"]]
        return np.frombuffer(old, kinds[about["componentType"]], about["count"] * wide, start).reshape(-1, wide)

    accessors = []
    for part in (p for mesh in scene["meshes"] for p in mesh["primitives"]):
        held = {name: values(number) for name, number in part["attributes"].items()}
        if "COLOR_0" in held:
            tones = held["COLOR_0"]
            most = {np.dtype(np.uint16): 65535, np.dtype(np.uint8): 255}.get(tones.dtype, 1)
            tones = np.clip(np.rint(tones / most * 255), 0, 255).astype(np.uint8)
            held["COLOR_0"] = np.column_stack([tones[:, :3], np.full(len(tones), 255, dtype=np.uint8)])
        same = np.concatenate([np.ascontiguousarray(v).view(np.uint8).reshape(len(v), -1) for name, v in held.items() if name != "TANGENT"], axis=1)
        _, first, which = np.unique(same.view(f"V{same.shape[1]}").ravel(), return_index=True, return_inverse=True)
        order = np.argsort(first)
        place = np.empty_like(order)
        place[order] = np.arange(len(order))
        corners = place[which.ravel()][values(part["indices"]).ravel()]
        for name, all_ in held.items():
            some = np.ascontiguousarray(all_[first[order]])
            about = {"bufferView": keep(some.tobytes(), target=34962), "componentType": {"f": 5126, "u": 5121}[some.dtype.kind], "count": len(some), "type": f"VEC{some.shape[1]}"}
            if name == "POSITION":
                about.update(min=some.min(0).tolist(), max=some.max(0).tolist())
            if some.dtype.kind == "u":
                about["normalized"] = True
            part["attributes"][name] = len(accessors)
            accessors.append(about)
        corners = corners.astype(np.uint16 if len(order) < 65535 else np.uint32)
        part["indices"] = len(accessors)
        accessors.append({"bufferView": keep(corners.tobytes(), target=34963), "componentType": 5123 if corners.dtype == np.uint16 else 5125, "count": len(corners), "type": "SCALAR"})
    for image in scene.get("images", []):
        view = scene["bufferViews"][image["bufferView"]]
        image["bufferView"] = keep(old[view.get("byteOffset", 0) : view.get("byteOffset", 0) + view["byteLength"]])
    new.extend(b"\0" * (-len(new) % 4))
    scene.update(accessors=accessors, bufferViews=views, buffers=[{"byteLength": len(new)}])
    text = json.dumps(scene, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    head = struct.pack("<4sIIII", b"glTF", 2, 28 + len(text) + len(new), len(text), 0x4E4F534A)
    file.write_bytes(head + text + struct.pack("<II", len(new), 0x004E4942) + new)


# Scans that only need a size and an outline


def simple(name, scan, size, triangles, pixels, sink=0.0, scale=None, centre=True, leaves=None):
    pieces = list(load(scan).values())
    if not leaves and pixels > 1024:
        thriftier()
    if leaves:
        material = leaves(name)
        for piece in pieces:
            piece.data.materials.clear()
            piece.data.materials.append(material)
    for piece in pieces:
        low, high = box(piece)
        grow = scale or size / max(high - low)
        piece.data.transform(Matrix.Scale(grow, 4))
        if centre:
            ground(piece, sink)
        lighten(piece, triangles)
    export(name, levels(pieces), pixels, bool(leaves))


def used(size):
    """Where the pieces show their picture. The rest must stay clear, or it
    turns up as specks once a leaf is drawn on fewer, larger squares."""
    mask = np.zeros((size // 2, size // 2), dtype=np.float32)
    for piece in bpy.data.objects:
        mesh = piece.data
        uv = np.empty(len(mesh.loops) * 2, dtype=np.float32)
        mesh.uv_layers[0].data.foreach_get("uv", uv)
        uv = uv.reshape(-1, 2)
        mesh.calc_loop_triangles()
        for triangle in mesh.loop_triangles:
            at = uv[list(triangle.loops)]
            at = (at - np.floor(at.min(0))) * (size // 2)
            x0, y0 = np.floor(at.min(0)).astype(int)
            x1, y1 = np.ceil(at.max(0)).astype(int) + 1
            x, y = np.meshgrid(np.arange(x0, x1), np.arange(y0, y1))
            (ax, ay), (bx, by), (cx, cy) = at
            whole = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
            if abs(whole) < 1e-9:
                continue
            b = ((x - ax) * (cy - ay) - (cx - ax) * (y - ay)) / whole
            c = ((bx - ax) * (y - ay) - (x - ax) * (by - ay)) / whole
            hit = (b > -0.02) & (c > -0.02) & (b + c < 1.02)
            mask[y[hit] % (size // 2), x[hit] % (size // 2)] = 1
    return (blur(mask, 2) > 0.02).astype(np.float32)[::-1].repeat(2, 0).repeat(2, 1)


def scanned_leaves(outline, wanted, **how):
    """Leaf pictures at half size with the outline that `outline` finds in the
    colour, normal and roughness pictures."""

    def build(name):
        color, normal, other = picture("_diff"), picture("_nor"), picture("_arm")
        color, alpha = outline(color, normal, other)
        if alpha.min() < 1:
            alpha = alpha * used(alpha.shape[0])
        sure = np.clip(alpha, 0, 1) ** 4
        color = spread_color(color, sure)
        color = freshen(color, wanted, alpha, **how)
        return leaf_material(name, *(half(p) for p in (color, alpha, normal, other[..., 1])))

    return build


def whole(color, normal, other):
    """The mesh already follows the leaf."""
    return color, np.ones(color.shape[:2], dtype=np.float32)


def fern_outline(color, normal, other):
    # Everything around the fronds is stored as perfectly rough.
    return color, ramp(blur(1 - other[..., 1], 1), 0.05, 0.18)


def on_black(color, normal, other):
    return color, outline_dark(color)


def clover_outline(color, normal, other):
    """The three leaf pictures. Flowers and stems fill their mesh. The dry,
    orange edges are painted over with the leaf around them."""
    high, wide = color.shape[:2]
    alpha = np.ones((high, wide), dtype=np.float32)
    found = outline_busy(color, normal)
    for x0, y0, x1, y1 in ((0, 0, 0.42, 0.375), (0.44, 0, 0.88, 0.4), (0, 0.41, 0.44, 0.81)):
        part = np.s_[int(y0 * high) : int(y1 * high), int(x0 * wide) : int(x1 * wide)]
        alpha[part] = found[part]
        dry = blur(ramp(color[part][..., 0] - color[part][..., 1] * 0.94, 0.0, 0.03), 5)
        color[part] = spread_color(square(color[part]), square((1 - ramp(dry, 0.02, 0.2)) * found[part]))[: part[0].stop - part[0].start, : part[1].stop - part[1].start]
    return color, alpha


def square(data):
    """Padded to a size that can be halved many times."""
    size = 1
    while size < max(data.shape[:2]):
        size *= 2
    return np.pad(data, [(0, size - data.shape[0]), (0, size - data.shape[1])] + [(0, 0)] * (data.ndim - 2))


def shrub_outline(color, normal, other):
    alpha = outline_busy(color, normal)
    high, wide = alpha.shape
    # The search also finds specks beside the flowers.
    alpha *= ramp(blur((alpha > 0.5).astype(np.float32), 9), 0.12, 0.3)
    # The stem, which goes round its mesh.
    alpha[int(0.93 * high) :, int(0.42 * wide) :] = 1
    # The flower spikes were dry. Their brown and grey parts bloom again.
    spikes = np.zeros_like(alpha)
    spikes[: int(0.7 * high), int(0.62 * wide) :] = 1
    spikes[int(0.92 * high) :, : int(0.42 * wide)] = 1
    light = to_light(color)
    dry = blur((1 - greenness(color)) * spikes, 1)[..., None]
    tone = light.mean(2, keepdims=True)
    bloom = np.clip(tone * 1.9 + 0.03, 0, 1) * np.array((1.16, 0.74, 1.3))
    return from_light(light * (1 - dry) + bloom * dry).astype(np.float32), alpha


def recolor(ending, wanted):
    """Freshens a scan's own picture in place."""
    image = next(i for i in bpy.data.images if ending in Path(bpy.path.abspath(i.filepath)).name)
    color = half(freshen(picture(ending), wanted))
    for node in (n for m in bpy.data.materials if m.node_tree for n in m.node_tree.nodes if n.type == "TEX_IMAGE"):
        if node.image == image:
            node.image = stored(f"{Path(image.filepath).stem}-fresh", color, "color")


def thriftier(most=1.5e6):
    """Stores a scan's heaviest pictures again. Roughness needs less detail."""
    for node in [n for m in bpy.data.materials if m.node_tree for n in m.node_tree.nodes if n.type == "TEX_IMAGE"]:
        file = Path(bpy.path.abspath(node.image.filepath))
        if file.stat().st_size > most:
            data = picture(file.name)
            data = half(data) if "_arm" in file.name else data
            node.image = stored(file.stem, data, "color" if "_diff" in file.name else "data", quality=82)


def tree():
    pieces = load("pachira_aquatica_01")
    recolor("leaves_diff", (88, 128, 46))
    trees = []
    for letter in "abcd":
        wood, leaves = (pieces[f"pachira_aquatica_01_{kind}_{letter}"] for kind in ("bark", "leaves"))
        lighten(wood, 6000)
        lighten(leaves, 14000)
        for part in (wood, leaves):
            part.data.transform(Matrix.Scale(1.9, 4))
        trees.append([wood, leaves])
    export("small-tree", levels(trees), 1024)


# Moss and grass, grown from the scans' pictures


class Growth:
    """Collects the points and faces of a piece that is made up of many cards."""

    def __init__(self):
        self.points, self.normals, self.uvs, self.faces, self.tones = [], [], [], [], []

    def add(self, points, normals, uvs, faces, both_sides=False, tones=None):
        """With both sides, each has the normals it is given, so that a leaf
        isn't dark just because it is seen from behind."""
        for turned in (False, True) if both_sides else (False,):
            start = len(self.points)
            self.points += points
            self.normals += normals
            self.uvs += uvs
            self.tones += tones if tones is not None else [(1, 1, 1)] * len(points)
            self.faces += [tuple(start + i for i in (reversed(f) if turned else f)) for f in faces]

    def piece(self, name, material):
        tones = self.tones if any(tone != (1, 1, 1) for tone in self.tones) else None
        return made(name, material, self.points, self.normals, self.uvs, self.faces, tones)


def cut_from(color, alpha, place, size):
    """One plant out of a scan's picture, standing upright in a square."""
    x0, y0, x1, y1 = (int(v * color.shape[0] / 480) for v in place)
    part = np.dstack([color[y0:y1, x0:x1] * alpha[y0:y1, x0:x1, None], alpha[y0:y1, x0:x1]])
    scale = max(x1 - x0, y1 - y0) / size
    rows, columns = np.mgrid[0:size, 0:size]
    down = y1 - y0 - 1 - (size - 1 - rows) * scale
    right = (x1 - x0) / 2 + (columns - size / 2) * scale
    return sample(blur(part, max(int(scale / 2), 0)) if scale >= 2 else part, right, down)


def sample(data, x, y):
    """The picture's values between its points, and nothing outside it."""
    high, wide = data.shape[:2]
    inside = (x >= 0) & (y >= 0) & (x < wide - 1) & (y < high - 1)
    x, y = np.clip(x, 0, wide - 1.001), np.clip(y, 0, high - 1.001)
    ix, iy = x.astype(int), y.astype(int)
    fx, fy = (x - ix)[..., None], (y - iy)[..., None]
    top = data[iy, ix] * (1 - fx) + data[iy, ix + 1] * fx
    low = data[iy + 1, ix] * (1 - fx) + data[iy + 1, ix + 1] * fx
    return (top * (1 - fy) + low * fy) * inside[..., None]


def lay(on, patch, x, y, angle, size, shade=1.0, wrap=False):
    """Draws a patch with its foot at x, y, growing towards `angle`."""
    reach = int(size * 1.2) + 1
    rows, columns = np.mgrid[-reach:reach, -reach:reach]
    c, s = math.cos(angle), math.sin(angle)
    scale = patch.shape[0] / size
    along, across = (columns * c + rows * s) * scale, (-columns * s + rows * c) * scale
    drawn = sample(patch, across + patch.shape[1] / 2, patch.shape[0] - 1 - along)
    iy, ix = rows + int(y), columns + int(x)
    if wrap:
        iy, ix = iy % on.shape[0], ix % on.shape[1]
        fits = np.ones(iy.shape, dtype=bool)
    else:
        fits = (iy >= 0) & (ix >= 0) & (iy < on.shape[0]) & (ix < on.shape[1])
    iy, ix, drawn = iy[fits], ix[fits], drawn[fits]
    cover = drawn[:, 3:4]
    on[iy, ix, :3] = on[iy, ix, :3] * (1 - cover) + drawn[:, :3] * shade
    on[iy, ix, 3:4] = on[iy, ix, 3:4] * (1 - cover) + cover


# The leafy tops of the shoots in the moss scan, on a picture 480 wide.
SHOOTS = ((399, 81, 449, 152), (309, 76, 377, 160), (339, 308, 417, 400), (238, 299, 289, 376), (27, 308, 99, 372), (127, 311, 206, 402), (132, 29, 165, 100), (208, 27, 242, 98))


def moss_material():
    """Shoots and tufts of them from the side, the same from above, and a carpet."""
    color, normal, other = picture("_diff"), picture("_nor"), picture("_arm")
    alpha = outline_dark(color)
    color = spread_color(color, alpha**4)
    # Old shoots are brown, which looks dead on a whole cushion.
    color = freshen(greener(color, alpha, 0.55), (120, 156, 46), alpha, strength=0.9)
    sheet = np.zeros((1024, 1024, 4), dtype=np.float32)
    rand = random.Random(3)
    shoots = []
    for place in SHOOTS:
        shoot = cut_from(color, alpha, place, 256)
        # Equally light, from yellowish to deep green.
        usual = shoot[..., :3].sum((0, 1)) / shoot[..., 3].sum()
        wish = np.array((rand.uniform(0.38, 0.48), 0.60, rand.uniform(0.16, 0.22))) * rand.uniform(0.85, 1.05)
        shoot[..., :3] *= (wish / usual) ** np.array((0.9, 1, 0.9))
        shoot[..., :3] = np.minimum(shoot[..., :3], shoot[..., 3:4])
        shoots.append(shoot)
    # Four single shoots, then four tufts of them.
    cells = [shoots[i] for i in (1, 3, 6, 7)]
    for _ in range(4):
        tuft = np.zeros((256, 256, 4), dtype=np.float32)
        for i in range(11):
            x = 128 + (i * 5 % 11 - 5) * 19 + rand.uniform(-8, 8)
            size = (160 + 9 * i - abs(x - 128) * 0.7) * rand.uniform(0.75, 1.05)
            lay(tuft, rand.choice(shoots), x, 254, -math.pi / 2 + (x - 128) / 330 + rand.uniform(-0.15, 0.15), size, rand.uniform(0.72, 0.85) + 0.03 * i)
        cells.append(tuft)
    for i, shoot in enumerate(cells):
        y, x = 256 * (i // 4), 256 * (i % 4)
        # Down in the cushion there is less light.
        fade = np.linspace(1.08, 0.62, 256)[:, None, None] ** np.array([1, 1, 1, 0])
        sheet[y : y + 256, x : x + 256] = shoot * fade

    # One leaf: narrow, pointed, light along its middle and towards its tip.
    up = np.linspace(1, 0, 256)[:, None]
    over = np.abs(np.linspace(-1, 1, 256))[None, :] / np.maximum(0.085 * np.sin(np.clip(up, 0, 1) ** 0.6 * math.pi) ** 0.8, 1e-4)
    leaf = np.dstack([np.broadcast_to(up, (256, 256))] * 4).astype(np.float32)
    leaf[..., 3] = 1 - ramp(over, 0.75, 1.0)
    young, old = np.array((0.66, 0.84, 0.28)), np.array((0.34, 0.51, 0.13))
    leaf[..., :3] = (old + (young - old) * leaf[..., :3] ** 0.8) * (1.12 - 0.25 * np.minimum(over, 1))[..., None] * leaf[..., 3:4]

    def star(on, x, y, reach):
        tint = np.array((rand.uniform(0.78, 1.08), rand.uniform(0.92, 1.06), rand.uniform(0.7, 1.0), 1)) * np.array([rand.uniform(0.74, 1.1)] * 3 + [1])
        for ring, (count, size, shade) in enumerate(((13, 1.0, 0.6), (12, 0.8, 0.82), (9, 0.58, 1.05), (6, 0.34, 1.22))):
            for k in range(count):
                angle = (k + rand.uniform(-0.3, 0.3) + ring * 0.5) * math.tau / count
                lay(on, leaf * tint, x, y, angle, reach * size * rand.uniform(0.82, 1.0), shade * rand.uniform(0.88, 1.08))

    for i in range(4):
        above = np.zeros((256, 256, 4), dtype=np.float32)
        if i < 2:
            star(above, 128, 128, 127)
        else:
            for k in range(19):
                away = 86 if k < 11 else 48 if k < 17 else 12
                turn = k * math.tau / (11 if k < 11 else 6) + i
                star(above, 128 + away * math.cos(turn), 128 + away * math.sin(turn), rand.uniform(34, 42))
        sheet[512 + 256 * (i // 2) : 768 + 256 * (i // 2), 512 + 256 * (i % 2) : 768 + 256 * (i % 2)] = above
    carpet = np.zeros((512, 512, 4), dtype=np.float32)
    carpet[...] = (0.2, 0.3, 0.08, 1)
    for i in range(2600):
        shade = 0.62 + 0.45 * i / 2600
        lay(carpet, rand.choice((leaf, leaf, *shoots)), rand.uniform(0, 512), rand.uniform(0, 512), rand.uniform(0, math.tau), rand.uniform(26, 44), shade, wrap=True)
    sheet[512:, :512] = carpet
    cover = sheet[..., 3]
    bright = sheet[..., :3] / np.maximum(cover, 1e-3)[..., None]
    # Bumps from light and dark, since the pictures were put together anew.
    height = blur(bright.mean(2) * cover, 1)
    down, right = np.gradient(height)
    slope = np.dstack([-right * 5, down * 5, np.ones_like(height)])
    slope /= np.linalg.norm(slope, axis=2, keepdims=True)
    return leaf_material("moss", bright, cover, slope * 0.5 + 0.5, np.full_like(cover, 0.8))


def cell(x, y, size=256, sheet=1024, trim=0.0):
    """Corners of a square in a sheet: left, right, bottom, top."""
    return (x + size * trim) / sheet, (x + size * (1 - trim)) / sheet, 1 - (y + size) / sheet, 1 - y / sheet


class Mound:
    """The low, uneven hump under a moss cushion."""

    def __init__(self, seed, radius, height):
        rand = random.Random(seed)
        self.radius, self.height = radius, height
        self.waves = [(n, rand.uniform(0.05, 0.13) / n**0.5, rand.uniform(0, math.tau)) for n in (2, 3, 5)]
        self.lumps = [(rand.uniform(-1, 1) * radius * 0.7, rand.uniform(-1, 1) * radius * 0.7, rand.uniform(0.25, 0.5) * radius, rand.uniform(0.12, 0.34) * height) for _ in range(9)]

    def edge(self, around):
        return self.radius * (1 + sum(size * math.sin(n * around + turn) for n, size, turn in self.waves))

    def top(self, x, y):
        part = math.hypot(x, y) / self.edge(math.atan2(y, x))
        rise = self.height * (max(1 - part**2.4, 0) ** 0.8 if part < 1 else -(part - 1) * 2)
        return rise + sum(h * math.exp(-((x - lx) ** 2 + (y - ly) ** 2) / (r * r)) for lx, ly, r, h in self.lumps) * max(1 - part * part, 0)

    def normal(self, x, y, step=0.012):
        dx = (self.top(x + step, y) - self.top(x - step, y)) / (2 * step)
        dy = (self.top(x, y + step) - self.top(x, y - step)) / (2 * step)
        return Vector((-dx, -dy, 1)).normalized()

    def cover(self, growth, rings, around):
        points, normals, uvs, faces = [Vector((0, 0, self.top(0, 0)))], [self.normal(0, 0)], [(0.25, 0.25)], []
        for ring in range(1, rings + 1):
            for k in range(around):
                turn = (k + ring % 2 * 0.5) * math.tau / around
                away = self.edge(turn) * (ring / rings) ** 0.8
                x, y = away * math.cos(turn), away * math.sin(turn)
                points.append(Vector((x, y, self.top(x, y) - (0.02 if ring == rings else 0.0))))
                normals.append(self.normal(x * 0.97, y * 0.97))
                uvs.append((0.25 + x * 0.8, 0.25 + y * 0.8))
        for k in range(around):
            faces.append((0, 1 + k, 1 + (k + 1) % around))
        for ring in range(rings - 1):
            for k in range(around):
                a, b = 1 + ring * around + k, 1 + ring * around + (k + 1) % around
                c, d = a + around, b + around
                shift = ring % 2 == 0
                faces += [(a, c, b), (b, c, d)] if shift else [(a, d, b), (a, c, d)]
        growth.add(points, normals, uvs, faces)


def moss_cushion(material, seed, rings, around, shoots, stars, grow):
    """`grow` makes up for fewer shoots with larger cards that show more of them."""
    mound = Mound(seed, 0.215, 0.06)
    rand = random.Random(seed + 100)
    growth = Growth()
    mound.cover(growth, rings, around)

    def spot(i, count):
        turn = i * 2.39996 + rand.uniform(-0.5, 0.5)
        away = mound.edge(turn) * math.sqrt((i + rand.random()) / count) * 1.03
        x, y = away * math.cos(turn), away * math.sin(turn)
        return Vector((x, y, mound.top(x, y))), mound.normal(x, y), away / mound.edge(turn)

    def loose():
        return Vector((rand.gauss(0, 1), rand.gauss(0, 1), rand.gauss(0, 1)))

    for i in range(shoots):
        at, out, part = spot(i, shoots)
        size = 0.056 * rand.uniform(0.7, 1.25) * (1 - 0.35 * part**3) * grow
        stem = (out * 0.8 + Vector((0, 0, 0.35)) + loose() * 0.24 / grow).normalized()
        side = stem.cross(loose()).normalized() * size * 0.42
        # The tips stay at the same height, whatever the size.
        foot = at + stem * (size / grow * 0.64 - size)
        which = rand.randrange(4) if grow == 1 and i % 3 else 4 + rand.randrange(4)
        left, right, low, high = cell(256 * (which % 4), 256 * (which // 4), trim=0.08)
        # A card that stands for many is lit like all of them together, or the
        # cushion would get dark and light patches.
        lit = (out + loose() * 0.16 / grow**2).normalized()
        growth.add([foot - side, foot + side, foot + side + stem * size, foot - side + stem * size],
                   [lit, lit, lit, lit], [(left, low), (right, low), (right, high), (left, high)], [(0, 1, 2, 3)], both_sides=True)
    for i in range(stars):
        at, out, part = spot(i, stars)
        many = grow > 1 or i % 2
        size = (0.034 if many else 0.02) * rand.uniform(0.75, 1.25) * (1 - 0.3 * part**3) * grow
        face = (out + loose() * 0.3 / grow).normalized()
        across = face.cross(loose()).normalized() * size
        along = face.cross(across)
        middle = at + out * rand.uniform(0.012, 0.022 if many else 0.034)
        left, right, low, high = cell(512 + 256 * rand.randrange(2), 512 + 256 * (1 if many else 0))
        lit = (out + loose() * 0.24 / grow**2).normalized()
        growth.add([middle - across - along, middle + across - along, middle + across + along, middle - across + along],
                   [lit] * 4, [(left, low), (right, low), (right, high), (left, high)], [(0, 1, 2, 3)])
    return growth.piece("moss", material)


def moss():
    load("moss_01")
    material = moss_material()
    rows = [
        [
            moss_cushion(material, seed, 9, 22, 1050, 700, 1.0),
            moss_cushion(material, seed, 6, 18, 340, 270, 1.5),
            moss_cushion(material, seed, 5, 15, 175, 145, 1.85),
            moss_cushion(material, seed, 4, 12, 90, 80, 2.3),
            moss_cushion(material, seed, 3, 10, 38, 34, 3.2),
        ]
        for seed in range(4)
    ]
    # Found by looking: the camera moved in small steps over a tank with nothing
    # but moss, and no change from one to the next showed. See engine/SPEED.md.
    export("moss", rows, 1024, cutout=True, one_sided=True, losses=(0.0024, 0.0037, 0.0068, 0.016))


BLADES = 8


def grass_material():
    """Eight blades side by side, from the long blades in the scan."""
    color, other = picture("_diff"), picture("_arm")
    high, wide = 1024, 64
    size = color.shape[0] / 480
    strips = []
    for x0, x1 in ((443.5, 448.0), (455.5, 460.0)):
        strip = color[int(285 * size) : int(470 * size), int(x0 * size) : int(x1 * size)]
        rows, columns = np.mgrid[0:high, 0:wide]
        strips.append(sample(np.ascontiguousarray(strip), columns / wide * (strip.shape[1] - 1.01), rows / high * (strip.shape[0] - 1.01)))
    tints = ((98, 138, 50), (84, 126, 46), (112, 148, 54), (90, 134, 58), (76, 116, 42), (122, 150, 60), (102, 142, 46), (158, 148, 84))
    sheet = np.zeros((high, wide * BLADES, 3), dtype=np.float32)
    rough = np.random.default_rng(5)
    down = np.linspace(1, 0, high)[:, None]
    across = np.linspace(-1, 1, wide)[None, :]
    for i, tint in enumerate(tints):
        light = to_light(strips[i % 2])
        shape = light.mean(2, keepdims=True) / light.mean()
        base = to_light(np.array(tint) / 255.0)
        # Pale at the foot, fresh in the middle, a little dry at the very tip.
        pale, dry = to_light(np.array((150, 156, 92)) / 255.0), to_light(np.array((150, 140, 70)) / 255.0)
        foot, tip = (1 - ramp(down, 0.0, 0.16))[..., None] * 0.6, ramp(down, 0.93, 1.0)[..., None] * 0.6
        blade = base * (1 - foot - tip) + pale * foot + dry * tip
        fibres = blur(rough.normal(0, 1, (1, wide)).repeat(3, 0), 1)[1:2] * 0.22
        long = blur(rough.normal(0, 1, (high, wide)), 6) * 0.7
        rib = np.exp(-((across / 0.1) ** 2)) * 0.28
        light = blade * (0.55 + 0.45 * np.clip(shape, 0.5, 1.6)) * (1 + fibres + long + rib)[..., None] * (0.62 + 0.5 * ramp(down, 0.0, 0.5))[..., None]
        sheet[:, i * wide : (i + 1) * wide] = from_light(light)
    # A blade is folded along its middle, with fine ribs beside it.
    lean = np.tile(np.clip(across * 1.6, -1, 1) * 0.42 + np.sin(across * 20) * 0.1, (high, BLADES))
    slope = np.dstack([lean, np.zeros_like(lean), np.ones_like(lean)])
    slope /= np.linalg.norm(slope, axis=2, keepdims=True)
    return leaf_material("grass", sheet, np.ones(sheet.shape[:2], dtype=np.float32), slope * 0.5 + 0.5, np.full(sheet.shape[:2], 0.6))


def grass_clump(material, seed, blades, bends, wider):
    """Several tufts of arching blades. Fewer blades are a sample of the same ones."""
    rand = random.Random(seed + 40)
    tufts = [(0.0, 0.0, 1.0)] + [(rand.uniform(0.05, 0.11) * math.cos(a), rand.uniform(0.05, 0.11) * math.sin(a), rand.uniform(0.6, 0.95)) for a in (k * 1.5 + rand.uniform(-0.4, 0.4) for k in range(4))]
    growth = Growth()
    for i in range(blades):
        # Each blade has its own luck, whatever the number of blades.
        rand = random.Random(seed * 1000 + i)
        x, y, size = tufts[min(int(abs(rand.gauss(0, 1.6))), 4)]
        turn = rand.uniform(0, math.tau)
        out = Vector((math.cos(turn), math.sin(turn), 0))
        foot = Vector((x, y, -0.02)) + out * 0.022 * rand.random() + Vector((rand.gauss(0, 0.008), rand.gauss(0, 0.008), 0))
        old = rand.random()
        length = size * (0.17 + 0.33 * old**0.8)
        lean, curl = rand.uniform(0.05, 0.5), rand.uniform(0.4, 1.6) * (0.5 + 0.5 * old)
        twist = rand.uniform(-0.5, 0.5)
        width = rand.uniform(0.0055, 0.0085) * (0.45 + 0.65 * old) * wider
        column = rand.choice((0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 6)) if rand.random() > 0.05 else 7
        left, right = (column + 0.06) / BLADES, (column + 0.94) / BLADES
        points, normals, uvs, faces = [], [], [], []
        at, across0 = foot.copy(), Vector((-out.y, out.x, 0))
        fine = 6
        spine = []
        for step in range(bends * fine + 1):
            t = step / (bends * fine)
            angle = lean + curl * t**1.25
            along = out * math.sin(angle) + Vector((0, 0, math.cos(angle)))
            if step % fine == 0:
                spine.append((t, at.copy(), along))
            at += along * length / (bends * fine)
        for t, place, along in spine:
            across = (Matrix.Rotation(twist * t, 3, along) @ across0).normalized()
            upper = along.cross(across)
            upper = upper if upper.z > 0 else -upper
            lit = (Vector((0, 0, 0.75)) + out * 0.55 + upper * 0.35).normalized()
            if t < 1:
                part = width * (0.42 + 0.58 * min(t * 2.6, 1)) * (1 - max(t - 0.35, 0) ** 1.6 * 1.1)
                points += [place - across * part, place + across * part]
                # Rounded across, so that the middle and the edges differ.
                normals += [(lit - across * 0.3).normalized(), (lit + across * 0.3).normalized()]
                uvs += [(left, t), (right, t)]
            else:
                points.append(place)
                normals.append(lit)
                uvs.append(((left + right) / 2, 0.995))
        for k in range(bends - 1):
            faces.append((2 * k, 2 * k + 1, 2 * k + 3, 2 * k + 2))
        faces.append((2 * bends - 2, 2 * bends - 1, 2 * bends))
        growth.add(points, normals, uvs, faces, both_sides=True)
    return growth.piece("grass", material)


def grass():
    load("grass_bermuda_01")
    material = grass_material()
    rows = [
        [grass_clump(material, seed, 83, 5, 1.08), grass_clump(material, seed, 52, 3, 1.25), grass_clump(material, seed, 25, 2, 1.65)]
        for seed in range(5)
    ]
    export("grass", rows, 1024, cutout=True, one_sided=True)


# Leaves and petals as bent strips


def even(vectors):
    return vectors / np.maximum(np.linalg.norm(vectors, axis=-1, keepdims=True), 1e-9)


def leaf(growth, foot, toward, face, length, wide, shape, area, bends, droop=0.7, fold=0.3, turn=0.0, stalk=0.0, tone=(1, 1, 1), across=1, ripple=0.0, cup=0.0, start=0.0, light=0.0):
    """A leaf that grows from `foot`, first `toward` and then bending down.
    `face` is where its upper side looks. `shape` gives its half width along its
    length, `area` its place in the picture: middle, half width, foot and tip.
    Both sides have the normals of the upper one, as light shines through, and
    `light` turns them towards the sky."""
    foot, toward, face = (np.asarray(v, dtype=float) for v in (foot, toward, face))
    toward = even(toward)
    side = np.cross(toward, face)
    if np.linalg.norm(side) < 1e-3:
        side = np.cross(toward, (0.3, 1.0, 0.2))
    side = even(side)
    up = np.cross(side, toward)
    along = [start + (1 - start) * (i / bends) ** 0.9 for i in range(bends + 1)]
    if stalk:
        along = [-stalk, *along]
    lanes = [i / across for i in range(-across, across + 1)] if across else [-1, 1]
    points, normals, uvs, tones = [], [], [], []
    at, last = foot, along[0]
    middle, reach, low, high = area
    for t in along:
        # The middle of this step decides where it goes.
        bend = droop * max((t + last) / 2 + stalk, 0) ** 1.15
        at = at + (toward * math.cos(bend) - up * math.sin(bend)) * (t - last) * length
        last = t
        bend = droop * max(t + stalk, 0) ** 1.15
        ahead = toward * math.cos(bend) - up * math.sin(bend)
        out = np.cross(side, ahead)
        spin = turn * max(t, 0)
        right, out = side * math.cos(spin) + out * math.sin(spin), out * math.cos(spin) - side * math.sin(spin)
        half_wide = max(shape(t), 0.0) if t >= 0 else 0.0
        thin = 0.05
        for lane in lanes:
            open_ = fold * (1 - 0.5 * max(t, 0))
            spread = lane * max(half_wide, thin if t < 0.98 else 0.0) * wide
            lift = abs(spread) * math.sin(open_) + cup * wide * lane * lane * half_wide
            if ripple and abs(lane) == 1:
                lift += ripple * wide * half_wide * math.sin(t * 19 + lane * 1.3 + length * 300)
            points.append(tuple(at + right * spread * math.cos(open_) + out * lift))
            tilt = math.copysign(open_ + cup * abs(lane), lane) if lane else 0.0
            normals.append(tuple(even(out * math.cos(tilt) - right * math.sin(tilt) + (0, 0, light))))
            uvs.append((middle + lane * max(half_wide, thin * 0.6) * reach, low + (high - low) * min(max(t, 0.0), 1.0)))
            tones.append(tone)
    n = len(lanes)
    faces = [(j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i) for j in range(len(along) - 1) for i in range(n - 1)]
    growth.add(points, normals, uvs, faces, both_sides=True, tones=tones)


def ovate(t):
    """Broad and rounded at the foot, with a drawn out tip."""
    return 1.62 * max(t, 0) ** 0.62 * max(1 - t, 0) ** 1.02 * (1 + 0.25 * math.sin(math.pi * t))


def pressed(pictures, mask, spine, shape, wide, high, fill=0.92):
    """A scanned leaf laid out straight and upright in the wanted shape.
    `spine` holds its foot, a place halfway and its tip, from 0 to 1."""
    size = mask.shape[0]
    foot, middle, tip = (np.array(p) * size for p in spine)
    t = np.linspace(0.015, 0.985, 200)[:, None]
    line = foot * (1 - t) ** 2 + 2 * t * (1 - t) * (2 * middle - (foot + tip) / 2) + tip * t * t
    ahead = even(np.gradient(line, axis=0))
    right = np.stack([-ahead[:, 1], ahead[:, 0]], 1)
    reaches = []
    for sign in (-1, 1):
        steps = np.arange(0, size * 0.16)
        spots = (line[:, None] + sign * right[:, None] * steps[None, :, None]).astype(int).clip(0, size - 1)
        inside = mask[spots[..., 1], spots[..., 0]] > 0.5
        reach = np.where(inside.all(1), len(steps), np.argmin(inside, axis=1)).astype(np.float32)
        reaches.append(blur(np.maximum(reach, 3)[None], 3)[0])
    rows, columns = np.mgrid[0:high, 0:wide]
    t = 1 - (rows + 0.5) / high
    width = np.array([shape(v) for v in 1 - (np.arange(high) + 0.5) / high])[:, None]
    over = (columns + 0.5 - wide / 2) / (wide / 2 * fill) / np.maximum(width, 0.02)
    # Beyond its edge the leaf's own colour goes on.
    over = np.clip(over, -0.94, 0.94)
    place = np.clip(t, 0.02, 0.98) * 199
    pick = lambda values: np.interp(place, np.arange(200), values)
    reach = np.where(over < 0, pick(reaches[0]), pick(reaches[1]))
    x = pick(line[:, 0]) + pick(right[:, 0]) * over * reach
    y = pick(line[:, 1]) + pick(right[:, 1]) * over * reach
    color, normal = (sample(p, x, y) for p in pictures)
    slope = normal * 2 - 1
    # The picture's y goes down and the bumps' goes up.
    ax, ay = pick(ahead[:, 0]), -pick(ahead[:, 1])
    turned = np.stack([slope[..., 0] * ay - slope[..., 1] * ax, slope[..., 0] * ax + slope[..., 1] * ay, slope[..., 2]], 2)
    return color.astype(np.float32), (even(turned) * 0.5 + 0.5).astype(np.float32)


# Three large leaves of the anthurium scan that are whole.
PRESSED = (((0.118, 0.886), (0.42, 0.857), (0.716, 0.884)), ((0.505, 0.160), (0.74, 0.139), (0.978, 0.157)), ((0.900, 0.890), (0.868, 0.66), (0.846, 0.42)))


def toned(color, wanted, contrast=1.0, strength=1.0):
    """Moves a picture's usual colour to the wanted one (0 to 255)."""
    light = to_light(color)
    usual = light.mean((0, 1))
    grey = light.mean(2, keepdims=True) / usual.mean()
    light = light / usual * grey ** (contrast - 1)
    return from_light(light * (usual * (1 - strength) + to_light(np.array(wanted) / 255.0) * strength)).astype(np.float32)


def noise(points, seed):
    """Smooth random values from -1 to 1 in space, one hill per unit."""
    cell_ = np.floor(points).astype(np.int64)
    part = points - cell_
    part = part * part * (3 - 2 * part)
    total = np.zeros(len(points))
    for corner in range(8):
        add = np.array([corner & 1, corner >> 1 & 1, corner >> 2 & 1])
        x, y, z = (cell_ + add).T
        mixed = (x * 73856093 ^ y * 19349663 ^ z * 83492791 ^ seed * 2654435761) & 0xFFFFFFFF
        mixed = (mixed ^ mixed >> 13) * 1274126177 & 0xFFFFFFFF
        value = ((mixed ^ mixed >> 16) & 0xFFFF) / 32767.5 - 1
        total += value * np.prod(np.where(add == 1, part, 1 - part), axis=1)
    return total


# Wood: limbs that flow into each other


def through(corners, step):
    """A smooth line through the corners, with points at equal distances."""
    corners = np.asarray(corners, dtype=float)
    ends = np.vstack([2 * corners[0] - corners[1], corners, 2 * corners[-1] - corners[-2]])
    t = np.linspace(0, 1, 24, endpoint=False)[:, None]
    parts = []
    for a, b, c, d in zip(ends, ends[1:], ends[2:], ends[3:]):
        parts.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t**2 + (3 * b - a - 3 * c + d) * t**3))
    line = np.vstack([*parts, corners[-1:]])
    return evenly(line, step)


def evenly(line, step):
    far = np.concatenate([[0], np.linalg.norm(np.diff(line, axis=0), axis=1).cumsum()])
    count = max(int(round(far[-1] / step)), 3)
    return np.stack([np.interp(np.linspace(0, far[-1], count + 1), far, line[:, i]) for i in range(3)], 1)


class Limb:
    """A crooked, tapering, fluted piece of wood along a line."""

    def __init__(self, corners, thick, seed, crook=0.0, flutes=(), parent=None, step=0.03, knobs=0.1, blend=1.1):
        line = through(corners, step)
        count = len(line)
        far = np.linspace(0, 1, count) * np.linalg.norm(np.diff(line, axis=0), axis=1).sum()
        for wave, size in ((0.6, 1.0), (0.26, 0.5), (0.12, 0.2)):
            sway = np.stack([noise(np.stack([far / wave, np.full(count, 7.3 * i), np.zeros(count)], 1), seed + i) for i in range(3)], 1)
            line = line + sway * crook * size * ramp(far, 0.0, 0.3)[:, None]
        self.line = evenly(line, step)
        count = len(self.line)
        self.far = np.concatenate([[0], np.linalg.norm(np.diff(self.line, axis=0), axis=1).cumsum()])
        share = self.far / self.far[-1]
        thick = np.interp(share, np.linspace(0, 1, len(thick)), thick)
        thick = np.convolve(np.pad(thick, 3, mode="edge"), np.ones(7) / 7, mode="valid")
        bumps = noise(np.stack([self.far / 0.16, np.full(count, 3.1), np.zeros(count)], 1), seed + 9)
        self.wanted = (np.linspace(0, 1, count), thick)
        # It ends in a rounded point.
        left = np.clip((self.far[-1] - self.far) / max(self.far[-1] * 0.12, 1e-6), 0, 1)
        self.thick = np.maximum(thick * (1 + knobs * bumps) * np.sqrt(1 - (1 - left) ** 2), 0.0004)
        self.ahead = even(np.gradient(self.line, axis=0))
        side = even(np.cross(self.ahead[0], (0.31, 0.87, 0.21)))
        sides = []
        for ahead in self.ahead:
            side = even(side - ahead * side.dot(ahead))
            sides.append(side)
        self.side = np.array(sides)
        self.other = np.cross(self.ahead, self.side)
        self.flutes, self.parent, self.seed = flutes, parent, seed
        self.blend = blend * self.thick[0]
        reach = self.thick.max() * 1.5
        self.low, self.high = self.line.min(0) - reach, self.line.max(0) + reach

    def grooves(self, around, far):
        """How much further out the wood is at each angle, as a share of its thickness."""
        total = 0
        for count, size, phase, twist, foot in self.flutes:
            total = total + size * (1 + foot * np.exp(-far / 0.35)) * np.cos(count * (around + twist * far) + phase)
        return total

    def distance(self, points, bumps=None):
        """How far points are outside of this limb. Thin wood has smaller bumps."""
        gap = np.linalg.norm(np.maximum(np.maximum(self.low - points, points - self.high), 0), axis=1)
        found = gap + 0.3
        near = np.flatnonzero(gap < 0.1)
        if not len(near):
            return found
        at = points[near]
        start, step = self.line[:-1], np.diff(self.line, axis=0)
        part = np.clip(((at[:, None] - start) * step).sum(2) / (step * step).sum(1), 0, 1)
        away = ((at[:, None] - start - part[..., None] * step) ** 2).sum(2)
        which = away.argmin(1)
        rows = np.arange(len(at))
        part = part[rows, which]
        mix = lambda values: values[which] + (values[which + 1] - values[which]) * (part if values.ndim == 1 else part[:, None])
        out = at - mix(self.line)
        around = np.arctan2((out * mix(self.other)).sum(1), (out * mix(self.side)).sum(1))
        found[near] = np.sqrt(away[rows, which]) - mix(self.thick) * (1 + self.grooves(around, mix(self.far)))
        if bumps is not None:
            found[near] -= bumps[near] * np.minimum(mix(self.thick) / 0.09, 1)
        return found

    def spot(self, share):
        i = min(int(share * (len(self.line) - 1)), len(self.line) - 1)
        return self.line[i], self.ahead[i], self.thick[i]


class Wood:
    """Limbs that are joined smoothly, each after the one it grows from."""

    def __init__(self, rough=0.012, seed=0):
        self.limbs, self.rough, self.seed = [], rough, seed

    def add(self, *how, **more):
        self.limbs.append(Limb(*how, **more))
        return self.limbs[-1]

    def distances(self, points):
        bumps = self.bumps(points)
        return np.stack([limb.distance(points, bumps) for limb in self.limbs])

    def bumps(self, points):
        return self.rough * (noise(points / 0.11, self.seed + 40) + 0.5 * noise(points / 0.05, self.seed + 41))

    def surface(self, points, which=None):
        """How far points are outside of the whole. The skin of limb `which` dips
        just under that of others where those are nearer."""
        each = self.distances(points)
        total = each[0]
        for limb, own in zip(self.limbs[1:], each[1:]):
            near = np.maximum(limb.blend - np.abs(total - own), 0) / limb.blend
            total = np.minimum(total, own) - near * near * limb.blend / 4
        if which is not None and len(each) > 1:
            others = np.delete(each, which, axis=0).min(0)
            total = total + min(0.007, self.limbs[which].thick[0] * 0.15) * np.clip((each[which] - others) / 0.03, 0, 1)
        return total

    def slope(self, points, which, step=0.004):
        total = np.zeros_like(points)
        for way in np.array([(1, -1, -1), (-1, -1, 1), (-1, 1, -1), (1, 1, 1)]):
            total += way * self.surface(points + way * step, which)[:, None]
        return even(total)

    def skin(self, growth, which, sides, stretch, tiles=1, tint=None):
        limb = self.limbs[which]
        rings = spaced(limb, sides, stretch)
        parent = limb.parent
        points, uvs, faces = tube(limb, rings, sides, tiles)
        if parent is not None:
            deep = parent.distance(points).reshape(len(rings), -1).max(1)
            hidden = np.flatnonzero(deep < -0.012)
            first = min(hidden[-1] if len(hidden) else 0, len(rings) - 3)
            rings = rings[first:]
            points, uvs, faces = tube(limb, rings, sides, tiles)
        size = np.repeat(limb.thick[rings], sides + 1) * 0.5 + 0.002
        for _ in range(4):
            off = np.clip(self.surface(points, which), -size, size)
            points = points - self.slope(points, which) * off[:, None]
        normals = self.slope(points, which, 0.007)
        # The tip is a point.
        around = np.arctan2(((points - np.repeat(limb.line[rings], sides + 1, axis=0)) * np.repeat(limb.other[rings], sides + 1, axis=0)).sum(1),
                            ((points - np.repeat(limb.line[rings], sides + 1, axis=0)) * np.repeat(limb.side[rings], sides + 1, axis=0)).sum(1))
        deep = limb.grooves(around, np.repeat(limb.far[rings], sides + 1)) + self.bumps(points) / np.maximum(size * 2, 0.02)
        shade = np.clip(0.86 + deep * 1.3, 0.45, 1.0)
        growth.add(*(list(map(tuple, v)) for v in (points, normals, uvs)), faces, tones=list(map(tuple, tint(points, normals, shade))))


def spaced(limb, sides, stretch):
    """Which places along a limb get a ring of points: closer where it is thin."""
    rings, at = [0], 0.0
    for i in range(1, len(limb.line)):
        if limb.far[i] - at >= stretch * math.tau * limb.thick[i] / sides or i == len(limb.line) - 1:
            rings.append(i)
            at = limb.far[i]
    return np.array(rings)


def tube(limb, rings, sides, tiles):
    turn = np.linspace(0, math.tau, sides + 1)
    line, side, other, thick, far = limb.line[rings], limb.side[rings], limb.other[rings], limb.thick[rings], limb.far[rings]
    grooves = limb.grooves(turn[None], far[:, None]) + np.zeros((len(rings), sides + 1))
    reach = thick[:, None] * (1 + grooves)
    points = line[:, None] + (side[:, None] * np.cos(turn)[None, :, None] + other[:, None] * np.sin(turn)[None, :, None]) * reach[..., None]
    # The picture keeps its shape: it repeats sooner where the limb is thin.
    long = np.maximum(math.tau * thick / tiles, 0.3)
    up = np.concatenate([[0], np.cumsum(np.diff(far) / ((long[1:] + long[:-1]) / 2))])
    uvs = np.stack([np.broadcast_to(turn / math.tau * tiles + limb.seed * 0.37 % 1, grooves.shape), np.broadcast_to(up[:, None] + limb.seed * 0.61 % 1, (len(rings), sides + 1))], 2)
    n = sides + 1
    faces = [(j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i) for j in range(len(rings) - 1) for i in range(sides)]
    return points.reshape(-1, 3), uvs.reshape(-1, 2), faces


def twig(growth, limb, sides, stretch, tone):
    """The same for thin wood, which just sticks in what it grows from."""
    rings = spaced(limb, sides, stretch)
    points, uvs, faces = tube(limb, rings, sides, 1)
    normals = even(points - np.repeat(limb.line[rings], sides + 1, axis=0))
    growth.add(list(map(tuple, points)), list(map(tuple, normals)), list(map(tuple, uvs)), faces, tones=[tone] * len(points))


def wander(rand, at, toward, length, steps, wild, lift=0.0):
    """Corners of a crooked way that starts at `at`."""
    corners, toward = [np.asarray(at, dtype=float)], even(np.asarray(toward, dtype=float))
    for _ in range(steps):
        toward = even(toward + np.array([rand.gauss(0, wild), rand.gauss(0, wild), rand.gauss(0, wild) + lift]))
        corners.append(corners[-1] + toward * length / steps)
    return corners


def sideways(rand, ahead):
    """A random direction square to another."""
    way = np.array([rand.gauss(0, 1) for _ in range(3)])
    return even(way - ahead * way.dot(ahead))


# The old tree


def bark_material():
    color, normal, other = (half(texture("bark_brown_02", kind)) for kind in ("color", "normal", "arm"))
    # The scan has pale and mossy stripes: only the fine structure is kept.
    light = to_light(color)
    wide = np.stack([blur(np.pad(light[..., i], 90, mode="wrap"), 60)[90:-90, 90:-90] for i in range(3)], 2)
    fine = light / np.maximum(wide, 1e-3)
    grey = fine.mean(2, keepdims=True)
    base = to_light(np.array((104, 74, 50)) / 255.0)
    keep = 0.45 * wide / wide.mean((0, 1)) + 0.55
    light = base * (0.75 * grey + 0.25 * fine) ** 1.25 * keep
    return leaf_material("bark", from_light(light).astype(np.float32), np.ones(color.shape[:2], dtype=np.float32), normal, np.clip(other[..., 1], 0.6, 0.95), one_sided=True, coarse=True)


LEAF_WIDE, LEAF_HIGH = 240, 512


def tree_leaves():
    """Four leaves side by side and a strip for moss."""
    load("anthurium_botany_01")
    color, normal, mask = picture("_diff"), picture("_nor"), used(2048)
    sheet, bumps = np.zeros((LEAF_HIGH, 1024, 3), dtype=np.float32), np.zeros((LEAF_HIGH, 1024, 3), dtype=np.float32)
    bumps[...] = (0.5, 0.5, 1)
    wishes = ((94, 146, 44), (78, 130, 40), (112, 158, 48), (138, 178, 58))
    for i, wish in enumerate(wishes):
        part, relief = pressed((color, normal), mask, PRESSED[i % 3], ovate, LEAF_WIDE, LEAF_HIGH)
        part = toned(part, wish, contrast=1.15)
        over = np.abs(np.linspace(-1, 1, LEAF_WIDE))[None, :]
        vein = np.exp(-((over / 0.022) ** 2)) * np.linspace(0.9, 0.35, LEAF_HIGH)[::-1, None]
        part = part * (1 - vein[..., None] * 0.6) + np.array((0.72, 0.82, 0.42)) * vein[..., None] * 0.6
        sheet[:, i * LEAF_WIDE : (i + 1) * LEAF_WIDE], bumps[:, i * LEAF_WIDE : (i + 1) * LEAF_WIDE] = part, relief
    up = np.linspace(1, 0, LEAF_HIGH)[:, None, None]
    sheet[:, 960:] = np.array((0.24, 0.36, 0.08)) * (1 - up) + np.array((0.66, 0.80, 0.24)) * up
    rough = np.full(sheet.shape[:2], 0.36, dtype=np.float32) + 0.12 * (1 - sheet[..., 1])
    rough[:, 960:] = 0.85
    return leaf_material("leaves", sheet, np.ones(sheet.shape[:2], dtype=np.float32), bumps, rough, one_sided=True, smooth=0.3, coarse=True)


def leaf_area(which, sheet=1024):
    return ((which + 0.5) * LEAF_WIDE / sheet, LEAF_WIDE / 2 * 0.92 / sheet, 0.004, 0.996)


# Where the picture of one moss leaf is: middle, half width, foot and tip.
MOSS_STRIP = (992 / 1024, 10 / 1024, 0.1, 0.95)


def moss_tuft(growth, rand, at, out, size, blades, strip=MOSS_STRIP, tint=1.0):
    """A few pointed leaves around one spot."""
    first = sideways(rand, out)
    second = np.cross(out, first)
    tone = rand.uniform(0.62, 1.0) * np.array((rand.uniform(0.84, 1.0), 1, 0.8)) * tint
    middle, reach, low, high = strip
    for i in range(blades):
        turn = (i + rand.uniform(-0.3, 0.3)) * math.tau / blades
        way = first * math.cos(turn) + second * math.sin(turn)
        tip = at + (out * rand.uniform(0.4, 0.9) + way * rand.uniform(0.4, 0.9)) * size
        side = np.cross(out, way) * size * 0.23
        lit = even(out + way * 0.35)
        points = [tuple(at - side + way * size * 0.05), tuple(at + side + way * size * 0.05), tuple(tip)]
        growth.add(points, [tuple(lit)] * 3, [(middle - reach, low), (middle + reach, low), (middle, high)], [(0, 1, 2)], both_sides=True,
                   tones=[tuple(tone * 0.55), tuple(tone * 0.55), tuple(tone)])


class Tree:
    """Everything about a tree but its triangles, so that its simpler copies
    are the same tree."""

    def __init__(self, seed, trunk, limbs, roots, bushy=1.08):
        rand = self.rand = random.Random(seed)
        self.wood = Wood(0.011, seed)
        self.twigs, self.leaves = [], []
        flutes = [(3, 0.09, rand.uniform(0, 6), 1.1, 1.2), (5, 0.07, rand.uniform(0, 6), 1.5, 1.5), (8, 0.035, rand.uniform(0, 6), 1.8, 0.8)]
        corners, thick = trunk
        self.trunk = self.wood.add(corners, thick, seed, crook=0.05, flutes=flutes, knobs=0.12)
        for i in range(roots):
            turn = (i + rand.uniform(-0.3, 0.3)) * math.tau / roots
            self.root(turn, rand.uniform(0.7, 1.15), rand.uniform(0.085, 0.125))
        mains = []
        for share, corners, thick in limbs:
            at, ahead, _ = self.trunk.spot(share)
            flutes = [(2, 0.12, rand.uniform(0, 6), 2.5, 0), (5, 0.07, rand.uniform(0, 6), 3.0, 0)]
            mains.append(self.wood.add([at, *corners], thick, rand.randrange(999), crook=0.07, flutes=flutes, parent=self.trunk, knobs=0.2))
        mains.append(self.trunk)
        for main in mains:
            whole_ = main.far[-1]
            count = max(int(whole_ * 4.2 * bushy), 3)
            for i in range(count):
                share = (0.62 if main is self.trunk else 0.28) + (0.95 - (0.62 if main is self.trunk else 0.28)) * (i + rand.random() * 0.7) / count
                at, ahead, thick = main.spot(share)
                away = even(ahead * 0.55 + sideways(rand, ahead) * np.array((1, 1, 0.7)) + (0, 0, 0.25))
                long = rand.uniform(0.3, 0.62) * (1.15 - 0.4 * share)
                branch = self.wood.add(wander(rand, at, away, long, 4, 0.38, 0.03), [min(thick * 0.6, 0.045), 0.022, 0.012, 0.007], rand.randrange(999), crook=0.04, flutes=[(3, 0.1, 0, 3, 0)], parent=main, step=0.02, knobs=0.22)
                self.dress(branch, bushy)
            self.dress(main, bushy * 0.6, 0.9)
        rand.shuffle(self.leaves)

    def root(self, turn, long, thick):
        rand = self.rand
        out = np.array((math.cos(turn), math.sin(turn), 0))
        side = np.array((-out[1], out[0], 0))
        at = self.trunk.line[0] * (1, 1, 0)
        sway = rand.uniform(-0.25, 0.25)
        corners = [at + out * 0.05 + (0, 0, 0.42), at + out * 0.2 + (0, 0, 0.17)]
        for part, z in ((0.45, 0.045), (0.7, 0.02), (0.88, -0.045), (1.0, -0.15)):
            corners.append(at + out * (0.2 + (long - 0.2) * part) + side * (sway * part**1.5 + rand.uniform(-0.06, 0.06)) + (0, 0, z))
        self.wood.add(corners, [thick, thick * 1.05, thick * 0.8, thick * 0.55, thick * 0.35, thick * 0.2], rand.randrange(999), crook=0.05,
                      flutes=[(2, 0.14, rand.uniform(0, 6), 2, 0), (5, 0.06, 1, 2, 0)], parent=self.trunk, knobs=0.22, blend=1.5)

    def dress(self, branch, bushy, start=0.35):
        """Twigs with leaves along a branch, and one that carries on from its end."""
        rand = self.rand
        count = max(int(branch.far[-1] * (1 - start) * 9 * bushy), 1)
        for i in range(count + 1):
            share = 1.0 if i == count else start + (1 - start) * (i + rand.random()) / count
            at, ahead, thick = branch.spot(share)
            away = ahead if i == count else even(ahead * 0.6 + sideways(rand, ahead) + (0, 0, 0.1))
            long = rand.uniform(0.1, 0.24)
            shoot = Limb(wander(rand, at, away, long, 3, 0.25, -0.08), [min(thick * 0.8, 0.011), 0.007, 0.004], rand.randrange(999), step=0.02)
            self.twigs.append(shoot)
            pairs = max(int(long / 0.055), 2)
            for k in range(pairs + 1):
                part = 1.0 if k == pairs else 0.25 + 0.75 * k / pairs
                spot, ahead, _ = shoot.spot(part)
                side = even(np.cross(ahead, (0, 0, 1)) + 1e-3) * (1 if k % 2 else -1)
                toward = ahead * 0.9 if k == pairs else ahead * 0.5 + side * 0.9
                toward = even(toward + (0, 0, rand.uniform(-0.45, 0.15)) + np.array([rand.gauss(0, 0.2) for _ in range(3)]))
                face = even(np.array((rand.gauss(0, 0.32), rand.gauss(0, 0.32) - 0.12, 1.0)))
                young = part == 1.0 and rand.random() < 0.55
                size = rand.uniform(0.15, 0.21) if young else rand.uniform(0.19, 0.31)
                self.leaves.append((spot, toward, face, size, 3 if young else rand.choice((0, 0, 1, 1, 2)), rand.uniform(0.7, 1.3), rand.uniform(-0.5, 0.5), rand.uniform(0.74, 1.0)))

    def grow(self, bark, green, level):
        """The tree with fewer triangles for each level."""
        wood = Growth()

        def tint(points, normals, shade):
            # Damp and green low down and on top, dark underneath.
            damp = ramp(mossy(points) + 0.35 * normals[:, 2], 0.1, 0.5) * 0.9 + 0.25 * np.clip(normals[:, 2], 0, 1)
            shade = shade * (0.8 + 0.2 * np.clip(normals[:, 2] + 0.6, 0, 1)) * (0.6 + 0.4 * ramp(points[:, 2], -0.12, 0.12))
            return shade[:, None] * (1 - damp[:, None] * np.clip(np.array((0.45, 0.08, 0.6)), 0, 1))

        for i, limb in enumerate(self.wood.limbs):
            thick = limb.thick[: len(limb.thick) // 2].mean()
            sides = [8, 5, 3][level] if thick < 0.045 else [14, 8, 5][level] if thick < 0.13 else [30, 16, 8][level]
            self.wood.skin(wood, i, sides, [1.7, 2.2, 3.4][level], 2 if thick >= 0.13 else 1, tint)
        for shoot in self.twigs:
            twig(wood, shoot, [5, 3, 3][level], [6, 12, 40][level], (0.62, 0.7, 0.45))
        leaves = Growth()
        share, grow = [(1, 1), (0.8, 1.1), (0.42, 1.5)][level]
        for at, toward, face, size, which, droop, turn, tone in self.leaves[: int(len(self.leaves) * share)]:
            leaf(leaves, at, toward, face, size * grow, size * grow * 0.27, ovate, leaf_area(which), [6, 3, 2][level], droop=droop, fold=0.38 if level < 2 else 0.0,
                 turn=turn, stalk=[0.2, 0.14, 0][level], tone=(tone, tone, tone), across=[1, 1, 0][level], ripple=0.07 if level == 0 else 0, light=0.55)
        self.moss(leaves, level)
        return join([wood.piece("bark", bark), leaves.piece("leaves", green)])

    def moss(self, growth, level):
        """Dense patches on top of the roots and the thick limbs."""
        rand = random.Random(4)
        count, blades, size = [(4200, 4, 0.032), (1400, 3, 0.052), (300, 3, 0.062)][level]
        spots, outs = [], []
        for _ in range(count):
            limb = rand.choice(self.wood.limbs[:13])
            at, ahead, thick = limb.spot(rand.random() ** 1.4 * 0.7)
            out = even(sideways(rand, ahead) + (0, 0, 0.6))
            spots.append(at + out * thick)
            outs.append(out)
        spots, outs = np.array(spots), np.array(outs)
        near = mossy(spots) + 0.35 * outs[:, 2] > 0.2
        spots, outs = spots[near], outs[near]
        for _ in range(3):
            spots -= outs * np.clip(self.wood.surface(spots), -0.06, 0.06)[:, None]
        outs = self.wood.slope(spots, None)
        fits = (mossy(spots) + 0.35 * outs[:, 2] > 0.42) & (spots[:, 2] > 0.0) & (np.abs(self.wood.surface(spots)) < 0.01)
        for spot, out in zip(spots[fits], outs[fits]):
            moss_tuft(growth, rand, spot - out * 0.004, even(out + (0, 0, 0.3)), size * rand.uniform(0.6, 1.25), blades)


def mossy(points):
    """Where moss likes to be, from about -1 to 1."""
    return noise(points / 0.24, 77) + 0.3 * noise(points / 0.07, 78) + 0.15


def old_tree():
    green = tree_leaves()
    bark = bark_material()
    trees = [
        # Reaches far to its right.
        Tree(11, ([(0, 0, -0.14), (-0.06, 0.02, 0.3), (0.09, 0.05, 0.72), (-0.08, 0, 1.12), (-0.2, 0.05, 1.5), (-0.02, 0.1, 1.85), (0.12, 0.05, 2.15)], [0.2, 0.16, 0.13, 0.115, 0.08, 0.05, 0.018]), [
            (0.36, [(0.34, -0.14, 1.12), (0.72, -0.02, 1.06), (1.1, -0.2, 1.34), (1.5, -0.08, 1.27), (1.85, -0.16, 1.42)], [0.1, 0.09, 0.07, 0.055, 0.036, 0.014]),
            (0.5, [(-0.36, 0.1, 1.36), (-0.55, -0.06, 1.68), (-0.8, 0.08, 1.8), (-0.88, 0.02, 2.05)], [0.08, 0.065, 0.045, 0.03, 0.012]),
            (0.62, [(0.18, 0.28, 1.52), (0.34, 0.36, 1.82), (0.6, 0.45, 1.95)], [0.065, 0.045, 0.028, 0.012]),
            (0.46, [(-0.24, -0.3, 1.14), (-0.48, -0.42, 1.36), (-0.72, -0.62, 1.34)], [0.065, 0.045, 0.03, 0.012]),
        ], 7),
        # Two stems that wind around each other.
        Tree(23, ([(0, 0, -0.14), (0.08, 0.02, 0.28), (0.16, -0.06, 0.62), (0.04, 0.06, 1.0), (0.2, 0.1, 1.4), (0.12, -0.04, 1.8), (0.26, 0.02, 2.2)], [0.18, 0.15, 0.12, 0.1, 0.08, 0.05, 0.016]), [
            (0.09, [(-0.14, 0.06, 0.42), (-0.1, -0.12, 0.8), (-0.32, 0.0, 1.16), (-0.66, -0.12, 1.3), (-1.1, 0.02, 1.62), (-1.5, -0.14, 1.52)], [0.12, 0.11, 0.095, 0.085, 0.065, 0.04, 0.014]),
            (0.44, [(0.4, -0.16, 1.24), (0.62, -0.1, 1.6), (0.92, -0.26, 1.72)], [0.075, 0.055, 0.035, 0.012]),
            (0.55, [(0.02, 0.36, 1.45), (-0.14, 0.5, 1.8), (-0.4, 0.55, 2.0)], [0.065, 0.045, 0.03, 0.012]),
            (0.66, [(-0.12, -0.1, 1.78), (-0.36, -0.06, 2.1)], [0.055, 0.035, 0.012]),
        ], 6),
        # Leans over the water, with its head hanging down.
        Tree(37, ([(0, 0, -0.14), (0.02, 0.0, 0.25), (0.2, 0.05, 0.6), (0.52, -0.02, 0.92), (0.8, 0.06, 1.3), (1.2, 0.0, 1.52), (1.6, -0.1, 1.36), (1.9, -0.06, 1.05)], [0.21, 0.18, 0.14, 0.12, 0.1, 0.075, 0.045, 0.014]), [
            (0.3, [(0.2, 0.06, 1.1), (-0.06, -0.06, 1.46), (0.04, 0.05, 1.85), (-0.2, 0.0, 2.1)], [0.09, 0.075, 0.055, 0.035, 0.012]),
            (0.46, [(0.68, 0.34, 1.35), (0.86, 0.5, 1.72), (0.7, 0.6, 2.0)], [0.07, 0.05, 0.03, 0.012]),
            (0.55, [(1.0, -0.36, 1.5), (1.24, -0.56, 1.42)], [0.06, 0.035, 0.012]),
            (0.22, [(-0.12, -0.2, 0.86), (-0.42, -0.24, 1.02), (-0.7, -0.4, 0.98)], [0.06, 0.045, 0.028, 0.01]),
        ], 7),
    ]
    rows = [[tree.grow(bark, green, level) for level in range(3)] for tree in trees]
    for tree in trees:
        print("NOTE", len(tree.wood.limbs), "limbs", len(tree.twigs), "twigs", len(tree.leaves), "leaves")
    export("old-tree", rows, 1024, tones=True, packed=True)


# Fallen trunks


# Heights in the trunks' picture: bark, long fibres, rings and moss.
BARK_BAND, FIBRE_BAND, RING_BAND, MOSS_BAND = (0.01, 0.615), (0.635, 0.79), (0.81, 0.93), (0.95, 0.992)


def trunk_material():
    """One picture that goes round the wood, so that a trunk is a single solid piece."""
    color, normal, other = (half(texture("bark_brown_02", kind)) for kind in ("color", "normal", "arm"))
    fine = to_light(color) / np.maximum(np.stack([blur(np.pad(to_light(color)[..., i], 90, mode="wrap"), 60)[90:-90, 90:-90] for i in range(3)], 2), 1e-3)
    grey = fine.mean(2, keepdims=True)
    bark = from_light(to_light(np.array((150, 108, 72)) / 255.0) * (0.75 * grey + 0.25 * fine) ** 1.2)
    sheet, height = np.zeros((1024, 1024, 3), dtype=np.float32), np.zeros((1024, 1024), dtype=np.float32)
    rows, columns = np.mgrid[0:1024, 0:1024]
    v, turn = 1 - (rows + 0.5) / 1024, (columns + 0.5) / 1024 * math.tau
    # On a cylinder, so that it goes round without a seam.
    ring = lambda count, tall, seed: noise(np.stack([np.cos(turn) * count, np.sin(turn) * count, v * tall], 2).reshape(-1, 3), seed).reshape(1024, 1024)
    fibre = 0.5 + 0.22 * ring(9, 8, 1) + 0.24 * ring(28, 10, 2) + 0.2 * ring(75, 16, 3)
    dark, light = to_light(np.array((84, 50, 28)) / 255.0), to_light(np.array((214, 158, 100)) / 255.0)
    fibres = from_light(dark + (light - dark) * np.clip(fibre, 0, 1)[..., None] ** 1.3)
    part = (v - RING_BAND[0]) / (RING_BAND[1] - RING_BAND[0])
    rings = 0.5 + 0.5 * np.sin((part + 0.035 * ring(1.5, 3, 4)) * math.tau * 11)
    crack = ramp(ring(11, 5, 5), 0.38, 0.6)
    ends = np.clip(0.45 + 0.14 * rings + 0.55 * (fibre - 0.5) + 0.2 * ring(4, 14, 6), 0, 1) * (1 - 0.75 * crack)
    end = from_light(dark + (to_light(np.array((206, 156, 104)) / 255.0) - dark) * ends[..., None])
    sheet[:] = np.where((v < 0.625)[..., None], bark, np.where((v < 0.8)[..., None], fibres, end))
    height[:] = np.where(v < 0.8, fibre * 1.6, ends * 1.2)
    up = np.clip((v - MOSS_BAND[0]) / (MOSS_BAND[1] - MOSS_BAND[0]), 0, 1)[..., None]
    sheet[:] = np.where((v > 0.94)[..., None], np.array((0.22, 0.34, 0.07)) * (1 - up) + np.array((0.68, 0.82, 0.25)) * up, sheet)
    down, right = np.gradient(height)
    bumps = even(np.dstack([-right * 5, down * 5, np.ones_like(height)])) * 0.5 + 0.5
    bumps = np.where((v < 0.625)[..., None], normal, np.where((v > 0.94)[..., None], np.array((0.5, 0.5, 1.0)), bumps))
    rough = np.where(v < 0.625, np.clip(other[..., 1], 0.6, 0.95), 0.85)
    return leaf_material("trunk", sheet.astype(np.float32), np.ones((1024, 1024), dtype=np.float32), bumps.astype(np.float32), rough.astype(np.float32), one_sided=True)


def grid(growth, points, uvs, tint, flip=False):
    """A sheet of points, rows by columns, with its last column on its first."""
    points = np.asarray(points, dtype=float)
    down = np.gradient(points, axis=0)
    closed = np.concatenate([points[:, -2:-1], points, points[:, 1:2]], axis=1)
    over = (closed[:, 2:] - closed[:, :-2]) / 2
    normals = np.cross(over, down)
    for row in (0, -1):  # The middle of an end has no width.
        if np.linalg.norm(over[row], axis=1).max() < 1e-6:
            normals[row] = normals[1 if row == 0 else -2].mean(0)
    normals = even(normals) * (-1 if flip else 1)
    rows, columns = points.shape[:2]
    faces = [(j * columns + i, j * columns + i + 1, (j + 1) * columns + i + 1, (j + 1) * columns + i) for j in range(rows - 1) for i in range(columns - 1)]
    if flip:
        faces = [tuple(reversed(face)) for face in faces]
    points, normals = points.reshape(-1, 3), normals.reshape(-1, 3)
    growth.add(list(map(tuple, points)), list(map(tuple, normals)), list(map(tuple, np.asarray(uvs).reshape(-1, 2))), faces, tones=list(map(tuple, tint(points, normals, np.ones(len(points))))))


def there_and_back(up):
    """Along the bark's band and back again, as it doesn't repeat upwards."""
    low, high = BARK_BAND
    return low + (high - low) * (1 - np.abs(np.asarray(up) % 2 - 1))


class Trunk(Wood):
    """Wood with bark whose limbs may end broken instead of in a point."""

    def __init__(self, seed, rough=0.012):
        super().__init__(rough, seed)
        self.breaks, self.holes = {}, []

    def broken(self, limb, start=None, end=None):
        """Lets a limb end in splinters that are up to this long."""
        self.breaks[id(limb)] = (start, end)
        limb.thick = np.interp(limb.far / limb.far[-1], *limb.wanted) * (1 + 0.1 * noise(np.stack([limb.far / 0.16, limb.far * 0 + 3.1, limb.far * 0], 1), limb.seed + 9))
        return limb

    def bark(self, growth, which, sides, stretch, tint, wall=None):
        limb = self.limbs[which]
        start, end = self.breaks.get(id(limb), (None, None))
        rings = spaced(limb, sides, stretch)
        points, _, _ = tube(limb, rings, sides, 1)
        if limb.parent is not None:
            deep = limb.parent.distance(points).reshape(len(rings), -1).max(1)
            hidden = np.flatnonzero(deep < -0.012)
            rings = rings[min(hidden[-1] if len(hidden) else 0, len(rings) - 3) :]
        # Rings where the picture turns back.
        long = np.maximum(math.tau * limb.thick, 0.25) * 0.6
        rise = np.concatenate([[0], np.cumsum(np.diff(limb.far) / ((long[1:] + long[:-1]) / 2))]) + 0.13
        turns = [int(np.argmin(np.abs(rise - k))) for k in range(1, int(rise[-1]) + 1)]
        rings = np.array(sorted({*rings, *(k for k in turns if rings[0] < k < rings[-1])}))
        up = rise[rings]
        for k in turns:
            up[rings == k] = np.round(up[rings == k])
        points, _, _ = tube(limb, rings, sides, 1)
        size = np.repeat(limb.thick[rings], sides + 1) * 0.5 + 0.002
        for _ in range(4):
            off = np.clip(self.surface(points, which), -size, size)
            points = points - self.slope(points, which) * off[:, None]
        shape = (len(rings), sides + 1)
        normals = self.slope(points, which, 0.007)
        for at, way, wide, depth in self.holes:
            out = points - at
            along = out @ way
            away = np.linalg.norm(out - along[:, None] * way, axis=1) / wide
            hit = (along > -wide) & (away < 2.2)
            sink = depth * (1 - ramp(away, 0.45, 1.0)) - 0.02 * np.exp(-(((away - 1.25) / 0.3) ** 2))
            points = points - way * (sink * hit)[:, None]
        points = points.reshape(*shape, 3)
        if self.holes:
            over = np.concatenate([points[:, -2:-1], points, points[:, 1:2]], axis=1)
            bent = even(np.cross(over[:, 2:] - over[:, :-2], np.gradient(points, axis=0)))
            near = np.zeros(len(normals), dtype=bool)
            for at, way, wide, depth in self.holes:
                near |= np.linalg.norm(points.reshape(-1, 3) - at, axis=1) < wide * 3
            normals = np.where(near[:, None], bent.reshape(-1, 3), normals)
        turn = np.linspace(0, math.tau, sides + 1)
        for row, long, sign in ((0, start, -1), (-1, end, 1)):
            if long:
                self.splinter(points, row, long, sign, limb, rings, turn)
        around = np.broadcast_to(turn, shape).ravel()
        deep = limb.grooves(around, np.repeat(limb.far[rings], sides + 1)) + self.bumps(points.reshape(-1, 3)) / np.maximum(size * 2, 0.02)
        for at, way, wide, depth in self.holes:
            deep = deep - 1.2 * ramp(-np.linalg.norm(points.reshape(-1, 3) - (at - way * depth), axis=1) / wide, -1.35, -0.7)
        uvs = np.stack([np.broadcast_to(turn / math.tau + limb.seed * 0.37 % 1, shape), np.broadcast_to(there_and_back(up)[:, None], shape)], 2)
        n = sides + 1
        faces = [(j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i) for j in range(len(rings) - 1) for i in range(sides)]
        flat = points.reshape(-1, 3)
        growth.add(list(map(tuple, flat)), list(map(tuple, normals)), list(map(tuple, uvs.reshape(-1, 2))), faces, tones=list(map(tuple, tint(flat, normals, np.clip(0.86 + deep * 1.3, 0.12, 1.0)))))
        if wall:
            self.inside(growth, points, limb, rings, sides, wall, turn)
        else:
            for row, long, sign in ((0, start, -1), (-1, end, 1)):
                if long:
                    self.face(growth, points[row], limb.ahead[rings[row]] * sign, limb.line[rings[row]], long, sign, limb.seed + sign, turn)

    def splinter(self, points, row, long, sign, limb, rings, turn):
        """Moves the last rings, so that the edge is torn."""
        spot = np.stack([np.cos(turn) * 2.6, np.sin(turn) * 2.6, turn * 0 + 5.5], 1)
        tear = 0.62 * noise(spot, limb.seed + 20 + sign) + 0.4 * noise(spot * 3.1, limb.seed + 21 + sign)
        tear = long * np.clip(tear - 0.1, -0.6, 1)
        ahead = limb.ahead[rings[row]] * sign
        count = max(len(points) // 5, 2)
        for i in range(count):
            at = i if row == 0 else -1 - i
            points[at] += ahead * (tear * (1 - i / count) ** 1.3)[:, None]

    def face(self, growth, rim, ahead, middle, long, sign, seed, turn):
        """The torn wood at an end: a hollow with splinters standing in it."""
        shares = [1.0, 0.94, 0.8, 0.6, 0.38, 0.16, 0.0] if len(turn) > 20 else [1.0, 0.7, 0.3, 0.0]
        middle = rim[:-1].mean(0)
        rows = []
        for share in shares:
            row = middle + (rim - middle) * share
            row = row - ahead * ((rim - middle) @ ahead * share)[:, None] + ahead * ((rim - middle) @ ahead * share**2)[:, None]
            spot = np.stack([np.cos(turn) * share * 4, np.sin(turn) * share * 4, turn * 0], 1)
            rough = noise(spot, seed + 30) + 0.6 * noise(spot * 2.4, seed + 31)
            rows.append(row + ahead * ((rough * 0.4 - 0.45) * long * (1 - share**6))[:, None])
        rows = np.array(rows)
        uvs = np.stack([np.broadcast_to(turn / math.tau, rows.shape[:2]), np.broadcast_to(np.array([RING_BAND[0] + (RING_BAND[1] - RING_BAND[0]) * s for s in shares])[:, None], rows.shape[:2])], 2)

        def tint(points, normals, shade):
            depth = (points - middle) @ ahead / long
            return np.clip(0.72 + depth * 0.45, 0.35, 0.95)[:, None] * np.array((1, 0.96, 0.9))

        grid(growth, rows, uvs, tint, flip=sign < 0)

    def inside(self, growth, points, limb, rings, sides, wall, turn):
        """The inner side of a hollow log and the torn wood between the two."""
        middle = limb.line[rings][:, None]
        out = points - middle
        along = (out * limb.ahead[rings][:, None]).sum(2, keepdims=True) * limb.ahead[rings][:, None]
        out = out - along
        rough = noise(points.reshape(-1, 3) / np.array((0.13, 0.05, 0.05)), limb.seed + 60).reshape(out.shape[:2])
        inner = middle + along + out * (1 - wall * (1 + 0.45 * rough))[..., None]
        for row, sign in ((0, -1), (-1, 1)):
            inner[row] -= limb.ahead[rings[row]] * sign * 0.03
        up = limb.far[rings] / 1.1 % 2
        v = FIBRE_BAND[0] + (FIBRE_BAND[1] - FIBRE_BAND[0]) * (1 - np.abs(up - 1))
        far = np.minimum(limb.far[rings], limb.far[-1] - limb.far[rings])

        def dark(at, normals, shade):
            depth = np.repeat(far, sides + 1)
            return (0.24 + 0.5 * np.exp(-depth / 0.22))[:, None] * np.array((1, 0.94, 0.86))

        grid(growth, inner, np.stack([np.broadcast_to(turn / math.tau * 2, inner.shape[:2]), np.broadcast_to(v[:, None], inner.shape[:2])], 2), dark, flip=True)
        for row, flip in ((0, True), (-1, False)):
            ridge = (points[row] * 0.5 + inner[row] * 0.5) + limb.ahead[rings[row]] * (0.012 * np.sin(turn * 23) * (1 if row else -1))[:, None]
            rim = np.array([points[row], ridge, inner[row]])
            v = np.array([0.98, 0.7, 0.45])
            uvs = np.stack([np.broadcast_to(turn / math.tau * 2, rim.shape[:2]), np.broadcast_to((RING_BAND[0] + (RING_BAND[1] - RING_BAND[0]) * v)[:, None], rim.shape[:2])], 2)
            grid(growth, rim, uvs, lambda at, normals, shade: np.full((len(at), 3), 0.8) * np.array((0.8, 0.8, 0.78)), flip=flip)

    def moss(self, growth, seed, count, blades, size, most, lift=0.6):
        """Cushions on the upper sides, highest in their middle."""
        rand = random.Random(seed)
        spots, outs = [], []
        shares = np.array([limb.far[-1] * limb.thick.mean() for limb in self.limbs])
        for limb in rand.choices(self.limbs, weights=list(shares), k=count):
            start, end = self.breaks.get(id(limb), (0, 0))
            low, high = ((long or 0) * 1.15 / limb.far[-1] + 0.02 for long in (start, end))
            at, ahead, thick = limb.spot(rand.uniform(low, 1 - high))
            out = even(sideways(rand, ahead) + (0, 0, lift))
            spots.append(at + out * thick)
            outs.append(out)
        spots, outs = np.array(spots), np.array(outs)
        for _ in range(3):
            spots -= outs * np.clip(self.surface(spots), -0.05, 0.05)[:, None]
        outs = self.slope(spots, None)
        lush = self.lush(spots, outs)
        fits = (lush > 0.3) & (np.abs(self.surface(spots)) < 0.01)
        for limb in self.limbs:  # Nothing grows where the bark is torn off.
            for row, long, sign in zip((0, -1), self.breaks.get(id(limb), (None, None)), (-1, 1)):
                if long:
                    out = spots - limb.line[row]
                    fits &= (out @ limb.ahead[row] * sign < -1.0 * long) | (np.linalg.norm(out, axis=1) > 2 * (long + limb.thick[row]))
        fits = np.flatnonzero(fits)[:most]
        for i in fits:
            tall = 0.7 + 1.1 * ramp(lush[i], 0.3, 1.1)
            moss_tuft(growth, rand, spots[i] + outs[i] * size * (tall - 1) * 0.4, even(outs[i] + (0, 0, 0.35)), size * tall * rand.uniform(0.75, 1.2), blades, (0.5, 0.01, *MOSS_BAND))

    def lush(self, points, normals):
        return mossy(points * 0.9 + self.seed) + 0.75 * normals[:, 2] - 0.35


def wood_tint(wood, tone):
    def tint(points, normals, shade):
        damp = ramp(wood.lush(points, normals), 0.0, 0.35)[:, None] * 0.95
        patches = 1 + 0.16 * noise(points / 0.3, 3)[:, None]
        under = 0.62 + 0.38 * ramp(normals[:, 2], -0.9, 0.2)
        base = shade[:, None] * under[:, None] * np.array(tone) * patches
        return base * (1 - damp) + shade[:, None] * np.array((0.3, 0.5, 0.12)) * damp

    return tint


def log():
    """A fallen log to walk over, resting on both ends."""
    wood = Trunk(3)
    main = wood.add([(-1.1, 0.03, 0.16), (-0.6, -0.03, 0.25), (0.0, 0.03, 0.3), (0.55, -0.02, 0.27), (1.1, 0.02, 0.17)], [0.17, 0.155, 0.145, 0.15, 0.175], 5, crook=0.035, flutes=[(3, 0.05, 1, 0.8, 0), (7, 0.045, 2, 1.0, 0)], step=0.02, knobs=0.1)
    wood.broken(main, 0.14, 0.2)
    at, ahead, thick = main.spot(0.7)
    stub = wood.add([at, at + (0.1, -0.12, 0.13), at + (0.16, -0.2, 0.27)], [0.07, 0.05, 0.042], 8, flutes=[(4, 0.08, 0, 1, 0)], parent=main, step=0.02)
    wood.broken(stub, None, 0.06)
    at, ahead, thick = main.spot(0.33)
    way = even(np.array((0.1, -1.0, 0.35)))
    wood.holes.append((at + way * thick, way, 0.062, 0.085))
    return wood, (0.72, 0.68, 0.62), None


def hollow():
    wood = Trunk(9)
    main = wood.add([(-0.62, 0.0, 0.19), (-0.1, 0.04, 0.2), (0.62, -0.02, 0.18)], [0.215, 0.2, 0.21], 14, crook=0.02, flutes=[(2, 0.06, 1, 0.5, 0), (5, 0.05, 1, 0.8, 0), (9, 0.03, 2, 1.0, 0)], step=0.02, knobs=0.08)
    wood.broken(main, 0.2, 0.16)
    return wood, (0.7, 0.62, 0.54), 0.24


def stump():
    wood = Trunk(16)
    main = wood.add([(0, 0, -0.14), (0.01, 0, 0.12), (-0.02, 0.01, 0.42)], [0.25, 0.2, 0.185], 4, crook=0.01, flutes=[(3, 0.06, 1, 1, 0.8), (5, 0.07, 2, 1, 1.2), (9, 0.03, 0, 1, 0.5)], step=0.02, knobs=0.08)
    wood.broken(main, None, 0.17)
    rand = random.Random(6)
    for i in range(7):
        turn = (i + rand.uniform(-0.3, 0.3)) * math.tau / 7
        out, side = np.array((math.cos(turn), math.sin(turn), 0)), np.array((-math.sin(turn), math.cos(turn), 0))
        long, thick, sway = rand.uniform(0.45, 0.72), rand.uniform(0.07, 0.1), rand.uniform(-0.2, 0.2)
        corners = [out * 0.04 + (0, 0, 0.3), out * 0.17 + (0, 0, 0.12)] + [out * (0.17 + (long - 0.17) * p) + side * sway * p**1.5 + (0, 0, z) for p, z in ((0.45, 0.035), (0.75, -0.02), (1.0, -0.14))]
        wood.add(corners, [thick, thick, thick * 0.75, thick * 0.45, thick * 0.2], rand.randrange(99), crook=0.04, flutes=[(2, 0.12, i, 2, 0)], parent=main, step=0.02, knobs=0.2, blend=1.5)
    return wood, (0.66, 0.6, 0.54), None


def driftwood():
    """A bare forked branch, washed pale."""
    wood = Trunk(21, rough=0.008)
    wood.lush = lambda points, normals: np.full(len(points), -1.0)
    main = wood.add([(-0.72, -0.08, 0.05), (-0.35, 0.04, 0.09), (0.0, -0.02, 0.17), (0.34, 0.1, 0.2), (0.62, 0.05, 0.32), (0.86, 0.14, 0.38)], [0.066, 0.075, 0.07, 0.052, 0.035, 0.022], 31, crook=0.05, flutes=[(2, 0.16, 0, 3, 0), (5, 0.07, 1, 4, 0)], step=0.015, knobs=0.25)
    wood.broken(main, 0.09, 0.05)
    for share, corners, thick in ((0.42, [(0.24, -0.2, 0.2), (0.42, -0.34, 0.12), (0.7, -0.42, 0.1)], [0.055, 0.045, 0.03, 0.02]), (0.66, [(0.4, 0.2, 0.42), (0.36, 0.26, 0.6)], [0.036, 0.026, 0.015]), (0.2, [(-0.5, 0.2, 0.18), (-0.56, 0.3, 0.3)], [0.034, 0.024, 0.015])):
        at, _, _ = main.spot(share)
        limb = wood.add([at, *corners], thick, int(share * 100), crook=0.05, flutes=[(2, 0.14, 1, 4, 0)], parent=main, step=0.015, knobs=0.25)
        wood.broken(limb, None, 0.035)
    return wood, (0.8, 0.88, 0.98), None


def trunks():
    material = trunk_material()
    rows = []
    for number, model in enumerate((log, hollow, stump, driftwood)):
        wood, tone, wall = model()
        row = []
        for level in range(3):
            growth = Growth()
            tint = wood_tint(wood, tone)
            for i, limb in enumerate(wood.limbs):
                thick = limb.thick.max()
                sides = [44, 20, 10][level] if thick > 0.13 else [18, 9, 5][level]
                wood.bark(growth, i, sides, [1.3, 1.8, 2.6][level], tint, wall if i == 0 else None)
            if model is not driftwood:
                wood.moss(growth, number, [9000, 3000, 800][level], 3, [0.022, 0.04, 0.072][level], [2700, 760, 200][level])
            row.append(growth.piece("trunk", material))
        rows.append(row)
    export("trunks", rows, 1024, tones=True, packed=True)


# Ledges for a waterfall


# How much of the ledges one repeat of the rock picture covers.
ROCK_TILE = 0.85


def ledge_material():
    """Wet, layered rock. It is stored lighter than it is, so that the moss on
    it can be made of the same picture."""
    color, normal, other = (half(texture("mossy_rock", kind)) for kind in ("color", "normal", "arm"))
    light = to_light(color)
    grey = light.mean(2, keepdims=True)
    # Less of the lichen's yellow.
    light = light * 0.45 + grey * np.array((1.04, 1.0, 0.9)) * 0.55
    light = light / light.mean() * 0.4
    return leaf_material("ledge", from_light(light).astype(np.float32), np.ones(color.shape[:2], dtype=np.float32), normal, np.clip(other[..., 1] * 0.8, 0.42, 0.85), one_sided=True, coarse=True)


class Slab:
    """One flat layer of rock with straight, broken sides."""

    def __init__(self, seed, middle, wide, deep, low, high):
        rand = random.Random(seed)
        self.seed, self.middle, self.low, self.high = seed, np.array(middle, dtype=float), low, high
        self.wide, self.deep = wide / 2, deep / 2
        count = rand.randint(8, 10)
        self.sides = [((i + rand.uniform(-0.3, 0.3)) * math.tau / count, rand.uniform(0.84, 1.0)) for i in range(count)]
        # The front is one long lip.
        self.sides = [s for s in self.sides if abs((s[0] - 1.5 * math.pi + math.pi) % math.tau - math.pi) > 0.5] + [(1.5 * math.pi + rand.uniform(-0.1, 0.1), 0.93)]
        self.steps = [rand.uniform(-1, 1) for _ in range(12)]

    def edge(self, turn):
        """The outline without its size: the nearest of the straight sides."""
        reach = np.full(turn.shape, 1.25)
        for way, far in self.sides:
            facing = np.cos(turn - way)
            reach = np.where(facing > 0.05, np.minimum(reach, far / np.maximum(facing, 0.05)), reach)
        spot = np.stack([np.cos(turn) * 3, np.sin(turn) * 3, turn * 0 + self.seed], -1)
        return reach + 0.05 * noise(spot.reshape(-1, 3), 11).reshape(turn.shape) + 0.022 * noise(spot.reshape(-1, 3) * 3.3, 12).reshape(turn.shape)

    def at(self, turn, share, z):
        way = np.stack([np.cos(turn) * self.wide, np.sin(turn) * self.deep, np.zeros_like(turn)], -1)
        out = way * (self.edge(turn) * share)[..., None]
        out[..., :2] += self.middle
        out[..., 2] = z
        return out

    def top(self, points):
        """Nearly flat, with a shallow channel that leads to the lip."""
        x = (points[:, 0] - self.middle[0]) / self.wide
        return self.high + 0.011 * noise(points / 0.16, self.seed + 3) + 0.006 * noise(points / 0.05, self.seed + 4) - 0.016 * np.exp(-((x / 0.42) ** 2))

    def build(self, growth, columns, rows, rings):
        turn = np.linspace(0, math.tau, columns + 1)
        tall = self.high - self.low
        lines = []
        # Plates of different thickness, each broken along its own line.
        cuts = np.cumsum([0.0, *(0.6 + 0.5 * abs(s) for s in self.steps[:rows])])
        cuts /= cuts[-1]
        for plate in range(rows):
            low, high = cuts[plate], cuts[plate + 1]
            spot = np.stack([np.cos(turn), np.sin(turn), np.full(turn.shape, plate * 7.7 + self.seed)], 1)
            chips = 0.028 * noise(spot * (2.6, 2.6, 1), self.seed + 5) + 0.02 * noise(spot * (7, 7, 1), self.seed + 6) + 0.024 * self.steps[plate + 4]
            for way in self.steps[4 : 9 if columns > 40 else 4]:  # Cracks from top to bottom
                chips = chips - 0.035 * np.exp(-(((turn - (way + 1) * math.pi) / 0.05) ** 2))
            places = [(low + (high - low) * 0.12, 0.0), (high - (high - low) * 0.06, 0.0)] if columns > 20 else [((low + high) / 2, 0.0)]
            places = ([(0.0, -0.035)] if plate == 0 else []) + places + ([(1.0, -0.014)] if plate == rows - 1 else [])
            for share, back in places:
                line = self.at(turn, np.ones_like(turn), self.low + tall * share)
                way = even((line - (*self.middle, 0)) * (1, 1, 0))
                line = line + way * (chips + back)[:, None]
                line[:, 2] += 0.012 * noise(line / 0.17, self.seed + 9) * min(share, 1 - share) * 4
                if share == 1:
                    line[:, 2] = self.top(line)
                lines.append(line)
        side = np.array(lines)
        side[:, -1] = side[:, 0]
        around = np.concatenate([[0], np.linalg.norm(np.diff(side[len(side) // 2], axis=0), axis=1).cumsum()])
        # It has to come out even where it closes.
        around *= max(round(around[-1] / ROCK_TILE), 1) / around[-1]
        up = np.concatenate([[0], np.linalg.norm(np.diff(side, axis=0), axis=2).mean(1).cumsum()]) / ROCK_TILE + self.seed * 0.3
        grid(growth, side, np.stack([np.broadcast_to(around, side.shape[:2]), np.broadcast_to(up[:, None], side.shape[:2])], 2), self.tint)
        shares = np.linspace(1, 0, rings + 1) ** 0.8
        middle = np.append(self.middle, self.high)
        sheet = np.array([middle + (side[-1] - middle) * s for s in shares])
        flat = sheet.reshape(-1, 3)
        flat[:, 2] = self.top(flat)
        sheet = flat.reshape(sheet.shape)
        grid(growth, sheet, sheet[..., :2] / ROCK_TILE + self.seed * 0.17, self.tint)
        under = np.array([side[0] * (1 - s) + np.append(self.middle, self.low + 0.03) * s for s in (0.0, 0.5, 1.0)])[::-1]
        grid(growth, under, under[..., :2] / ROCK_TILE, lambda at, normals, shade: np.full((len(at), 3), 0.14))

    def tint(self, points, normals, shade):
        deep = np.clip((points[:, 2] - self.low) / 0.05, 0, 1)
        shade = (0.35 + 0.65 * deep) * (0.6 + 0.4 * np.clip(normals[:, 2] * 0.5 + 0.6, 0, 1)) * (0.85 + 0.2 * noise(points / 0.25, 8))
        damp = (ramp(self.lush(points, normals), 0.05, 0.4) * 0.9)[:, None]
        # Wet and dark where the water runs.
        wet = np.exp(-(((points[:, 0] - self.middle[0]) / self.wide / 0.45) ** 2)) * (points[:, 1] < self.middle[1] + self.deep * 0.5)
        base = 0.5 * shade[:, None] * (1 - 0.25 * wet[:, None]) * np.array((1.0, 0.94, 0.86))
        return base * (1 - damp) + shade[:, None] * np.array((0.26, 0.4, 0.07)) * damp

    def lush(self, points, normals):
        """Moss keeps to the sides and the back, away from the water."""
        x, y = ((points[:, :2] - self.middle) / np.array((self.wide, self.deep))).T
        away = np.maximum(np.abs(x) - 0.42, 0) * 2.2 + np.maximum(y - 0.1, 0) * 0.9
        return noise(points / 0.2, 77) * 0.55 + 0.3 * normals[:, 2] + np.minimum(away, 0.75) - 0.62


def ledge_moss(growth, slabs, seed, count, blades, size):
    rand = random.Random(seed)
    for i in range(count):
        which = rand.randrange(len(slabs))
        slab = slabs[which]
        turn = np.array([rand.uniform(0, math.tau)])
        if rand.random() < 0.72:
            spot = slab.at(turn, rand.uniform(0.3, 1.0) ** 0.5, 0.0)
            spot[:, 2] = slab.top(spot)
            out = np.array((0, 0, 1.0))
        else:
            spot = slab.at(turn, 0.99, slab.high - (slab.high - slab.low) * rand.uniform(0, 0.5))
            out = even(np.array((math.cos(turn[0]), math.sin(turn[0]), 0.5)))
        lush = slab.lush(spot, out[None])[0]
        if lush < 0.3 or any(s.low < spot[0, 2] + 0.02 < s.high and np.all(np.abs((spot[0, :2] - s.middle) / (s.wide, s.deep)) < 0.8) for s in slabs[which + 1 :]):
            continue
        tall = 0.7 + 1.1 * ramp(lush, 0.3, 0.9)
        moss_tuft(growth, rand, spot[0] - out * 0.004, even(out + (0, 0, 0.25)), size * tall * rand.uniform(0.75, 1.2), blades, (0.5, 0.004, 0.5, 0.52), np.array((0.72, 1.0, 0.2)))


def ledges():
    material = ledge_material()
    # Each layer: middle, width, depth, low and high. The front is at -y.
    models = [
        [((0.02, 0.06), 1.2, 0.56, -0.05, 0.11), ((0, 0), 1.38, 0.68, 0.09, 0.22)],
        [((0.03, 0.09), 0.86, 0.5, -0.05, 0.13), ((-0.04, 0.05), 0.92, 0.55, 0.11, 0.25), ((0.02, -0.02), 1.0, 0.64, 0.24, 0.38)],
        [((0, 0), 0.62, 0.46, -0.03, 0.14)],
        [((0, -0.02), 1.2, 0.74, -0.05, 0.13), ((0.08, 0.14), 0.92, 0.5, 0.11, 0.2), ((0.05, 0.12), 0.98, 0.54, 0.19, 0.29)],
        [((0, 0.05), 0.66, 0.46, -0.05, 0.12), ((0.04, 0.0), 0.78, 0.54, 0.1, 0.19), ((-0.1, 0.1), 0.6, 0.4, 0.18, 0.31)],
    ]
    rows = []
    for number, model in enumerate(models):
        slabs = [Slab(number * 10 + i + 1, *layer) for i, layer in enumerate(model)]
        row = []
        for level in range(3):
            growth = Growth()
            for slab in slabs:
                slab.build(growth, [72, 36, 18][level], [4, 3, 2][level], [9, 4, 2][level])
            ledge_moss(growth, slabs, number, [2800, 900, 260][level], 3, [0.021, 0.036, 0.065][level])
            row.append(growth.piece("ledge", material))
        rows.append(row)
    export("ledges", rows, 1024, tones=True, packed=True)


# Plants that are grown leaf by leaf


class Sheet:
    """A picture with one leaf or petal beside the other, each foot down."""

    def __init__(self, wide, high):
        self.wide, self.high, self.used = wide, high, 0
        self.color = np.zeros((high, wide, 3), dtype=np.float32)
        self.bumps = np.zeros((high, wide, 3), dtype=np.float32) + np.array((0.5, 0.5, 1), dtype=np.float32)
        self.rough = np.full((high, wide), 0.6, dtype=np.float32)

    def put(self, color, bumps=None, rough=0.6, fill=0.92):
        wide = color.shape[1]
        here = np.s_[:, self.used : self.used + wide]
        self.color[here], self.rough[here] = color, rough
        if bumps is not None:
            self.bumps[here] = bumps
        middle = (self.used + wide / 2) / self.wide
        self.used += wide
        return middle, wide / 2 * fill / self.wide, 0.006, 0.994

    def scanned(self, scan, which, shape, wish, wide, contrast=1.1, vein=0.5, rough=0.5):
        """A leaf of the anthurium scan in another shape and colour."""
        color, bumps = pressed(scan[:2], scan[2], PRESSED[which], shape, wide, self.high)
        color = toned(color, wish, contrast)
        rib = np.exp(-((np.linspace(-1, 1, wide)[None, :] / 0.025) ** 2)) * np.linspace(0.4, 1, self.high)[:, None] * vein
        pale = np.clip(np.array(wish) / 255.0 * 1.25 + 0.12, 0, 1)
        color = color * (1 - rib[..., None]) + pale * rib[..., None]
        return self.put(color.astype(np.float32), bumps, rough)

    def painted(self, wide, shape, paint, seed, relief=2.0, rough=0.5):
        """`paint` makes the colours (as light) from the place across the leaf,
        from -1 to 1, the place along it and a function for streaks along it."""
        rows, columns = np.mgrid[0 : self.high, 0:wide]
        t = 1 - (rows + 0.5) / self.high
        width = np.array([max(shape(v), 0.02) for v in 1 - (np.arange(self.high) + 0.5) / self.high])[:, None]
        over = np.clip((columns + 0.5 - wide / 2) / (wide / 2 * 0.92) / width, -1.1, 1.1)

        def streaks(many, tall, turn=0):
            spots = np.stack([over * many, t * tall, np.full(t.shape, seed * 3.7 + turn)], 2)
            return noise(spots.reshape(-1, 3), seed + turn).reshape(t.shape)

        light, height = paint(over, t, streaks)
        down, right = np.gradient(height)
        bumps = even(np.dstack([-right * relief, down * relief, np.ones_like(height)])) * 0.5 + 0.5
        return self.put(from_light(light).astype(np.float32), bumps.astype(np.float32), rough)

    def material(self, name, smooth=0.4):
        return leaf_material(name, self.color, np.ones((self.high, self.wide), dtype=np.float32), self.bumps, self.rough, one_sided=True, smooth=smooth, coarse=True)


def anthurium_scan():
    load("anthurium_botany_01")
    return picture("_diff"), picture("_nor"), used(2048)


def shade_of(*color):
    return to_light(np.array(color) / 255.0)


def steps_between(t, *stops):
    """Colours that change along t. Each stop is a place and a colour."""
    places = [s[0] for s in stops]
    return np.stack([np.interp(t, places, [shade_of(*s[1])[i] for s in stops]) for i in range(3)], -1)


def strap(t):
    """A long leaf that keeps its width and then ends in a point."""
    return (0.72 + 0.28 * math.sin(math.pi * min(t * 1.25, 1) ** 0.9)) * max(1 - max(t - 0.45, 0) / 0.55, 0) ** 0.62


def turned(turn, rise):
    """A direction: `turn` around the plant and `rise` up from the ground."""
    return np.array((math.cos(turn) * math.cos(rise), math.sin(turn) * math.cos(rise), math.sin(rise)))


def upper(turn, rise):
    """The upper side of a leaf that grows that way."""
    return np.array((-math.cos(turn) * math.sin(rise), -math.sin(turn) * math.sin(rise), math.cos(rise)))


def thread(growth, corners, thick, sides, area, tone=(1, 1, 1), step=0.015, stretch=3.0, seed=1, crook=0.0):
    """A stem that takes its colour from a place in the picture."""
    limb = Limb(corners, thick, seed, crook=crook, step=step, knobs=0.03)
    rings = spaced(limb, sides, stretch)
    points, _, faces = tube(limb, rings, sides, 1)
    normals = even(points - np.repeat(limb.line[rings], sides + 1, axis=0))
    middle, reach, low, high = area
    share = np.repeat(limb.far[rings] / limb.far[-1], sides + 1)
    uvs = np.stack([middle + reach * 0.3 * np.cos(np.tile(np.linspace(0, math.tau, sides + 1), len(rings))), low + (high - low) * (0.1 + 0.8 * share)], 1)
    growth.add(list(map(tuple, points)), list(map(tuple, normals)), list(map(tuple, uvs)), faces, tones=[tone] * len(points))
    return limb


def bromeliad_leaf(tip, middle, foot):
    def paint(over, t, streaks):
        t = np.clip(t + 0.05 * streaks(4, 3) + 0.04 * streaks(16, 2, 1), 0, 1)
        light = steps_between(t, (0.0, (150, 178, 84)), (0.14, foot), (0.36, middle), (0.68, tip), (1.0, tuple(v * 0.72 for v in tip)))
        fibre = 0.6 * streaks(13, 2.5, 2) + 0.4 * streaks(30, 4, 3)
        light = light * (1 + 0.26 * fibre + 0.22 * np.exp(-((over / 0.22) ** 2)) - 0.3 * ramp(np.abs(over), 0.8, 1.0))[..., None]
        spots = ramp(streaks(7, 26, 4) + 0.4 * streaks(20, 60, 5), 0.5, 0.75)[..., None]
        return np.clip(light * (1 - 0.22 * spots), 0, 1), fibre * 0.8 - 0.8 * np.exp(-((over / 0.1) ** 2))

    return paint


def bromeliad():
    sheet = Sheet(512, 1024)
    red = sheet.painted(128, strap, bromeliad_leaf((206, 30, 28), (232, 76, 36), (112, 146, 48)), 1)
    orange = sheet.painted(128, strap, bromeliad_leaf((228, 62, 30), (246, 140, 48), (126, 160, 52)), 2)
    crimson = sheet.painted(128, strap, bromeliad_leaf((176, 20, 40), (212, 44, 44), (98, 120, 48)), 3)
    old = sheet.painted(128, strap, bromeliad_leaf((196, 70, 36), (150, 140, 48), (86, 128, 42)), 4)
    material = sheet.material("bromeliad", 0.42)
    rows = []
    for seed, (count, size, inner, outer) in enumerate(((34, 0.40, red, old), (30, 0.33, orange, old), (40, 0.44, crimson, red), (26, 0.27, red, orange))):
        row = []
        for level in range(3):
            rand = random.Random(seed + 50)
            growth = Growth()
            for i in range(count):
                share = i / (count - 1)  # From the outermost to the heart.
                turn, rise = i * 2.39996 + rand.uniform(-0.2, 0.2), 0.52 + 0.8 * share**0.95 + rand.uniform(-0.09, 0.09)
                long = size * (1.0 - 0.36 * share**2) * rand.uniform(0.88, 1.08)
                wide = size * 0.115 * (1.0 - 0.3 * share) * rand.uniform(0.9, 1.1)
                droop, twist, tone = rand.uniform(0.65, 1.05) * (1.15 - 0.8 * share), rand.uniform(-0.3, 0.3), rand.uniform(0.8, 1.0)
                area = outer if share < 0.24 else inner if rand.random() < 0.8 else orange
                if level == 2 and i % 2:
                    continue
                foot = turned(turn, 0) * 0.022 * (1.2 - share) + (0, 0, 0.005 + 0.05 * share)
                leaf(growth, foot, turned(turn, rise), upper(turn, rise), long, wide * (1.5 if level == 2 else 1), strap, area, [8, 4, 3][level],
                     droop=droop, fold=0.62, turn=twist, tone=(tone,) * 3, across=[2, 1, 0][level], cup=0.12, light=0.35)
            row.append(growth.piece("bromeliad", material))
        rows.append(row)
    export("bromeliad", rows, 1024, cutout=True, one_sided=True, tones=True, packed=True)


# Water lilies


def petal(t):
    return 1.02 * math.sin(math.pi * min(max(t, 0), 1) ** 0.82) ** 0.72 * (1 - 0.25 * t)


def pad_picture(sheet, seed):
    """A lily pad from above, with ribs that fork towards its rim."""
    size = sheet.high
    rows, columns = np.mgrid[0:size, 0:size]
    x, y = (columns + 0.5) / size * 2 - 1, 1 - (rows + 0.5) / size * 2
    away, turn = np.hypot(x, y) / 0.96, np.arctan2(y, x)
    rand = random.Random(seed)
    ribs = np.zeros((size, size))
    for i in range(17):
        way = (i + rand.uniform(-0.2, 0.2)) * math.tau / 17
        off = (turn - way + math.pi) % math.tau - math.pi
        for fork in (-1, 1):
            side = np.abs(off - fork * 0.11 * np.maximum(away - 0.45, 0) * 1.6) * away
            ribs = np.maximum(ribs, np.exp(-((side / (0.016 - 0.007 * np.clip(away, 0, 1))) ** 2)) * (1.05 - 0.6 * np.clip(away, 0, 1)))
    spots = np.stack([x * 3, y * 3, x * 0 + seed], 2).reshape(-1, 3)
    cloud = (noise(spots, seed) + 0.6 * noise(spots * 3, seed + 1) + 0.4 * noise(spots * 9, seed + 2)).reshape(size, size)
    fine = noise(spots * 24, seed + 3).reshape(size, size)
    light = shade_of(84, 138, 46) * (1 + 0.3 * cloud + 0.12 * fine)[..., None]
    light = light * (1 - ribs[..., None] * 0.65) + shade_of(156, 190, 92) * ribs[..., None] * 0.65
    rim = ramp(away + 0.03 * cloud, 0.9, 1.0)[..., None]
    light = light * (1 - rim * 0.65) + shade_of(150, 84, 48) * rim * 0.65
    light = light * (1 - 0.3 * ramp(cloud + 0.3 * fine, 0.75, 1.1)[..., None] * np.array((0.2, 0.7, 1)))
    height = blur((0.05 * cloud - 0.5 * ribs).astype(np.float32), 1)
    down, right = np.gradient(height)
    bumps = even(np.dstack([-right * 3, down * 3, np.ones_like(height)])) * 0.5 + 0.5
    middle, reach, _, _ = sheet.put(from_light(light).astype(np.float32), bumps.astype(np.float32), 0.42)
    return middle, size / 2 * 0.96 / sheet.wide, 0.5, 0.48


def lily_pad(growth, rand, middle, size, area, rings, columns, height, tone):
    """A floating leaf with a slit and a rim that curls up."""
    slit = rand.uniform(0, math.tau)
    gap = rand.uniform(0.16, 0.28)
    waves = [(n, rand.uniform(0.006, 0.02), rand.uniform(0, 6)) for n in (3, 5, 8)]
    curl = rand.uniform(0.05, 0.12)
    points, normals, uvs = [], [], []
    for ring in range(rings + 1):
        share = (ring / rings) ** 0.75
        for k in range(columns + 1):
            part = k / columns
            open_ = gap * (0.35 + 0.65 * share) * (1 if share > 0.02 else 0)
            turn = open_ + part * (math.tau - 2 * open_)
            # Rounded lobes at both sides of the slit.
            lobe = 1 - 0.16 * math.exp(-min(part, 1 - part) * columns / 0.9) * share
            away = share * lobe * (1 + sum(s * math.sin(n * turn + p) for n, s, p in waves) * share)
            lift = size * (curl * max(share - 0.82, 0) / 0.18 * (0.65 + 0.5 * math.sin(3 * turn + waves[0][2])) + 0.012 * (1 + math.sin(5 * turn + waves[1][2])) * share)
            x, y = away * math.cos(turn), away * math.sin(turn)
            c, s = math.cos(slit), math.sin(slit)
            points.append((middle[0] + size * (x * c - y * s), middle[1] + size * (x * s + y * c), height + lift))
            tilt = curl * 3.2 * max(share - 0.7, 0) / 0.3
            normals.append(tuple(even(np.array((-(x * c - y * s) * tilt, -(x * s + y * c) * tilt, 1.0)))))
            uvs.append((area[0] + x * area[1], area[2] + y * area[3]))
    n = columns + 1
    faces = [(j * n + i, (j + 1) * n + i, (j + 1) * n + i + 1, j * n + i + 1) for j in range(rings) for i in range(columns)]
    growth.add(points, normals, uvs, faces, both_sides=True, tones=[tone] * len(points))


def lily_flower(growth, rand, middle, size, areas, level):
    """Rings of petals around a yellow heart. It stands just above the water."""
    pink, stamen = areas
    middle = np.array((*middle, 0.018))
    for ring, (count, rise, long) in enumerate(((8, 0.1, 1.0), (8, 0.36, 0.95), (8, 0.62, 0.82), (6, 0.84, 0.62))):
        if level == 2 and ring == 2:
            continue
        for k in range(count):
            turn = (k + ring * 0.5 + rand.uniform(-0.12, 0.12)) * math.tau / count
            up = rise + rand.uniform(-0.07, 0.07)
            tone = rand.uniform(0.88, 1.0)
            leaf(growth, middle + turned(turn, 0) * size * 0.045 + (0, 0, size * 0.05 * ring), turned(turn, up), upper(turn, up), size * long * rand.uniform(0.94, 1.04), size * 0.19 * (1 - 0.06 * ring),
                 petal, pink, [6, 3, 2][level], droop=-0.3, fold=0.12, cup=0.5 if level < 2 else 0, across=[2, 1, 0][level], tone=(tone, tone, tone), light=0.3)
    for k in range([34, 14, 5][level]):
        turn, up = k * 2.39996, rand.uniform(0.75, 1.5)
        leaf(growth, middle + turned(turn, 0) * size * 0.07 + (0, 0, size * 0.1), turned(turn, up), upper(turn, up), size * rand.uniform(0.36, 0.5), size * [0.026, 0.04, 0.09][level],
             lambda t: 0.8 if t < 0.97 else 0.3, stamen, [3, 2, 1][level], droop=-0.9, fold=0, across=0, light=0.6)


def water_lily():
    sheet = Sheet(1024, 512)
    pads = [pad_picture(sheet, 5)]

    def pink(over, t, streaks):
        light = steps_between(np.clip(t + 0.05 * streaks(5, 3), 0, 1), (0, (252, 226, 214)), (0.2, (250, 176, 206)), (0.6, (240, 104, 168)), (1, (214, 48, 128)))
        vein = np.abs(streaks(9, 1.3, 1))
        return np.clip(light * (1.04 - 0.22 * ramp(1 - vein, 0.8, 1.0) + 0.08 * streaks(22, 5, 2))[..., None], 0, 1), vein * 0.5

    def yellow(over, t, streaks):
        return steps_between(t, (0, (236, 150, 20)), (0.7, (252, 206, 40)), (1, (255, 232, 120))) * (1 + 0.1 * streaks(3, 30))[..., None], streaks(3, 20)

    areas = (sheet.painted(256, petal, pink, 7, rough=0.5), sheet.painted(64, lambda t: 1.0, yellow, 8, rough=0.7))
    material = sheet.material("water-lily", 0.35)
    rows = []
    # Pads: how many, how large, and flowers with their place and size.
    for seed, (count, big, flowers) in enumerate(((7, 0.2, ()), (5, 0.25, ()), (6, 0.2, ((0.0, 0.0, 0.165),)), (7, 0.18, ((-0.12, 0.05, 0.15), (0.2, -0.1, 0.11))))):
        row = []
        for level in range(3):
            rand = random.Random(seed + 80)
            growth = Growth()
            taken = [(x, y, size * 0.45) for x, y, size in flowers]
            placed = 0
            for i in range(900):
                if placed == count:
                    break
                size = big * rand.uniform(0.5, 1.0) * (1 if placed < 3 else 0.8)
                turn, away = rand.uniform(0, math.tau), rand.uniform(0, 0.12 + 0.003 * i)
                x, y = away * math.cos(turn), away * math.sin(turn)
                if any(math.hypot(x - a, y - b) < (size + c) * 0.93 for a, b, c in taken):
                    continue
                taken.append((x, y, size))
                tone = rand.uniform(0.78, 1.0)
                look = random.Random(seed * 100 + placed)
                lily_pad(growth, look, (x, y), size, pads[0], [6, 3, 2][level], [40, 20, 10][level], 0.004 + 0.0015 * placed, (tone * look.uniform(0.85, 1), tone, tone * 0.95))
                placed += 1
            for number, (x, y, size) in enumerate(flowers):
                lily_flower(growth, random.Random(seed * 10 + number), (x, y), size, areas, level)
            row.append(growth.piece("water-lily", material))
        rows.append(row)
    export("water-lily", rows, 1024, cutout=True, one_sided=True, tones=True, packed=True)


# Orchids


def sepal(t):
    return math.sin(math.pi * min(max(t, 0.02), 1) ** 0.8) ** 0.75


def wing(t):
    """The two broad petals: narrow at the foot and round."""
    return math.sin(math.pi * min(max(t, 0.004), 1) ** 1.25) ** 0.55 * (0.45 + 0.55 * ramp(t, 0.0, 0.4))


def lip(t):
    return (0.55 + 0.45 * math.cos(t * 9.0)) * (1 - 0.55 * t) if t < 0.98 else 0.1


def orchid_flower(growth, rand, at, face, up, size, areas, level):
    """Three narrow petals behind two broad ones, and a dark lip."""
    face = even(np.asarray(face, dtype=float))
    right = even(np.cross(up, face))
    up = np.cross(face, right)
    around = lambda turn: right * math.cos(turn) + up * math.sin(turn)
    sepals, wings, lips, heart = areas
    bends, across = [6, 3, 2][level], [2, 1, 0][level]
    tone = (rand.uniform(0.88, 1.0),) * 3
    for turn in (90, 214, 326):
        way = around(math.radians(turn) + rand.uniform(-0.08, 0.08))
        leaf(growth, at - face * size * 0.02, way + face * 0.12, face, size * 0.52, size * 0.17, sepal, sepals, bends, droop=0.25, fold=-0.1, cup=0.1, across=across, tone=tone, light=0.25)
    for turn in (14, 166):
        way = around(math.radians(turn) + rand.uniform(-0.06, 0.06))
        leaf(growth, at + face * size * 0.02, way + face * 0.2, face, size * 0.55, size * 0.29, wing, wings, bends, droop=0.42, fold=-0.08, cup=0.06, across=across, ripple=0.05, tone=tone, light=0.25)
    leaf(growth, at + face * size * 0.03, -up * 0.75 + face * 0.75, up * 0.7 + face * 0.7, size * 0.38, size * 0.17, lip, lips, bends, droop=0.9, fold=0.5, across=max(across, 1) if level < 2 else 0, light=0.2)
    if level < 2:
        for turn in (35, 145):
            leaf(growth, at + face * size * 0.03, around(math.radians(turn)) * 0.7 + face * 0.8, face, size * 0.15, size * 0.055, sepal, lips, 3, droop=-0.8, fold=0.2, light=0.2)
        leaf(growth, at + face * size * 0.01, face + up * 0.35, up, size * 0.13, size * 0.05, sepal, heart, 3, droop=0.9, fold=0.7, light=0.2)


def orchid():
    scan = anthurium_scan()
    sheet = Sheet(1024, 512)
    green = [sheet.scanned(scan, which, strap, wish, 192, vein=0.35, rough=0.42) for which, wish in ((1, (74, 122, 44)), (0, (88, 136, 50)))]

    def violet(foot, middle, edge, net):
        def paint(over, t, streaks):
            light = steps_between(np.clip(t + 0.06 * streaks(4, 3), 0, 1), (0, foot), (0.3, middle), (1, edge))
            # Veins that spread from the foot.
            vein = ramp(1 - np.abs(streaks(7, 1.6, 1)), 0.82, 1.0) + 0.6 * ramp(1 - np.abs(streaks(15, 5, 2)), 0.86, 1.0)
            pale = ramp(np.abs(over), 0.55, 1.0)[..., None] * 0.28
            light = light * (1 - net * np.clip(vein, 0, 1)[..., None] * np.array((0.75, 1, 0.55))) * (1 + 0.1 * streaks(20, 14, 3))[..., None]
            return np.clip(light * (1 - pale) + shade_of(236, 170, 240) * pale, 0, 1), vein * 0.25

        return paint

    sepals = sheet.painted(128, sepal, violet((238, 198, 232), (200, 88, 196), (184, 58, 180), 0.3), 11)
    wings = sheet.painted(256, wing, violet((244, 210, 238), (208, 84, 202), (186, 50, 184), 0.42), 12)
    lips = sheet.painted(128, lip, violet((250, 214, 120), (176, 16, 104), (148, 8, 96), 0.25), 13)
    heart = sheet.painted(64, sepal, violet((250, 220, 150), (250, 236, 240), (236, 190, 226), 0.1), 14)
    stem = sheet.painted(64, lambda t: 1.0, lambda over, t, streaks: (steps_between(t, (0, (72, 96, 40)), (1, (96, 60, 58))) * (1 + 0.25 * streaks(3, 20))[..., None], streaks(3, 20)), 15)
    material = sheet.material("orchid", 0.38)
    areas = (sepals, wings, lips, heart)
    # Stems: way, height, reach and how many flowers.
    plants = [[(0.35, 0.72, 0.5, 6)], [(2.75, 0.6, 0.42, 5), (0.15, 0.82, 0.5, 7)], [(-0.25, 0.5, 0.36, 4), (2.4, 0.42, 0.28, 3)]]
    rows = []
    for seed, stems in enumerate(plants):
        row = []
        for level in range(3):
            rand = random.Random(seed + 30)
            growth = Growth()
            count = 7 + seed % 2
            for i in range(count):
                turn, share = i * math.pi * 0.93 + rand.uniform(-0.35, 0.35) + seed, i / (count - 1)
                rise, long, droop = 0.45 + 0.6 * share + rand.uniform(-0.1, 0.1), rand.uniform(0.3, 0.42) * (1 - 0.35 * share), rand.uniform(0.8, 1.25)
                tone = rand.uniform(0.8, 1.0)
                leaf(growth, turned(turn, 0) * 0.015 + (0, 0, 0.01 + 0.03 * share), turned(turn, rise), upper(turn, rise), long, long * 0.155, strap, green[i % 2], [8, 4, 3][level], droop=droop, fold=0.42, turn=rand.uniform(-0.25, 0.25),
                     across=[2, 1, 0][level], tone=(tone,) * 3, light=0.35, ripple=0.03 if level == 0 else 0)
            for turn, high, reach, flowers in stems:
                way = turned(turn, 0)
                corners = [(0, 0, 0.02), way * reach * 0.06 + (0, 0, high * 0.5), way * reach * 0.3 + (0, 0, high * 0.92), way * reach * 0.68 + (0, 0, high * 0.98), way * reach * 1.0 + (0, 0, high * 0.74)]
                limb = thread(growth, corners, [0.0095, 0.008, 0.006, 0.004], [6, 4, 3][level], stem, stretch=[4, 6, 14][level], seed=seed, crook=0.012)
                for k in range(flowers + 2):
                    share = 0.5 + 0.5 * k / (flowers + 1)
                    at, ahead, _ = limb.spot(share)
                    side = even(np.cross(ahead, (0, 0, 1)) + 1e-4) * (1 if k % 2 else -1)
                    size = 0.2 * (1.05 - 0.05 * k) * rand.uniform(0.92, 1.06)
                    look = even(np.array((0, -1.0, 0.0)) + side * 0.35 + way * 0.25 + (0, 0, rand.uniform(-0.25, 0.05)))
                    end = at + look * 0.05 + side * 0.03 - np.array((0, 0, 0.012))
                    thread(growth, [at, (at + end) / 2 + (0, 0, 0.008), end], [0.0032, 0.003], 3, stem, stretch=[4, 8, 20][level], step=0.01)
                    if k >= flowers:  # Buds at the end.
                        bud = 0.055 - 0.014 * (k - flowers)
                        thread(growth, [end - look * bud * 0.1, end + look * bud * 0.5, end + look * bud * 1.05], [bud * s for s in (0.1, 0.34, 0.44, 0.36, 0.05)], [8, 5, 3][level], sepals, tone=(0.82, 0.9, 0.75), step=bud / 12, stretch=[1.2, 2, 4][level])
                    else:
                        orchid_flower(growth, rand, end, look, (0, 0, 1), size, areas, level)
            row.append(growth.piece("orchid", material))
        rows.append(row)
    export("orchid", rows, 1024, cutout=True, one_sided=True, tones=True, packed=True)


# Under water and hanging from above


def lance(t):
    """Slender, broadest in the middle and pointed at both ends."""
    return 1.05 * math.sin(math.pi * min(max(t, 0), 1) ** 0.85) ** 0.85


def heart(t):
    """Broad at the foot, where its two lobes are."""
    return 1.35 * max(t + 0.02, 0) ** 0.36 * max(1 - t, 0) ** 0.8


def water_plants():
    scan = anthurium_scan()
    sheet = Sheet(1024, 512)
    broad = [sheet.scanned(scan, which, lance, wish, 224, contrast=0.85, vein=0.55, rough=0.5) for which, wish in ((1, (138, 190, 62)), (0, (116, 172, 54)))]
    red = [sheet.scanned(scan, which, lance, wish, 160, contrast=1.15, vein=0.6, rough=0.5) for which, wish in ((2, (196, 58, 42)), (1, (172, 92, 44)))]

    def ribbon(over, t, streaks):
        light = steps_between(t, (0, (150, 186, 88)), (0.4, (116, 176, 56)), (1, (134, 188, 60)))
        return np.clip(light * (1 + 0.22 * streaks(8, 3) + 0.12 * np.exp(-((over / 0.2) ** 2)))[..., None], 0, 1), 0.6 * streaks(8, 3)

    narrow = sheet.painted(96, strap, ribbon, 3)
    stem = sheet.painted(64, lambda t: 1.0, lambda over, t, streaks: (steps_between(t, (0, (120, 132, 62)), (1, (134, 170, 70))) * (1 + 0.2 * streaks(3, 20))[..., None], streaks(3, 20)), 4)
    red_stem = sheet.painted(64, lambda t: 1.0, lambda over, t, streaks: (steps_between(t, (0, (120, 100, 52)), (1, (176, 70, 52))) * (1 + 0.2 * streaks(3, 20))[..., None], streaks(3, 20)), 5)
    material = sheet.material("water-plants", 0.45)

    def rosette(growth, rand, level, count, size, wide):
        for i in range(count):
            share = i / (count - 1)
            turn, rise = i * 2.39996 + rand.uniform(-0.2, 0.2), 0.75 + 0.68 * share**0.8 + rand.uniform(-0.08, 0.08)
            long = size * (0.72 + 0.4 * share - 0.42 * max(share - 0.75, 0) * 4 * 0.5) * rand.uniform(0.9, 1.08)
            tone = rand.uniform(0.8, 1.0)
            leaf(growth, turned(turn, 0) * 0.02 * (1.2 - share), turned(turn, rise), upper(turn, rise), long / 1.25, long * wide, lance, broad[i % 2], [8, 4, 2][level], droop=rand.uniform(0.35, 0.95), fold=0.3, turn=rand.uniform(-0.5, 0.5),
                 stalk=0.25, across=[2, 1, 0][level], tone=(tone,) * 3, light=0.4, ripple=0.12 if level == 0 else 0)

    def stems(growth, rand, level, count, high, spread, dress, colour):
        for i in range(count):
            turn, away = i * 2.39996 + rand.uniform(-0.4, 0.4), spread * math.sqrt((i + 0.4) / count)
            foot = turned(turn, 0) * away
            tall = high * rand.uniform(0.68, 1.0)
            lean = turned(turn + rand.uniform(-0.8, 0.8), 0) * rand.uniform(0.04, 0.16) * tall
            limb = thread(growth, [foot, foot + lean * 0.3 + (0, 0, tall * 0.4), foot + lean + (0, 0, tall)], [0.0055, 0.0045, 0.003], [5, 4, 3][level], colour, stretch=[5, 9, 30][level], seed=i + 1, crook=0.012)
            # Its own chance, so that the simpler copies have the same stems.
            dress(growth, random.Random(i + count * 100), level, limb, tall)

    def feathery(growth, rand, level, limb, tall):
        whorls = max(int(tall / [0.027, 0.042, 0.08][level]), 3)
        for w in range(whorls):
            share = 0.12 + 0.88 * (w / (whorls - 1)) ** 0.92
            at, ahead, _ = limb.spot(share)
            first = sideways(rand, ahead)
            second = np.cross(ahead, first)
            long = 0.084 * (1.12 - 0.62 * share**2.5) * rand.uniform(0.9, 1.1)
            tone = 0.72 + 0.28 * share
            many = [11, 8, 5][level]
            for k in range(many):
                turn = k * math.tau / many
                way = first * math.cos(turn) + second * math.sin(turn)
                leaf(growth, at, way + ahead * (0.45 + 1.1 * share**6), ahead - way * 0.4, long, long * [0.055, 0.1, 0.24][level], strap, narrow, 1, droop=-0.6, fold=0, across=0, tone=(tone, tone, tone * 0.9), light=0.4)

    def paired(growth, rand, level, limb, tall):
        pairs = max(int(tall / [0.05, 0.06, 0.1][level]), 3)
        spin = rand.uniform(0, 3)
        for p in range(pairs + 1):
            share = 0.14 + 0.86 * p / pairs
            at, ahead, _ = limb.spot(share)
            first = even(np.cross(ahead, (math.cos(spin + p * 1.45), math.sin(spin + p * 1.45), 0.1)))
            long = (0.13 if share < 0.8 else 0.13 - 0.3 * (share - 0.8)) * rand.uniform(0.85, 1.1) * [1, 1.05, 1.35][level]
            tone = (0.55 + 0.45 * share) * rand.uniform(0.85, 1.0)
            for sign in (-1, 1):
                way = first * sign + ahead * (0.35 + 1.4 * share**8)
                leaf(growth, at, way, ahead - first * sign * 0.3, long, long * 0.2, lance, red[0] if share > 0.35 or rand.random() < 0.4 else red[1], [5, 3, 2][level], droop=rand.uniform(0.2, 0.9), fold=0.25, turn=rand.uniform(-0.4, 0.4),
                     stalk=0.08 if level == 0 else 0, across=[1, 1, 0][level], tone=(tone,) * 3, light=0.35, ripple=0.1 if level == 0 else 0)

    def ribbons(growth, rand, level, count, high):
        for i in range(count):
            turn, away = i * 2.39996, 0.07 * math.sqrt(i / count)
            rise = 1.28 + rand.uniform(-0.12, 0.2)
            tone = rand.uniform(0.74, 1.0)
            long, droop, spin = high * rand.uniform(0.6, 1.12), rand.uniform(0.15, 0.9), rand.uniform(-1.4, 1.4)
            if level == 2 and i % 2:
                continue
            leaf(growth, turned(turn, 0) * away, turned(turn, rise), upper(turn, rise), long, 0.0125 * [1, 1.1, 2][level], strap, narrow, [9, 5, 3][level], droop=droop, fold=0.25, turn=spin,
                 across=[1, 0, 0][level], tone=(tone,) * 3, light=0.45)

    models = [
        lambda growth, rand, level: rosette(growth, rand, level, 19, 0.6, 0.11),
        lambda growth, rand, level: rosette(growth, rand, level, 14, 0.33, 0.15),
        lambda growth, rand, level: stems(growth, rand, level, 6, 0.62, 0.11, feathery, stem),
        lambda growth, rand, level: stems(growth, rand, level, 7, 0.52, 0.12, paired, red_stem),
        lambda growth, rand, level: ribbons(growth, rand, level, 34, 0.62),
    ]
    rows = []
    for seed, model in enumerate(models):
        row = []
        for level in range(3):
            growth = Growth()
            model(growth, random.Random(seed + 60), level)
            row.append(growth.piece("water-plants", material))
        rows.append(row)
    export("water-plants", rows, 1024, cutout=True, one_sided=True, tones=True, packed=True)


def vines():
    """Strands that hang down from where they are placed."""
    scan = anthurium_scan()
    sheet = Sheet(1024, 512)
    green = [sheet.scanned(scan, which, heart, wish, 288, contrast=1.05, vein=0.55, rough=0.42) for which, wish in ((1, (96, 148, 46)), (0, (78, 128, 42)), (2, (140, 182, 62)))]
    stem = sheet.painted(64, lambda t: 1.0, lambda over, t, streaks: (steps_between(t, (0, (104, 82, 52)), (0.5, (98, 112, 48)), (1, (128, 160, 62))) * (1 + 0.25 * streaks(3, 20))[..., None], streaks(3, 20)), 5)
    material = sheet.material("vines", 0.36)

    def strand(growth, level, start, long, size, seed, thick, sway):
        rand = random.Random(seed + 90)
        corners, at = [np.asarray(start, dtype=float)], np.asarray(start, dtype=float)
        steps = max(int(long / 0.14), 2)
        for i in range(steps):
            at = at + (rand.gauss(0, sway), rand.gauss(0, sway), -long / steps)
            corners.append(at)
        limb = thread(growth, corners, [thick, thick * 0.75, thick * 0.4], [5, 4, 3][level], stem, stretch=[5, 9, 30][level], seed=seed, crook=0.02)
        count = int(limb.far[-1] / (size * 0.3))
        for i in range(count + 1):
            share = min((i + 0.6) / count, 1.0)
            spot, ahead, _ = limb.spot(share)
            turn = i * 2.4 + rand.uniform(-0.5, 0.5)
            grown = size * (0.75 + 0.4 * math.sin(math.pi * min(share * 1.1, 1))) * rand.uniform(0.8, 1.15) * (1 if share < 0.85 else 0.65)
            out = turned(turn, 0)
            tone, which = rand.uniform(0.78, 1.0), 2 if share > 0.82 else rand.choice((0, 0, 1))
            down, droop, spin = rand.uniform(-0.7, 0.1), rand.uniform(0.35, 0.95), rand.uniform(-0.6, 0.6)
            if level == 2 and i % 2:
                continue
            leaf(growth, spot, out + (0, 0, down), out * 0.6 + (0, 0, 1.0), grown, grown * 0.4 * (1.35 if level == 2 else 1), heart, green[which], [7 if size > 0.09 else 5, 3, 2][level], droop=droop, fold=0.3, turn=spin, stalk=0.28 if level < 2 else 0.15,
                 across=[2 if size > 0.09 else 1, 1, 0][level], tone=(tone,) * 3, light=0.5, ripple=0.05 if level == 0 else 0)
        return limb

    rows = []
    for seed, (long, size, more) in enumerate(((1.15, 0.115, 2), (0.8, 0.1, 1), (0.52, 0.088, 1), (1.0, 0.075, 3))):
        row = []
        for level in range(3):
            rand = random.Random(seed + 90)
            growth = Growth()
            main = strand(growth, level, (0, 0, 0), long, size, seed + 1, 0.0068, 0.022)
            for k in range(more):
                at, _, _ = main.spot(0.06 + 0.2 * k)
                strand(growth, level, at, long * rand.uniform(0.4, 0.68), size * 0.85, seed * 7 + k + 5, 0.0045, 0.032)
            row.append(growth.piece("vines", material))
        rows.append(row)
    export("vines", rows, 1024, cutout=True, one_sided=True, tones=True, packed=True)


BUILD = {
    "mossy-rocks": lambda: simple("mossy-rocks", "rock_moss_set_02", 1.2, 7000, 2048, sink=0.12),
    "brown-rocks": lambda: simple("brown-rocks", "rock_moss_set_01", 1.2, 7000, 2048, sink=0.12),
    "river-stones": lambda: simple("river-stones", "namaqualand_stones_01", 0.22, 700, 1024, sink=0.3),
    "dead-trunk": lambda: simple("dead-trunk", "dead_tree_trunk_02", 3.0, 24000, 2048, sink=0.1),
    "fern": lambda: simple("fern", "fern_02", None, 9000, 1024, scale=1.2, centre=False, leaves=scanned_leaves(fern_outline, (86, 130, 48))),
    "anthurium": lambda: simple("anthurium", "anthurium_botany_01", None, 9000, 1024, scale=1.5, centre=False, leaves=scanned_leaves(whole, (64, 104, 44))),
    "calathea": lambda: simple("calathea", "calathea_orbifolia_01", None, 6000, 1024, scale=1.7, centre=False, leaves=scanned_leaves(whole, (80, 118, 60))),
    "periwinkle": lambda: simple("periwinkle", "periwinkle_plant", None, 6000, 1024, scale=1.7, centre=False, leaves=scanned_leaves(on_black, (84, 124, 48), ripe=0.72)),
    "clover": lambda: simple("clover", "shrub_sorrel_01", None, 3000, 1024, scale=3.2, centre=False, leaves=scanned_leaves(clover_outline, (92, 136, 54))),
    "wild-shrub": lambda: simple("wild-shrub", "shrub_03", None, 3000, 1024, scale=2.0, centre=False, leaves=scanned_leaves(shrub_outline, (100, 140, 56), ripe=0.8)),
    "small-tree": tree,
    "moss": moss,
    "grass": grass,
    "old-tree": old_tree,
    "trunks": trunks,
    "ledges": ledges,
    "bromeliad": bromeliad,
    "water-lily": water_lily,
    "orchid": orchid,
    "water-plants": water_plants,
    "vines": vines,
}

wanted = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
if "--to" in wanted:
    at = wanted.index("--to")
    OUT = Path(wanted[at + 1])
    del wanted[at : at + 2]
for name in wanted or BUILD:
    BUILD[name]()
