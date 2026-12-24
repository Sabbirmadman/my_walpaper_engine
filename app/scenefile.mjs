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
