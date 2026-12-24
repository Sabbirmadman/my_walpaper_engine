# young_skin.py IN.glb OUT.glb PREVIEW.png [--stripes N]
# Gives a young animal its own colour picture: lighter, softer, pale belly and
# broken bands over the back. It knows where on the body each texel lies.
import io, json, struct, sys
import numpy as np
from PIL import Image

src, out, preview = sys.argv[1:4]
bands = float(sys.argv[sys.argv.index('--stripes') + 1]) if '--stripes' in sys.argv else 7.0

blob = open(src, 'rb').read()
json_len = struct.unpack_from('<I', blob, 12)[0]
gltf = json.loads(blob[20:20 + json_len])
binary = blob[20 + json_len + 8:]


def accessor(i):
    a = gltf['accessors'][i]
    v = gltf['bufferViews'][a['bufferView']]
    kind = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[a['componentType']]
    size = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[a['type']]
    step = v.get('byteStride', 0) or np.dtype(kind).itemsize * size
    start = v.get('byteOffset', 0) + a.get('byteOffset', 0)
    raw = np.frombuffer(binary, np.uint8, count=step * (a['count'] - 1) + np.dtype(kind).itemsize * size, offset=start)
    rows = np.lib.stride_tricks.as_strided(raw, (a['count'], np.dtype(kind).itemsize * size), (step, 1))
    data = np.frombuffer(rows.tobytes(), kind).reshape(a['count'], size).astype(np.float64)
    if a.get('normalized'):
        data /= np.iinfo(kind).max
    return data


material = gltf['materials'][0]
texture = gltf['textures'][material['pbrMetallicRoughness']['baseColorTexture']['index']]
image_index = texture.get('source', texture.get('extensions', {}).get('EXT_texture_webp', {}).get('source'))
image = gltf['images'][image_index]
view = gltf['bufferViews'][image['bufferView']]
start = view.get('byteOffset', 0)
colour = np.asarray(Image.open(io.BytesIO(binary[start:start + view['byteLength']])).convert('RGB'), np.float64)
height, width = colour.shape[:2]

where = np.full((height, width, 3), np.nan)
up = np.zeros((height, width))
for mesh in gltf['meshes']:
    for prim in mesh['primitives']:
        pos = accessor(prim['attributes']['POSITION'])
        uv = accessor(prim['attributes']['TEXCOORD_0']) % 1.0
        nor = accessor(prim['attributes']['NORMAL'])
        idx = accessor(prim['indices']).astype(int).ravel()
        for tri in idx.reshape(-1, 3):
            t = uv[tri] * (width, height) - 0.5
            lo = np.floor(t.min(0) - 2).astype(int).clip(0, [width - 1, height - 1])
            hi = np.ceil(t.max(0) + 2).astype(int).clip(0, [width - 1, height - 1])
            (x0, y0), (x1, y1), (x2, y2) = t
            det = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
            if abs(det) < 1e-9:
                continue
            xs, ys = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1))
            a = ((y1 - y2) * (xs - x2) + (x2 - x1) * (ys - y2)) / det
            b = ((y2 - y0) * (xs - x2) + (x0 - x2) * (ys - y2)) / det
            c = 1 - a - b
            near = (a > -0.06) & (b > -0.06) & (c > -0.06)
            inside = (a >= 0) & (b >= 0) & (c >= 0)
            # A rim around each island, so that no seam shows.
            take = inside | (near & np.isnan(where[ys, xs, 0]))
            w = np.stack([a, b, c], -1)[take]
            where[ys[take], xs[take]] = w @ pos[tri]
            up[ys[take], xs[take]] = w @ nor[tri][:, 1]

known = ~np.isnan(where[..., 0])
low, high = np.nanmin(where.reshape(-1, 3), 0), np.nanmax(where.reshape(-1, 3), 0)
at = np.nan_to_num((where - low) / (high - low))
x, y, z = at[..., 0], at[..., 1], at[..., 2]

# Softer: less contrast, lighter and warmer.
mean = colour[known].mean(0)
soft = mean + (colour - mean) * 0.55
warm = np.array([205.0, 176.0, 128.0])
soft = soft * 0.55 + warm * 0.45
# Pale belly, where the skin looks down or lies low.
belly = np.clip((-up - 0.05) / 0.6, 0, 1) * np.clip((0.75 - y) / 0.4, 0, 1)
soft += (np.array([232.0, 214.0, 172.0]) - soft) * (belly * 0.7)[..., None]
# Broken bands over back and tail.
wave = np.sin((z * bands + 0.22 * np.sin(x * 23.0 + z * 31.0) + 0.12 * np.sin(y * 41.0)) * 2 * np.pi)
band = np.clip((wave - 0.15) / 0.55, 0, 1) * np.clip((y - 0.42) / 0.25, 0, 1) * np.clip((up + 0.45) / 0.7, 0, 1)
soft += (np.array([112.0, 74.0, 48.0]) - soft) * (band * 0.62)[..., None]
new = np.where(known[..., None], soft, colour * 0.55 + warm * 0.45)
new = Image.fromarray(new.clip(0, 255).astype(np.uint8))
new.save(preview)

# The new picture takes the old one's place; everything after it moves up.
buf = io.BytesIO()
mime = image.get('mimeType', 'image/png')
new.save(buf, 'JPEG' if 'jpeg' in mime else 'WEBP' if 'webp' in mime else 'PNG', **({'quality': 90} if 'png' not in mime else {}))
data = buf.getvalue()
parts, offset = [], 0
for i, v in enumerate(gltf['bufferViews']):
    old = binary[v.get('byteOffset', 0):v.get('byteOffset', 0) + v['byteLength']]
    if i == image['bufferView']:
        old = data
    v['byteOffset'], v['byteLength'] = offset, len(old)
    parts.append(old + b'\0' * (-len(old) % 4))
    offset += len(parts[-1])
gltf['buffers'][0]['byteLength'] = offset
text = json.dumps(gltf, separators=(',', ':')).encode()
text += b' ' * (-len(text) % 4)
body = struct.pack('<II', len(text), 0x4E4F534A) + text + struct.pack('<II', offset, 0x004E4942) + b''.join(parts)
open(out, 'wb').write(struct.pack('<III', 0x46546C67, 2, 12 + len(body)) + body)
print('texels on the body', int(known.sum()), '| file', len(blob) // 1024, '->', (12 + len(body)) // 1024, 'KB', mime)
