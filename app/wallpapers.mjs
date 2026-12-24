// The wallpapers' database: who made each one and from which words, its picture
// for the gallery, what is switched off in it, and its earlier versions. The
// scenes themselves stay files, so that they can be edited by hand.

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

const TABLES = `
  CREATE TABLE IF NOT EXISTS wallpapers (
    file        TEXT PRIMARY KEY,           -- in the scenes folder
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    maker       TEXT NOT NULL DEFAULT '',   -- the assistant that made it, or nothing if it came with the app
    words       TEXT NOT NULL DEFAULT '',   -- what the person asked for
    lamp        TEXT NOT NULL DEFAULT '',   -- colour of its first light
    sky         TEXT NOT NULL DEFAULT '[]', -- colours to show until there is a picture
    hidden      TEXT NOT NULL DEFAULT '[]', -- names of the things that are switched off
    favourite   INTEGER NOT NULL DEFAULT 0,
    removed     INTEGER NOT NULL DEFAULT 0, -- left out of the gallery; the file stays
    made        INTEGER NOT NULL,           -- all times in milliseconds
    changed     INTEGER NOT NULL,
    opened      INTEGER NOT NULL DEFAULT 0,
    picture     BLOB,
    pictured    INTEGER NOT NULL DEFAULT 0,
    source      TEXT NOT NULL DEFAULT ''    -- what the picture was made from, see pictures.mjs
  ) STRICT;
  CREATE TABLE IF NOT EXISTS versions (
    id    INTEGER PRIMARY KEY,
    file  TEXT NOT NULL REFERENCES wallpapers(file) ON DELETE CASCADE,
    scene TEXT NOT NULL,                    -- the whole file as it was before
    words TEXT NOT NULL DEFAULT '',         -- the change that was then asked for
    maker TEXT NOT NULL DEFAULT '',
    saved INTEGER NOT NULL
  ) STRICT;
  CREATE INDEX IF NOT EXISTS versions_of ON versions(file, id);
  CREATE TABLE IF NOT EXISTS settings (name TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
`;
/** Earlier versions kept of each wallpaper. */
const VERSIONS = 50;

const color = (value) => (/^#[0-9a-f]{6}$/i.test(value ?? "") ? value : "");

export function openWallpapers({ db, scenes, starters }) {
  db.exec(TABLES);
  // Older databases don't have this one yet.
  const has = db.prepare("SELECT 1 FROM pragma_table_info('wallpapers') WHERE name = 'source'").get();
  if (!has) db.exec("ALTER TABLE wallpapers ADD COLUMN source TEXT NOT NULL DEFAULT ''");
  const statements = new Map();
  const sql = (text) => statements.get(text) ?? statements.set(text, db.prepare(text)).get(text);

  const files = () => (existsSync(scenes) ? readdirSync(scenes).filter((file) => file.endsWith(".json")) : []);

  /** Reads what is new in the scenes folder. */
  function sync() {
    for (const file of files()) {
      const { mtimeMs, birthtimeMs } = statSync(path.join(scenes, file), { throwIfNoEntry: false }) ?? {};
      if (!mtimeMs) continue; // It was just taken away.
      const changed = Math.round(mtimeMs);
      const known = sql("SELECT changed FROM wallpapers WHERE file = ?").get(file);
      if (known?.changed === changed) continue;
      let scene;
      try {
        scene = Object(JSON.parse(readFileSync(path.join(scenes, file), "utf8")));
      } catch {
        continue; // Half written, or a mistake that the engine will report.
      }
      const about = {
        file,
        name: String(scene.name || file.replace(/\.json$/, "").replaceAll("-", " ")),
        description: String(scene.description ?? ""),
        lamp: color([scene.lights].flat().find((light) => color(light?.color))?.color),
        sky: JSON.stringify([scene.sky?.top, scene.sky?.horizon, scene.sky?.ground].map(color).filter(Boolean)),
        changed,
      };
      sql(`INSERT INTO wallpapers (file, name, description, lamp, sky, made, changed)
           VALUES (:file, :name, :description, :lamp, :sky, :made, :changed)
           ON CONFLICT (file) DO UPDATE SET name = :name, description = :description, lamp = :lamp, sky = :sky, changed = :changed`)
        .run({ ...about, made: Math.round(birthtimeMs || mtimeMs) });
      const ready = path.join(starters, file.replace(/\.json$/, ".jpg"));
      if (!known && existsSync(ready)) savePicture(file, readFileSync(ready));
    }
  }

  const plain = (row) => ({
    ...row,
    sky: JSON.parse(row.sky),
    hidden: JSON.parse(row.hidden),
    favourite: Boolean(row.favourite),
    removed: Boolean(row.removed),
    hasPicture: Boolean(row.hasPicture),
  });
  const ABOUT = "file, name, description, maker, words, lamp, sky, hidden, favourite, removed, made, changed, opened, pictured, source, picture IS NOT NULL AS hasPicture";

  /** Those whose file is there, the latest first. */
  function all() {
    const there = new Set(files());
    return sql(`SELECT ${ABOUT} FROM wallpapers ORDER BY made DESC, name`).all().filter(({ file }) => there.has(file)).map(plain);
  }

  function one(file) {
    const row = sql(`SELECT ${ABOUT} FROM wallpapers WHERE file = ?`).get(file);
    return row && plain(row);
  }

  function savePicture(file, picture, source = "") {
    sql("UPDATE wallpapers SET picture = ?, pictured = ?, source = ? WHERE file = ?").run(picture, Date.now(), source, file);
  }

  return {
    sync,
    all,
    one,
    has: (file) => files().includes(file),
    savePicture,
    picture: (file) => sql("SELECT picture FROM wallpapers WHERE file = ?").get(file)?.picture,
    opened: (file) => sql("UPDATE wallpapers SET opened = ? WHERE file = ?").run(Date.now(), file),
    favourite: (file, on) => sql("UPDATE wallpapers SET favourite = ? WHERE file = ?").run(on ? 1 : 0, file),
    remove: (file, on) => sql("UPDATE wallpapers SET removed = ? WHERE file = ?").run(on ? 1 : 0, file),
    hide: (file, names) => sql("UPDATE wallpapers SET hidden = ? WHERE file = ?").run(JSON.stringify(names), file),
    made(file, maker, words) {
      sync();
      sql("UPDATE wallpapers SET maker = ?, words = ? WHERE file = ?").run(maker, words, file);
    },
    setting: (name) => sql("SELECT value FROM settings WHERE name = ?").get(name)?.value,
    set: (name, value) =>
      sql("INSERT INTO settings VALUES (?, ?) ON CONFLICT (name) DO UPDATE SET value = excluded.value").run(name, value),
    /** Earlier versions, for undoing. They outlive a restart. */
    history: {
      has: (file) => Boolean(sql("SELECT 1 FROM versions WHERE file = ? LIMIT 1").get(file)),
      push(file, scene, words, maker) {
        sql("INSERT INTO versions (file, scene, words, maker, saved) VALUES (?, ?, ?, ?, ?)").run(file, scene, words, maker, Date.now());
        sql(`DELETE FROM versions WHERE file = ?1 AND id NOT IN
             (SELECT id FROM versions WHERE file = ?1 ORDER BY id DESC LIMIT ${VERSIONS})`).run(file);
      },
      pop(file) {
        const last = sql("SELECT id, scene FROM versions WHERE file = ? ORDER BY id DESC LIMIT 1").get(file);
        if (last) sql("DELETE FROM versions WHERE id = ?").run(last.id);
        return last?.scene;
      },
    },
  };
}
