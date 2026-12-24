// The tools an assistant gets over MCP: what each is called, what it does and
// what it takes. `work.mjs` does them.

const text = (description) => ({ type: "string", description });
const wallpaper = text("File name of a wallpaper, such as desert-jar.json. Leave it out for the one that is open.");
const asset = text("The asset's file as find_assets gives it, such as library/fern.glb");
const words = text("What the person asked for, in their own words, or what this change does. Shown beside the wallpaper.");

/** `needs` are the fields that must be there. `reads` marks tools that change nothing. */
const tool = (name, title, description, properties = {}, needs = [], reads = false, loses = false) => ({
  name,
  title,
  description,
  inputSchema: { type: "object", properties, required: needs, additionalProperties: false },
  annotations: { title, readOnlyHint: reads, destructiveHint: loses, openWorldHint: false },
});

export const TOOLS = [
  tool("overview", "See what is there", "The wallpapers, which one is open, how many assets there are of each kind, and the skills. Start here.", {}, [], true),

  tool("open_wallpaper", "Open a wallpaper", "Shows a wallpaper in the app.", { file: wallpaper }, ["file"]),
  tool("read_scene", "Read a scene", "The scene file of a wallpaper. Every object has a name of its own there, which change_scene uses.", { file: wallpaper }, [], true),
  tool("make_scene", "Make a wallpaper",
    "Makes a new wallpaper from a whole scene and opens it. The engine checks it first and says what is wrong with it. Read SCENES.md with read_file before the first one. Start with the ground and the large things and add the rest with change_scene, so that the person can watch it grow.",
    { scene: { type: "object", description: "The whole scene, as SCENES.md describes" }, words }, ["scene"]),
  tool("change_scene", "Change a wallpaper",
    "Changes parts of a scene and leaves the rest alone. The version before is kept for undo_change.",
    {
      file: wallpaper,
      changes: {
        type: "object",
        description: "Only what changes: sky and camera with the fields that change, lights as the whole list, name, description, and materials and objects as {\"name\": the whole new one, or null to remove it}",
        properties: {
          name: { type: "string" },
          description: { type: "string" },
          sky: { type: "object" },
          camera: { type: "object" },
          lights: { type: "array", items: { type: "object" } },
          materials: { type: "object" },
          objects: { type: "object" },
        },
        additionalProperties: false,
      },
      words,
    }, ["changes"]),
  tool("undo_change", "Undo a change", "Goes back to the version before the last change.", { file: wallpaper }),
  tool("check_scene", "Check a wallpaper",
    "Lists everything that clips, floats, hangs over, is buried or sticks out of the glass, the worst first, in mm. Use it after placing things.",
    { file: wallpaper }, [], true),
  tool("check_life", "Check the life in a wallpaper",
    "Lets a wallpaper live for some days without showing it, which takes up to a minute, and says how many of each animal are left, what was eaten and whether a kind died out. Use it after changing who eats what, how many there are or how long they live.",
    { file: wallpaper, days: { type: "number", description: "How many days of the scene, from 1 to 100. 20 if left out" } }, [], true),
  tool("read_graphics", "Read the graphics settings",
    "How the picture is drawn, in the page and for the wallpaper on the desktop: the preset, every single setting with its choices and what is chosen, and the most pictures a second.", {}, [], true),
  tool("set_graphics", "Change the graphics settings",
    "Changes how tanks are drawn in the page or on the desktop, not what is in them. Only do this when the person asks for it, such as for a finer picture or less work for the computer.",
    {
      where: text("page, or desktop for the wallpaper there. Without it, page"),
      preset: text("light, normal or high, which sets everything at once"),
      settings: { type: "object", description: "Single settings with what to choose, by the names that read_graphics gives, such as {\"size\": \"full\"}" },
      pictures_a_second: { type: "number", description: "The most pictures a second, a whole number from 5 to 120. 24 is usual" },
    }),
  tool("look", "Look at a wallpaper",
    "A picture of a wallpaper. Without a camera it shows what is on the person's screen now if that wallpaper is open. With one it looks from there, which is good for checking the back and close by.",
    {
      file: wallpaper,
      camera: {
        type: "object",
        description: "Where to look from. 1 unit is 10 cm",
        properties: {
          position: { type: "array", items: { type: "number" }, minItems: 3, maxItems: 3 },
          target: { type: "array", items: { type: "number" }, minItems: 3, maxItems: 3 },
          fov: { type: "number", description: "Angle of view in degrees, about 35" },
        },
        required: ["position", "target"],
        additionalProperties: false,
      },
    }, [], true),

  tool("find_assets", "Find assets",
    "Models of animals, plants, rocks and wood, pictures for grounds, and rooms, with what each is, its size, pieces, movements and which wallpapers use it.",
    { words: text("What to look for, such as moss or beetle. Leave it out for all"), kind: { type: "string", enum: ["Animals", "Plants", "Rocks and wood", "Grounds", "Rooms and skies", "Other"] } }, [], true),
  tool("look_at_asset", "Look at an asset", "A picture of one asset, or of one piece of it.", { file: asset, piece: text("One piece, such as b") }, ["file"], true),
  tool("describe_asset", "Describe an asset", "Writes down what an asset is, so that it can be found and used rightly. Do this for every asset you add. Fields that are left out stay as they are.",
    {
      file: asset,
      name: text("Short name for the gallery"),
      what: text("What it is and what it suits, in one sentence"),
      kind: { type: "string", enum: ["Animals", "Plants", "Rocks and wood", "Grounds", "Rooms and skies", "Other"] },
      length: { type: "number", description: "For an animal: how long it is in the file, in units of 10 cm" },
      by: text("Who made it"),
      licence: text("Its licence, such as CC0 or CC-BY 4.0"),
      source: text("Where it came from"),
    }, ["file"]),

  tool("list_files", "List files", "Every file in scenes, assets and skills, or in one folder, with its size in bytes. Also what was removed and can be put back.", { folder: text("Such as assets/library") }, [], true),
  tool("read_file", "Read a file", "The text or picture in a file. SCENES.md says how scenes are written, ANIMALS.md how the animals live, and DINOSAURS.md how the dinosaurs behaved.", { path: text("Such as SCENES.md or assets/models.json") }, ["path"], true),
  tool("write_file", "Write a file", "Makes or replaces a text file in scenes, assets or skills. A scene is checked by the engine first.", { path: text("Such as skills/planting/notes.md"), text: text("All of the new text") }, ["path", "text"]),
  tool("add_file", "Add a file", "Copies a model or picture from this computer into the app, such as one that was just made. It never replaces one.", { from: text("The whole path of the file on this computer"), path: text("Where it goes, such as assets/library/ivy.glb") }, ["from", "path"]),
  tool("move_file", "Move or rename a file", "Moves a file. Wallpapers that use it are changed to match.", { from: text("Such as assets/ivy.glb"), to: text("Such as assets/library/ivy.glb") }, ["from", "to"]),
  tool("remove_file", "Remove a file", "Takes a file out. It is kept aside, and restore_file puts it back. An asset that a wallpaper uses stays, unless even_if_used is true.", { path: text("Such as assets/library/ivy.glb"), even_if_used: { type: "boolean" } }, ["path"], false, true),
  tool("restore_file", "Put a file back", "Puts back a file that remove_file took out.", { path: text("Where it was") }, ["path"]),

  tool("read_skill", "Read a skill", "What was learned before about a kind of work, with what was tested and what to avoid. Read the ones that fit before you start.", { name: text("The skill's name, from overview") }, ["name"], true),
  tool("save_skill", "Save a skill", "Keeps what was learned for the next assistant. Improve a skill that fits rather than adding another one, and only write down what was tested.",
    { name: text("Small letters and dashes, such as planting-moss"), description: text("What it holds and when to use it, in one or two sentences"), text: text("The whole skill, in Markdown") }, ["name", "description", "text"]),
];

export const INSTRUCTIONS = `Terrarium shows living 3D terrariums as wallpapers, on this person's computer. With these tools you make and change them while the person watches.

1. Call overview first, and read the skills that fit the work with read_skill.
2. Read SCENES.md with read_file before you write a scene.
3. Use what the asset gallery has: find_assets, and look_at_asset when you are not sure.
4. After placing things, call check_scene and look, and mend what is wrong before you say it is done. Call check_life too when animals live in it.
5. When something new worked, and was tested, keep it with save_skill.

1 unit is 10 cm. Nothing may stick through anything else.`;
