"""Makes the nests and prehistoric plants: blender -b --factory-startup -P make_grove.py -- [names]. OUT is the folder."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
from grove_kit import LEVEL, save  # noqa: E402

wanted = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
for name in wanted or ['nests', 'horsetails', 'ferns', 'cycad', 'tree_fern', 'araucaria', 'feather_palm', 'dead_log',
                       'big_tree_fern', 'tall_horsetails', 'fiddleheads', 'driftwood', 'red_fern']:
    if name == 'nests':
        from nests import nests as make
    else:
        import plants
        import tank_plants
        make = getattr(tank_plants if hasattr(tank_plants, name) and not hasattr(plants, name) else plants, name)
    everything = {}
    for level in (0, 1, 2):
        LEVEL[0] = level
        made, parts, how = make()
        picture = picture if level else made
        everything.update({part + (f'-{level}' if level else ''): p for part, p in parts.items()})
    save(os.environ.get('OUT', HERE), name, picture, dict(sorted(everything.items())), how)
