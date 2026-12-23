"""Tries the frog kit on two other frogs. Leave out the last word to make both.

    D:/blender/blender.exe --background --factory-startup --python animated/kits/try_frogs.py -- grown

grown:  a red-eyed tree frog, made from other measurements and colours.
fitted: a frog that was modelled elsewhere (../../source/frog.blend), which only gets the skeleton and the movements.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from frog_body import RED_EYED_FROG
from frog_kit import fit, grow, save
from frog_skin import RED_EYED_SKIN

POINTS = {
    'snout': (-.201, .130), 'vent': (.185, .090), 'neck': (-.080, .125), 'middle': (.020, .110), 'width': .085, 'height': .058,
    'leg': [(.046, .108, .072), (.164, .066, .072), (.252, .162, .072), (.341, .144, .072)],
    'toes': [[(.369, .113, .072), (.394, .083, .072)], [(.379, .124, .072), (.424, .102, .072)], [(.384, .136, .072), (.437, .125, .072)],
             [(.383, .148, .072), (.434, .151, .072)], [(.379, .162, .072), (.414, .180, .072)]],
    'arm': [(.056, -.058, .094), (.118, -.032, .084), (.179, -.066, .078)],
    'fingers': [[(.200, -.099, .075), (.218, -.130, .073)], [(.210, -.091, .075), (.245, -.117, .072)],
                [(.216, -.080, .075), (.257, -.095, .072)], [(.218, -.067, .075), (.254, -.066, .073)]],
    'eye': (.074, -.140, .171), 'eye_size': .0255,
}

wanted = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else ['grown', 'fitted']
if 'grown' in wanted:
    grow('red_eyed_frog', RED_EYED_FROG, RED_EYED_SKIN, length=.40)
    save(os.path.join(HERE, 'examples', 'red_eyed_frog'))
if 'fitted' in wanted:
    fit('fitted_frog', os.path.join(HERE, '..', '..', 'source', 'frog.blend'), POINTS, length=.4014)
    save(os.path.join(HERE, 'examples', 'fitted_frog'))
