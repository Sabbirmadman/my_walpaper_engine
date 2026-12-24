// The text of a scene file: naming its objects, changing parts of it, and
// writing it so that people can read it too.

/** Gives every object a name of its own, so that changes can refer to it. */
export function named(scene) {
  if (!Array.isArray(scene.objects)) throw new Error('"objects" must be a list');
  const used = new Set();
  const objects = scene.objects.map((object) => {
    const base = object.name || object.shape?.type || "object";
    let name = base;
    for (let i = 2; used.has(name); i++) name = `${base} ${i}`;
    used.add(name);
    return { ...object, name };
  });
  return { ...scene, objects };
}

/** A copy of the scene with an answer's changes made. */
export function applied(scene, changes) {
  const result = structuredClone(scene);
  for (const [part, value] of Object.entries(changes)) {
    if (part === "sky" || part === "camera") {
      result[part] = { ...result[part], ...value };
    } else if (part === "lights" || part === "description" || part === "name") {
      result[part] = value;
    } else if (part === "materials") {
      result.materials = { ...result.materials, ...value };
      for (const [name, material] of Object.entries(value)) if (material === null) delete result.materials[name];
    } else if (part === "objects") {
      const edits = Array.isArray(value) ? value.map((object) => [object.name, object]) : Object.entries(value);
      for (const [name, object] of edits) {
        const at = result.objects.findIndex((old) => old.name === name);
        if (object === null) {
          if (at >= 0) result.objects.splice(at, 1);
        } else if (at >= 0) {
          result.objects[at] = { ...object, name };
        } else {
          result.objects.push({ ...object, name });
        }
      }
    } else {
      throw new Error(`"${part}" is not a part of a scene`);
    }
  }
  return result;
}

/** JSON with short things on one line, so that people can read and edit it. */
export function pretty(value) {
  const line = (item) => {
    if (Array.isArray(item)) return `[${item.map(line).join(", ")}]`;
    if (item === null || typeof item !== "object") return JSON.stringify(item);
    const parts = Object.entries(item).map(([key, inner]) => `${JSON.stringify(key)}: ${line(inner)}`);
    return parts.length ? `{ ${parts.join(", ")} }` : "{}";
  };
  const write = (item, indent, open) => {
    const flat = line(item);
    if (item === null || typeof item !== "object" || (!open && flat.length + indent.length <= 130)) return flat;
    const inner = `${indent}  `;
    const [first, last] = Array.isArray(item) ? "[]" : "{}";
    const parts = Array.isArray(item)
      ? item.map((part) => inner + write(part, inner))
      : Object.entries(item).map(([key, part]) => `${inner}${JSON.stringify(key)}: ${write(part, inner, open && key === "objects")}`);
    return parts.length ? `${first}\n${parts.join(",\n")}\n${indent}${last}` : flat;
  };
  return `${write(value, "", true)}\n`;
}

/** Where a value that starts at `at` ends. */
function endOf(text, at) {
  if (!/["[{]/.test(text[at])) return at + /^[^\s,\]}]*/.exec(text.slice(at, at + 400))[0].length;
  const token = /"(?:[^"\\]|\\.)*"|[[\]{}]/g;
  token.lastIndex = at;
  let deep = 0;
  do {
    const [found] = token.exec(text) ?? [];
    if (!found) throw new Error("The scene file ends too early.");
    if (found === "[" || found === "{") deep++;
    else if (found === "]" || found === "}") deep--;
  } while (deep);
  return token.lastIndex;
}

/** The parts of the list or object that starts at `at`: `[{ key, start, from, to }]`, `start` being before the key. */
function partsOf(text, at) {
  const parts = [];
  const skip = (i) => i + /^[\s,:]*/.exec(text.slice(i))[0].length;
  for (let i = skip(at + 1); !/[\]}]/.test(text[i]); ) {
    const start = i;
    let key = parts.length;
    if (text[at] === "{") {
      const end = endOf(text, i);
      key = JSON.parse(text.slice(i, end));
      i = skip(end);
    }
    const to = endOf(text, i);
    parts.push({ key, start, from: i, to });
    i = skip(to);
  }
  return parts;
}

/**
 * The text of a scene with other numbers of some objects, and everything else as
 * it was written. `counts` is a map from an object's place in the list.
 */
export function recounted(text, counts) {
  const find = (at, key) => partsOf(text, at).find((part) => part.key === key);
  const objects = partsOf(text, find(text.indexOf("{"), "objects").from);
  const changes = [...counts].map(([i, count]) => {
    const { from } = objects[i];
    const scatter = find(from, "scatter");
    // An animal of its own becomes the first of many. It finds its place itself.
    if (!scatter) return { from: find(from, "roam").start, to: find(from, "roam").start, put: `"scatter": {"count": ${count}, "area": [1, 1]}, ` };
    return { ...find(scatter.from, "count"), put: String(count) };
  });
  for (const { from, to, put } of changes.sort((a, b) => b.from - a.from)) text = text.slice(0, from) + put + text.slice(to);
  return text;
}
