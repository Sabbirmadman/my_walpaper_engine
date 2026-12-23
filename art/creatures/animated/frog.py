"""Builds the tree frog: frog.glb for the engine and frog.blend to look at.

    D:/blender/blender.exe --background --factory-startup --python animated/frog.py

The body is sculpted from the measurements of a European tree frog (Hyla arborea) in kits/frog_body.py, painted by
kits/frog_skin.py, and moved by the frog skeleton in kits/frog_kit.py. To make another frog, see kits/FROGS.md.

It is 0.40 long, faces -Y, and stands on the ground with the origin under its middle.
Clips: idle 12 s, hop 1.0 s, swim 1.6 s, walk 1.2 s. All loop and stay in place; the engine moves the frog.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, 'kits'))

from frog_body import TREE_FROG
from frog_kit import grow, save
from frog_skin import TREE_FROG_SKIN

if __name__ == '__main__':
    grow('frog', TREE_FROG, TREE_FROG_SKIN, length=.40)
    save(os.path.join(HERE, 'frog'))
