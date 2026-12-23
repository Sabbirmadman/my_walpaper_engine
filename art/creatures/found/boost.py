"""Boosts the colours of our own gecko and snail like the found animals. Only the colour pictures inside the GLB change;
body, skeleton, shine and relief stay byte for byte the same.   python boost.py gecko|snail     (export/<animal>.glb -> found/ready/<animal>.glb)"""
import sys, os, io, json, struct, numpy as np
from PIL import Image
NAME = sys.argv[1]; HERE = os.path.dirname(os.path.abspath(__file__)); SRC = f'{HERE}/../export/{NAME}.glb'; OUT = f'{HERE}/ready/{NAME}.glb'
# material: brightness of the middle and the brightest 5%, mean saturation, tint
LOOK = {'gecko': {'Day gecko': (.58, .82, .78, (1.0, 1.0, .95)), 'Golden iris': (.50, .80, .80, (1.05, 1, .9)), 'Palate and gingiva': (.56, .78, .55, (1, 1, 1)), 'Tongue.001': (.58, .80, .58, (1, 1, 1))},
        'snail': {'Reticulate foot': (.53, .80, .56, (1.05, 1.0, .88)), 'Amber whorls': (.50, .82, .80, (1.05, 1.0, .88))}}[NAME]
def lin(c): return np.where(c <= .04045, c / 12.92, ((np.maximum(c, 0) + .055) / 1.055) ** 2.4)
def srgb(c): return np.where(c <= .0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - .055)
Yw = np.array([.2126, .7152, .0722]); CT = {5121: 'u1', 5123: 'u2', 5125: 'u4', 5126: 'f4'}; NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}
b = open(SRC, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); B = b[28 + n:]; V = j['bufferViews']
def acc(i):
    a = j['accessors'][i]; v = V[a['bufferView']]; k = NC[a['type']]; d = np.dtype('<' + CT[a['componentType']])
    return np.ndarray((a['count'], k), d, B, v.get('byteOffset', 0) + a.get('byteOffset', 0), (v.get('byteStride') or k * d.itemsize, d.itemsize)).copy()
new = {}
for m in j['meshes']:
    for q in m['primitives']:
        mt = j['materials'][q['material']]
        if mt['name'] not in LOOK: continue
        mid, hi, want, tint = LOOK[mt['name']]; im = j['images'][j['textures'][mt['pbrMetallicRoughness']['baseColorTexture']['index']]['source']]; v = V[im['bufferView']]; o = v.get('byteOffset', 0)
        pic = Image.open(io.BytesIO(B[o:o + v['byteLength']])).convert('RGB'); c = lin(np.asarray(pic) / 255.); H, W = c.shape[:2]
        P = acc(q['attributes']['POSITION']).astype(float); T = acc(q['attributes']['TEXCOORD_0']); I = acc(q['indices'])[:, 0].astype(int).reshape(-1, 3)
        area = np.linalg.norm(np.cross(P[I[:, 1]] - P[I[:, 0]], P[I[:, 2]] - P[I[:, 0]]), axis=1); r = np.random.default_rng(1); f = r.choice(len(I), 60000, p=area / area.sum()); w = r.dirichlet((1, 1, 1), 60000)
        uv = (T[I[f]] * w[:, :, None]).sum(1) % 1; s = c[(uv[:, 1] * (H - 1)).astype(int), (uv[:, 0] * (W - 1)).astype(int)]; y5, y50, y95 = np.percentile(srgb(s @ Yw), [5, 50, 95])
        def grade(c, gain):
            xs = np.array([0, y5, y50, y95, max(1., y95 + .01)]) + np.arange(5) * 1e-4; ys = np.array([.055, max(.10, min(y5 * mid / y50, mid * .6)), mid, max(hi if y95 > y50 * 1.15 else mid * 1.25, mid + .05), .96])
            k = np.minimum(lin(np.interp(srgb(c @ Yw), xs, ys)) / np.maximum(c @ Yw, 1e-4), 14); c = c * k[..., None]; lum = (c @ Yw)[..., None]; least = c.min(-1, keepdims=True)
            room = np.maximum(lum * .96 / np.maximum(lum - least, 1e-6), 1); return np.clip(np.maximum(lum + (c - lum) * np.minimum(gain, room), 0) * tint, 0, 1)
        def sat(c): g = srgb(c); return float(((g.max(-1) - g.min(-1)) / np.maximum(g.max(-1), 1e-4)).mean())
        for gain in np.linspace(.4, 3, 53):
            if sat(grade(s, gain)) >= want: break
        a = grade(s, gain); print(mt['name'], 'before', np.round([y5, y50, y95], 2), round(sat(s), 2), 'after', np.percentile(srgb(a @ Yw), [5, 50, 95]).round(2), round(sat(a), 2), 'gain', round(float(gain), 2))
        e = io.BytesIO(); Image.fromarray((srgb(grade(c, gain)) * 255).round().clip(0, 255).astype('u1')).save(e, 'JPEG', quality=94, subsampling=0); assert im['mimeType'] == 'image/jpeg'; new[im['bufferView']] = e.getvalue()
D = b''
for i, v in enumerate(V):
    d = new.get(i) or B[v.get('byteOffset', 0):v.get('byteOffset', 0) + v['byteLength']]; D += b'\0' * (-len(D) % 4); v['byteOffset'] = len(D); v['byteLength'] = len(d); D += d
D += b'\0' * (-len(D) % 4); j['buffers'][0]['byteLength'] = len(D); J = json.dumps(j, separators=(',', ':')).encode(); J += b' ' * (-len(J) % 4)
open(OUT, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(J) + len(D)) + struct.pack('<I4s', len(J), b'JSON') + J + struct.pack('<I4s', len(D), b'BIN\0') + D); print('DONE', len(D))
