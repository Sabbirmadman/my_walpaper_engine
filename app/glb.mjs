// What is in a model file: its pieces and their sizes, how many triangles they
// have, and its movements. Lengths are in the engine's units of 10 cm.

import { closeSync, openSync, readSync } from "node:fs";

const FLOATS = 5126;

function part(file, from, length) {
  const data = Buffer.alloc(length);
  readSync(file, data, 0, length, from);
  return data;
}

/** Column by column, as glTF has them. */
function times(a, b) {
  return Array.from({ length: 16 }, (_, i) => [0, 1, 2, 3].reduce((sum, k) => sum + a[k * 4 + (i % 4)] * b[(i >> 2) * 4 + k], 0));
}

function matrixOf({ matrix, translation: t = [0, 0, 0], rotation: [x, y, z, w] = [0, 0, 0, 1], scale: s = [1, 1, 1] }) {
  if (matrix) return matrix;
  return [
    (1 - 2 * (y * y + z * z)) * s[0], 2 * (x * y + z * w) * s[0], 2 * (x * z - y * w) * s[0], 0,
    2 * (x * y - z * w) * s[1], (1 - 2 * (x * x + z * z)) * s[1], 2 * (y * z + x * w) * s[1], 0,
    2 * (x * z + y * w) * s[2], 2 * (y * z - x * w) * s[2], (1 - 2 * (x * x + y * y)) * s[2], 0,
    ...t, 1,
  ];
}

/** `{ whole, pieces: [{ name, low, high, triangles }], movements: [{ name, seconds }], low, high, triangles }` */
export function readModel(name) {
  const file = openSync(name, "r");
  try {
    const head = part(file, 0, 20);
    if (head.toString("latin1", 0, 4) !== "glTF") throw new Error("That is not a model file.");
    const length = head.readUInt32LE(12);
    const gltf = JSON.parse(part(file, 20, length).toString("utf8"));
    const { nodes = [], meshes = [], accessors = [], skins = [], animations = [], bufferViews = [] } = gltf;

    const world = [];
    const place = (i, above) => {
      world[i] = above ? times(above, matrixOf(nodes[i])) : matrixOf(nodes[i]);
      for (const child of nodes[i].children ?? []) place(child, world[i]);
    };
    for (const root of gltf.scenes?.[gltf.scene ?? 0]?.nodes ?? []) place(root);

    /** How a skin moves its surface at rest, by its first joint. */
    const bent = ({ joints, inverseBindMatrices: at }) => {
      const list = accessors[at];
      if (list?.componentType !== FLOATS) return world[joints[0]];
      const from = 28 + length + (bufferViews[list.bufferView].byteOffset ?? 0) + (list.byteOffset ?? 0);
      const data = part(file, from, 64);
      return times(world[joints[0]], Array.from({ length: 16 }, (_, i) => data.readFloatLE(i * 4)));
    };

    const pieces = [];
    for (const [i, node] of nodes.entries()) {
      // Those of `a` for further away are `a-1` and `a-2`.
      if (node.mesh === undefined || !world[i] || /-[1-4]$/.test(node.name ?? "")) continue;
      const at = node.skin === undefined ? world[i] : bent(skins[node.skin]);
      const piece = { name: node.name ?? "", low: [Infinity, Infinity, Infinity], high: [-Infinity, -Infinity, -Infinity], triangles: 0 };
      for (const { attributes, indices } of meshes[node.mesh].primitives) {
        const points = accessors[attributes.POSITION];
        piece.triangles += Math.round((indices === undefined ? points.count : accessors[indices].count) / 3);
        for (let corner = 0; corner < 8; corner++) {
          const [x, y, z] = [0, 1, 2].map((axis) => (corner & (1 << axis) ? points.max : points.min)[axis]);
          for (const axis of [0, 1, 2]) {
            const value = at[axis] * x + at[4 + axis] * y + at[8 + axis] * z + at[12 + axis];
            piece.low[axis] = Math.min(piece.low[axis], value);
            piece.high[axis] = Math.max(piece.high[axis], value);
          }
        }
      }
      pieces.push(piece);
    }
    const seconds = ({ samplers }) => Math.max(...samplers.map(({ input }) => accessors[input].max?.[0] ?? 0));
    return {
      pieces,
      // One that bends or moves is used as a whole, and has no pieces to choose.
      whole: skins.length > 0 || animations.length > 0,
      movements: animations.map((one) => ({ name: one.name ?? "", seconds: Number(seconds(one).toFixed(2)) })),
      low: [0, 1, 2].map((axis) => Math.min(...pieces.map((piece) => piece.low[axis]))),
      high: [0, 1, 2].map((axis) => Math.max(...pieces.map((piece) => piece.high[axis]))),
      triangles: pieces.reduce((sum, piece) => sum + piece.triangles, 0),
    };
  } finally {
    closeSync(file);
  }
}
