// What was learned about making wallpapers, kept so that the next assistant
// knows it from the start. A skill is a folder with a SKILL.md, in the same
// form that Claude uses elsewhere: its name and when to use it on top, then the
// text. Other files beside it can hold more.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";

const NAME = /^[a-z0-9]+(-[a-z0-9]+)*$/;

/** The lines between the two `---` at the top, and the rest. */
export function readSkill(text) {
  const [, top, body] = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/) ?? [null, "", text];
  const value = (name) => top.match(new RegExp(`^${name}:\\s*(.*)$`, "m"))?.[1].trim().replace(/^"(.*)"$/, "$1") ?? "";
  return { name: value("name"), description: value("description"), text: body.trim() };
}

export function listSkills(root) {
  const folder = path.join(root, "skills");
  if (!existsSync(folder)) return [];
  return readdirSync(folder)
    .filter((name) => existsSync(path.join(folder, name, "SKILL.md")))
    .sort()
    .map((name) => {
      const more = readdirSync(path.join(folder, name), { recursive: true }).filter((file) => file !== "SKILL.md" && path.extname(file));
      return { name, description: readSkill(readFileSync(path.join(folder, name, "SKILL.md"), "utf8")).description, files: more };
    });
}

/** The text of a SKILL.md. */
export function writeSkill({ name, description, text }) {
  if (!NAME.test(name ?? "")) throw new Error("Name a skill with small letters and dashes, such as planting-moss.");
  if (!description?.trim() || !text?.trim()) throw new Error("A skill needs a description that says when to use it, and a text.");
  return `---\nname: ${name}\ndescription: ${description.trim().replace(/\s+/g, " ")}\n---\n\n${text.trim()}\n`;
}
