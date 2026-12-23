"""Makes engine/assets/skies/house-evening.jpg and house-sunset.jpg: the room
that the terrariums stand in, all the way around, seen from where the camera
starts. The tank's own table is a part of the scene file, not of these pictures.

    blender -b --factory-startup -P tools/make_house.py -- evening [WIDTH] [SAMPLES] [OUT]

One unit is 10 cm, as in the scenes. The table's top is at height 0, and it
stands against the end wall of a long living room.
"""

import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Vector

options = sys.argv[sys.argv.index("--") + 1 :]
TIME = options[0]
WIDTH = int(options[1]) if len(options) > 1 else 6144
SAMPLES = int(options[2]) if len(options) > 2 else 192
OUT = options[3] if len(options) > 3 else str(
    Path(__file__).resolve().parents[1] / f"engine/assets/skies/house-{TIME}.jpg"
)
EVENING = TIME == "evening"

# The room: x to the right, y towards the end wall, z up.
LEFT, RIGHT, END, FRONT = -21.0, 27.0, 5.0, -66.0
FLOOR, CEILING = -7.5, 18.5
EYE = (1.6, -20.0, 3.7)

dice = random.Random(5)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


# --- Materials ---

def rgb(text):
    """A colour as people write it, in the light that Blender counts with."""
    parts = [int(text[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return [p / 12.92 if p <= 0.04045 else ((p + 0.055) / 1.055) ** 2.4 for p in parts] + [1.0]


def material(name, color, rough=0.7, bump=0.0, scale=1.0, glow=0.0, metal=0.0, through=0.0):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    main = nodes["Principled BSDF"]
    main.inputs["Base Color"].default_value = rgb(color)
    main.inputs["Roughness"].default_value = rough
    main.inputs["Metallic"].default_value = metal
    if glow:
        main.inputs["Emission Color"].default_value = rgb(color)
        main.inputs["Emission Strength"].default_value = glow
    if through:
        # Cloth that light comes through.
        thin = nodes.new("ShaderNodeBsdfTranslucent")
        thin.inputs["Color"].default_value = rgb(color)
        mix = nodes.new("ShaderNodeMixShader")
        mix.inputs[0].default_value = through
        links.new(main.outputs[0], mix.inputs[1])
        links.new(thin.outputs[0], mix.inputs[2])
        links.new(mix.outputs[0], nodes["Material Output"].inputs["Surface"])
    if bump:
        place = nodes.new("ShaderNodeTexCoord")
        noise = nodes.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = scale
        noise.inputs["Detail"].default_value = 8
        rise = nodes.new("ShaderNodeBump")
        rise.inputs["Strength"].default_value = bump
        rise.inputs["Distance"].default_value = 0.1
        links.new(place.outputs["Object"], noise.inputs["Vector"])
        links.new(noise.outputs["Fac"], rise.inputs["Height"])
        links.new(rise.outputs[0], main.inputs["Normal"])
    return made


def wood(name, dark, light, rough, along, planks=None):
    """Grain that runs along x (0), y (1) or z (2); as floor boards with `planks`."""
    made = material(name, dark, rough)
    nodes, links = made.node_tree.nodes, made.node_tree.links
    place = nodes.new("ShaderNodeTexCoord")
    stretch = nodes.new("ShaderNodeMapping")
    size = [1.6, 1.6, 1.6]
    size[along] = 0.09
    stretch.inputs["Scale"].default_value = size
    grain = nodes.new("ShaderNodeTexNoise")
    grain.inputs["Scale"].default_value = 2.2
    grain.inputs["Detail"].default_value = 10
    grain.inputs["Distortion"].default_value = 0.6
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[1].position = 0.32, 0.7
    ramp.color_ramp.elements[0].color, ramp.color_ramp.elements[1].color = rgb(dark), rgb(light)
    links.new(place.outputs["Object"], stretch.inputs["Vector"])
    links.new(stretch.outputs[0], grain.inputs["Vector"])
    links.new(grain.outputs["Fac"], ramp.inputs["Fac"])
    last = ramp.outputs["Color"]
    if planks:
        turn = nodes.new("ShaderNodeMapping")
        turn.inputs["Rotation"].default_value = (0, 0, math.pi / 2)
        boards = nodes.new("ShaderNodeTexBrick")
        boards.inputs["Scale"].default_value = 1.0
        boards.inputs["Brick Width"].default_value, boards.inputs["Row Height"].default_value = planks
        boards.inputs["Mortar Size"].default_value = 0.012
        boards.inputs["Color1"].default_value = (0.75, 0.75, 0.75, 1)
        boards.inputs["Color2"].default_value = (1.1, 1.06, 1.0, 1)
        boards.inputs["Mortar"].default_value = (0.12, 0.1, 0.08, 1)
        links.new(place.outputs["Object"], turn.inputs["Vector"])
        links.new(turn.outputs[0], boards.inputs["Vector"])
        mix = nodes.new("ShaderNodeMix")
        mix.data_type, mix.blend_type = "RGBA", "MULTIPLY"
        mix.inputs[0].default_value = 1.0
        links.new(last, mix.inputs[6])
        links.new(boards.outputs["Color"], mix.inputs[7])
        last = mix.outputs[2]
    links.new(last, nodes["Principled BSDF"].inputs["Base Color"])
    return made


wall = material("wall", "#a8947b", 0.92, 0.35, 1.4)
plaster = material("ceiling", "#d8d0c4", 0.95, 0.2, 1.0)
white = material("painted wood", "#cfc6b8", 0.45)
floor = wood("floor", "#5a3a22", "#8d6440", 0.38, 1, planks=(16.0, 1.5))
oak = wood("oak", "#5b3b23", "#93693f", 0.45, 2)
oak_across = wood("oak across", "#5b3b23", "#93693f", 0.45, 0)
linen = material("linen", "#cdbfa8", 0.95, 0.3, 12.0, through=0.45)
shade = material("lamp shade", "#ead2a8", 0.9, 0.2, 14.0, through=0.6)
brass = material("brass", "#a87f45", 0.32, metal=1.0)
sofa_cloth = material("sofa", "#5d6a5c", 0.95, 0.5, 9.0)
cushion = material("cushion", "#b07a4c", 0.95, 0.5, 9.0)
rug = material("rug", "#a89a86", 1.0, 0.9, 5.0)
dark = material("dark", "#2a2723", 0.5)
clay = [material(f"clay {i}", c, 0.6, 0.2, 3.0) for i, c in enumerate(["#c9bba6", "#8a5a40", "#4e5a50", "#d9cfc0"])]
leaf = material("leaf", "#3f5c33", 0.5)
paper = [material(f"book {i}", c, 0.75) for i, c in enumerate(
    ["#7d3f32", "#c4b498", "#3d4d4a", "#8d7a55", "#2f3a47", "#b9a78a", "#5d4636", "#a3563a", "#6f7a68", "#d3c8b4"])]


# --- Shapes ---

def box(name, low, high, made, soft=0.06, tilt=0.0):
    size = [b - a for a, b in zip(low, high)]
    bpy.ops.mesh.primitive_cube_add(size=1, location=[(a + b) / 2 for a, b in zip(low, high)])
    it = bpy.context.object
    it.name = name
    it.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    it.rotation_euler[1] = tilt
    it.data.materials.append(made)
    if soft:
        edge = it.modifiers.new("edge", "BEVEL")
        edge.width, edge.segments = min(soft, min(size) * 0.45), 3
        for face in it.data.polygons:
            face.use_smooth = True
        it.modifiers.new("flat", "WEIGHTED_NORMAL")
    return it


def turned(name, outline, at, made, sides=64):
    """A round thing from its outline: [(radius, height), ...]."""
    points, faces = [], []
    for radius, height in outline:
        for i in range(sides):
            a = i / sides * math.tau
            points.append((radius * math.cos(a), radius * math.sin(a), height))
    for ring in range(len(outline) - 1):
        for i in range(sides):
            j = (i + 1) % sides
            faces.append((ring * sides + i, ring * sides + j, (ring + 1) * sides + j, (ring + 1) * sides + i))
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    it = bpy.data.objects.new(name, mesh)
    it.location = at
    for face in mesh.polygons:
        face.use_smooth = True
    mesh.materials.append(made)
    scene.collection.objects.link(it)
    return it


def curtain(name, start, end, low, high, made, waves=9, deep=0.45):
    """A hanging cloth from one point on the floor plan to another."""
    a, b = Vector((*start, 0)), Vector((*end, 0))
    way = (b - a).normalized()
    side = Vector((-way.y, way.x, 0))
    steps, points, faces = waves * 14, [], []
    for row in range(9):
        t = row / 8
        for i in range(steps + 1):
            s = i / steps
            fold = math.sin(s * waves * math.tau + 0.5 * math.sin(s * 9)) * deep * (0.55 + 0.45 * t)
            points.append(a.lerp(b, s) + side * fold + Vector((0, 0, high + (low - high) * t)))
    for row in range(8):
        for i in range(steps):
            k = row * (steps + 1) + i
            faces.append((k, k + 1, k + steps + 2, k + steps + 1))
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    for face in mesh.polygons:
        face.use_smooth = True
    mesh.materials.append(made)
    it = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(it)
    return it


def lamp(name, at, color, power, size, kind="POINT", turn=None):
    light = bpy.data.lights.new(name, kind)
    light.color, light.energy = rgb(color)[:3], power
    if kind == "AREA":
        light.shape, light.size, light.size_y = "RECTANGLE", *size
    else:
        light.shadow_soft_size = size
    it = bpy.data.objects.new(name, light)
    it.location = at
    if turn:
        it.rotation_euler = turn
    scene.collection.objects.link(it)
    return it


# --- The room itself, with openings for the windows ---

def wall_with_windows(name, along, at, thick, span, windows):
    """A wall along x (0) or y (1). Windows are (from, to, low, high)."""
    def piece(a, b, low, high):
        near, far = sorted((at, at + thick))
        corners = ((a, near, low), (b, far, high)) if along == 0 else ((near, a, low), (far, b, high))
        box(name, *corners, wall, soft=0)
    edge = span[0]
    for a, b, low, high in windows:
        piece(edge, a, FLOOR, CEILING)
        piece(a, b, FLOOR, low)
        piece(a, b, high, CEILING)
        edge = b
    piece(edge, span[1], FLOOR, CEILING)


def window(along, at, out, a, b, low, high):
    """The frame, the sill and the bars. `out` is which way is outside."""
    def part(p, q, z1, z2, near, far, made=white):
        n, f = sorted((at + out * near, at + out * far))
        corners = ((p, n, z1), (q, f, z2)) if along == 0 else ((n, p, z1), (f, q, z2))
        box("window", *corners, made, soft=0.05)
    part(a, b, low, low + 0.5, 0.3, 1.0)
    part(a, b, high - 0.5, high, 0.3, 1.0)
    part(a, a + 0.5, low, high, 0.3, 1.0)
    part(b - 0.5, b, low, high, 0.3, 1.0)
    part((a + b) / 2 - 0.18, (a + b) / 2 + 0.18, low, high, 0.45, 0.85)
    part(a, b, low + (high - low) * 0.66 - 0.15, low + (high - low) * 0.66 + 0.15, 0.45, 0.85)
    part(a - 0.5, b + 0.5, low - 0.35, low, -0.9, 1.0)
    part(a - 0.8, a, low, high + 0.8, -0.15, 0.05)
    part(b, b + 0.8, low, high + 0.8, -0.15, 0.05)
    part(a - 0.8, b + 0.8, high, high + 0.8, -0.15, 0.05)


box("floor", (LEFT - 2, FRONT - 2, FLOOR - 0.5), (RIGHT + 2, END + 2, FLOOR), floor, soft=0)
box("ceiling", (LEFT - 2, FRONT - 2, CEILING), (RIGHT + 2, END + 2, CEILING + 0.5), plaster, soft=0)
END_WINDOW = (-19.0, -11.0, -1.0, 14.0)
SIDE_WINDOWS = [(-50.0, -34.0, -4.5, 14.0), (-24.0, -8.0, -4.5, 14.0)]
wall_with_windows("end wall", 0, END, 1.6, (LEFT - 1.6, RIGHT + 1.6), [END_WINDOW])
wall_with_windows("left wall", 1, LEFT, -1.6, (FRONT, END), SIDE_WINDOWS)
wall_with_windows("right wall", 1, RIGHT, 1.6, (FRONT, END), [])
wall_with_windows("front wall", 0, FRONT, -1.6, (LEFT - 1.6, RIGHT + 1.6), [])
window(0, END, 1, *END_WINDOW)
for one in SIDE_WINDOWS:
    window(1, LEFT, -1, *one)

for low, high in [((LEFT, END - 0.18, FLOOR), (RIGHT, END, FLOOR + 1.1)), ((LEFT, FRONT, FLOOR), (LEFT + 0.18, END, FLOOR + 1.1)),
                  ((RIGHT - 0.18, FRONT, FLOOR), (RIGHT, END, FLOOR + 1.1)), ((LEFT, FRONT, FLOOR), (RIGHT, FRONT + 0.18, FLOOR + 1.1))]:
    box("skirting", low, high, white)

curtain("end curtain left", (-20.6, END - 1.0), (-17.6, END - 1.0), FLOOR + 0.1, 15.2, linen, 6)
curtain("end curtain right", (-12.4, END - 1.0), (-9.6, END - 1.0), FLOOR + 0.1, 15.2, linen, 6)
box("rail", (-21, END - 1.1, 15.2), (-9.2, END - 0.9, 15.4), brass, soft=0.09)
for a, b, _, _ in SIDE_WINDOWS:
    curtain("curtain", (LEFT + 1.0, a - 2.4), (LEFT + 1.0, a + 1.4), FLOOR + 0.1, 15.2, linen, 7)
    curtain("curtain", (LEFT + 1.0, b - 1.4), (LEFT + 1.0, b + 2.4), FLOOR + 0.1, 15.2, linen, 7)
    box("rail", (LEFT + 0.9, a - 3, 15.2), (LEFT + 1.1, b + 3, 15.4), brass, soft=0.09)


# --- What stands in it ---

# The bookcase, to the right of the tank.
A, B, DEEP, TOP = 11.2, 23.0, 3.2, 15.0
box("side", (A, END - DEEP, FLOOR), (A + 0.35, END, TOP), oak)
box("side", (B - 0.35, END - DEEP, FLOOR), (B, END, TOP), oak)
box("middle", ((A + B) / 2 - 0.15, END - DEEP + 0.1, FLOOR), ((A + B) / 2 + 0.15, END, TOP), oak)
box("back", (A, END - 0.15, FLOOR), (B, END - 0.02, TOP), oak, soft=0)
shelves = [FLOOR + 0.8, FLOOR + 4.9, FLOOR + 8.8, FLOOR + 12.6, FLOOR + 16.2, FLOOR + 19.6, TOP]
for z in shelves:
    box("shelf", (A, END - DEEP, z - 0.35), (B, END, z), oak_across)


def books(x, end, z, room):
    while x < end - 0.4:
        thick, high = dice.uniform(0.22, 0.62), dice.uniform(1.9, 2.9)
        if x + thick > end:
            break
        lean = dice.choice([0, 0, 0, 0, 0.08])
        box("book", (x, END - 0.3 - dice.uniform(1.6, 2.1), z), (x + thick, END - 0.3, z + min(high, room - 0.3)),
            dice.choice(paper), soft=0.03, tilt=lean)
        x += thick + 0.02 + lean * 2.4


def vase(x, y, z, size, made):
    outline = [(0.0, 0.0), (0.5, 0.0), (0.85, 0.5), (0.95, 1.1), (0.7, 1.7), (0.35, 2.0), (0.42, 2.25), (0.36, 2.22), (0.28, 2.0)]
    turned("vase", [(r * size, h * size) for r, h in outline], (x, y, z), made)


def plant(x, y, z, count, length, droop):
    """Long leaves that arch out of a pot."""
    for i in range(count):
        a = i * 2.4 + dice.uniform(-0.3, 0.3)
        long, rise = length * dice.uniform(0.7, 1.1), dice.uniform(0.5, 1.3)
        points, faces = [], []
        for k in range(9):
            t = k / 8
            out = long * t * math.cos(rise * (1 - t * 0.6))
            up = long * (t * math.sin(rise) - droop * t * t)
            wide = 0.09 * long * math.sin(math.pi * min(1, 0.12 + t * 0.9)) + 0.01
            c = Vector((math.cos(a) * out, math.sin(a) * out, up))
            s = Vector((-math.sin(a), math.cos(a), 0)) * wide
            points += [c - s, c + s]
        for k in range(8):
            faces.append((2 * k, 2 * k + 1, 2 * k + 3, 2 * k + 2))
        mesh = bpy.data.meshes.new("leaf")
        mesh.from_pydata(points, [], faces)
        for face in mesh.polygons:
            face.use_smooth = True
        mesh.materials.append(leaf)
        it = bpy.data.objects.new("leaf", mesh)
        it.location = (x, y, z)
        scene.collection.objects.link(it)


halves = [(A + 0.5, (A + B) / 2 - 0.25), ((A + B) / 2 + 0.25, B - 0.5)]
for row, z in enumerate(shelves[:-1]):
    room = shelves[row + 1] - z - 0.35
    for column, (a, b) in enumerate(halves):
        what = (row * 2 + column) % 5
        if what == 1:
            books(a, a + 2.6, z, room)
            vase(b - 1.3, END - 1.5, z, 1.0, clay[row % 4])
        elif what == 3:
            vase(a + 1.0, END - 1.6, z, 0.85, clay[(row + 1) % 4])
            books(a + 2.4, b, z, room)
        elif what == 4:
            turned("pot", [(0, 0), (0.75, 0), (0.9, 1.3), (0.8, 1.3), (0.75, 1.1), (0, 1.1)], (a + 1.4, END - 1.7, z), clay[3])
            plant(a + 1.4, END - 1.7, z + 1.1, 26, 2.0, 0.9)
            books(a + 3.2, b, z, room)
        else:
            books(a, b - dice.uniform(0, 1.2), z, room)

# The floor lamp, to the left of the tank.
LAMP = (-10.4, 2.0)
turned("foot", [(0, 0), (1.3, 0), (1.3, 0.2), (0.2, 0.32), (0.1, 0.5), (0.1, 15.4), (0, 15.4)], (*LAMP, FLOOR), brass)
turned("shade", [(2.1, 0), (1.45, 3.4), (1.43, 3.4), (2.08, 0)], (*LAMP, FLOOR + 13.6), shade)

# Two pictures on the end wall, above the tank.
for x, wide, high, tone in [(-3.6, 5.0, 6.4, "#6c7a68"), (3.4, 5.0, 6.4, "#a9744e")]:
    z = 9.4
    box("frame", (x - wide / 2, END - 0.3, z), (x + wide / 2, END, z + high), oak, soft=0.05)
    box("mount", (x - wide / 2 + 0.3, END - 0.34, z + 0.3), (x + wide / 2 - 0.3, END - 0.2, z + high - 0.3), clay[3], soft=0)
    box("print", (x - wide / 2 + 1.1, END - 0.36, z + 1.2), (x + wide / 2 - 1.1, END - 0.3, z + high - 1.2),
        material("print", tone, 0.8, 0.0), soft=0)
    turned("sun", [(0, 0), (0.7, 0), (0.7, 0.02), (0, 0.02)], (x, END - 0.4, z + high * 0.58), clay[0]).rotation_euler[0] = math.pi / 2

# Behind the one who looks: a sofa, a rug, a low table, a plant and a table to eat at.
box("rug", (-14, -52, FLOOR), (16, -27, FLOOR + 0.15), rug)
box("sofa seat", (-8, -56, FLOOR + 1.0), (16, -46.5, FLOOR + 4.2), sofa_cloth, soft=0.7)
box("sofa back", (-8, -58, FLOOR + 1.0), (16, -54.8, FLOOR + 8.2), sofa_cloth, soft=0.9)
for x in (-9.6, 15.0):
    box("arm", (x, -58, FLOOR + 1.0), (x + 2.6, -46.5, FLOOR + 6.0), sofa_cloth, soft=0.8)
for x, made in [(-6.0, cushion), (10.0, clay[0])]:
    box("cushion", (x, -54.8, FLOOR + 4.2), (x + 4.6, -52.8, FLOOR + 8.4), made, soft=0.9)
box("low table", (-2, -41, FLOOR + 3.4), (10, -34, FLOOR + 3.9), oak_across, soft=0.12)
for x in (-1.2, 8.6):
    for y in (-40.4, -35.2):
        box("leg", (x, y, FLOOR), (x + 0.6, y + 0.6, FLOOR + 3.4), oak)
vase(4, -37, FLOOR + 3.9, 0.9, clay[1])
turned("pot", [(0, 0), (1.9, 0), (2.3, 3.4), (2.1, 3.4), (2.0, 3.0), (0, 3.0)], (-17, -30, FLOOR), clay[1])
plant(-17, -30, FLOOR + 3.0, 60, 9.0, 0.45)
box("cupboard", (RIGHT - 4.2, -46, FLOOR + 1.0), (RIGHT, -22, FLOOR + 7.2), oak, soft=0.1)
vase(RIGHT - 2.2, -27, FLOOR + 7.2, 1.3, clay[2])
turned("shade", [(1.7, 0), (1.1, 2.4), (1.08, 2.4), (1.68, 0)], (RIGHT - 2.2, -42, FLOOR + 10.4), shade)
turned("foot", [(0, 0), (0.9, 0), (1.1, 1.3), (0.3, 2.9), (0.1, 3.4), (0, 3.4)], (RIGHT - 2.2, -42, FLOOR + 7.2), clay[0])
box("door", (18, FRONT, FLOOR), (25, FRONT + 0.3, FLOOR + 20.5), white, soft=0.05)

# The tank and its table are left out of the picture, but not their shadow and light.
unseen = [
    box("table", (-8.8, -4, -0.6), (8.8, 4.4, 0), dark),
    *(box("leg", (x, y, FLOOR), (x + 0.7, y + 0.7, -0.6), dark) for x in (-8.5, 7.8) for y in (-3.7, 3.4)),
]
if EVENING:
    unseen.append(box("soil", (-6, -2.6, 0), (6, 2.6, 1.6), leaf))
for it in unseen:
    it.visible_camera = False

# --- Light ---

world = bpy.data.worlds.new("outside")
scene.world = world
world.use_nodes = True
outside = world.node_tree.nodes["Background"]
if EVENING:
    outside.inputs[0].default_value, outside.inputs[1].default_value = rgb("#5b6f90"), 0.2
    lamp("floor lamp", (*LAMP, FLOOR + 15.0), "#ffcf9c", 620, 0.6)
    lamp("small lamp", (RIGHT - 2.2, -42, FLOOR + 11.4), "#ffcf9c", 420, 0.5)
    lamp("over the sofa", (4, -44, CEILING - 1), "#ffd9b0", 2200, (10, 6), "AREA")
    lamp("shelf light", ((A + B) / 2, END - 2.9, TOP - 0.6), "#ffd9b0", 110, (10, 0.2), "AREA")
    lamp("tank lamp", (0, 0, 6.0), "#fff0dc", 420, (10.5, 0.4), "AREA").visible_camera = False
    scene.view_settings.exposure = 0.8
else:
    outside.inputs[0].default_value, outside.inputs[1].default_value = rgb("#ffcb98"), 1.0
    sun = lamp("sun", (0, 0, 0), "#ffbe85", 9, 0, "SUN", (math.radians(77), 0, math.radians(-62)))
    sun.data.angle = math.radians(0.8)
    lamp("room", (4, -40, CEILING - 1), "#ffe2c4", 5200, (16, 16), "AREA")
    scene.view_settings.exposure = 1.1

# --- The picture ---

camera = bpy.data.cameras.new("all around")
camera.type = "PANO"
try:
    camera.panorama_type = "EQUIRECTANGULAR"
except AttributeError:
    camera.cycles.panorama_type = "EQUIRECTANGULAR"
eye = bpy.data.objects.new("eye", camera)
eye.location = EYE
eye.rotation_euler = (math.pi / 2, 0, 0)  # The end wall is in the middle.
scene.collection.objects.link(eye)
scene.camera = eye

scene.render.engine = "CYCLES"
cards = bpy.context.preferences.addons["cycles"].preferences
for kind in ("METAL", "OPTIX", "CUDA", "HIP", "ONEAPI"):
    try:
        cards.compute_device_type = kind
    except TypeError:
        continue
    cards.get_devices()
    for card in cards.devices:
        card.use = card.type != "CPU"
    scene.cycles.device = "GPU"
    break
scene.cycles.samples = SAMPLES
scene.cycles.use_denoising = True
scene.cycles.max_bounces = 8
scene.cycles.sample_clamp_indirect = 6
scene.render.resolution_x, scene.render.resolution_y = WIDTH, WIDTH // 2
scene.render.resolution_percentage = 100
# Plain light, because the engine adds its own film look.
scene.view_settings.view_transform = "Standard"
scene.render.image_settings.file_format = "JPEG"
scene.render.image_settings.quality = 92
scene.render.filepath = OUT
bpy.ops.render.render(write_still=True)
print("Wrote", OUT)
