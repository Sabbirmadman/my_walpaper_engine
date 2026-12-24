// How the picture is drawn: what was chosen for the page, and apart from that
// for the wallpaper on the desktop, which is there all day and so starts light.
// What there is to choose from, the engine says itself (see graphics.rs).

/** The most pictures a second that can be asked for. */
const isFps = (number) => Number.isInteger(number) && number >= 5 && number <= 120;

/** Where something is drawn, and how until something is chosen for it. */
const PLACES = {
  page: { preset: "normal", fps: 24, kept: ["graphics", "fps"] },
  desktop: { preset: "light", fps: 24, kept: ["desktop graphics", "desktop fps"] },
};

/**
 * `settings` keeps texts by their name, and `changed(place, lines)` tells the
 * engine that draws there, as lines for it.
 */
export function createGraphics({ settings, changed }) {
  let list = null;
  const places = Object.fromEntries(Object.entries(PLACES).map(([place, usual]) => {
    const [graphics, fps] = usual.kept.map((name) => settings.setting(name));
    // Before there were more settings, the page had a quality.
    const preset = place === "page" && settings.setting("quality") === "light" ? "light" : usual.preset;
    return [place, { words: graphics ?? `preset ${preset}`, fps: isFps(Number(fps)) ? Number(fps) : usual.fps }];
  }));

  const names = (all) => all.map((one) => one.name).join(", ");
  const offered = (place) => list.settings.filter((one) => place === "page" || !one.only_page);
  const lines = (place) => `graphics ${places[place].words}\nfps ${places[place].fps}`;
  /** A setting that needs another one to be set in some way, and it is not. */
  const fixed = ({ needs }, chosen) => (needs && chosen[needs.setting] !== needs.choice ? needs.why : null);

  /** What is chosen by such words, by the name of each setting. */
  function read(words) {
    let chosen = { ...list.presets.find((one) => one.name === "normal").chooses };
    for (const [, name, choice] of words.matchAll(/(\S+) (\S+)/g)) {
      if (name === "preset") chosen = { ...(list.presets.find((one) => one.name === choice)?.chooses ?? chosen) };
      // An earlier engine may have had what this one doesn't.
      else if (list.settings.find((one) => one.name === name)?.choices.some((one) => one.name === choice)) chosen[name] = choice;
    }
    for (const setting of list.settings) if (fixed(setting, chosen)) chosen[setting.name] = setting.choices[0].name;
    return chosen;
  }

  const presetOf = (place, chosen) => list.presets.find(({ chooses }) => offered(place).every(({ name }) => chooses[name] === chosen[name]))?.name;

  function write(place, chosen) {
    const preset = presetOf(place, chosen);
    places[place].words = preset ? `preset ${preset}` : offered(place).map(({ name }) => `${name} ${chosen[name]}`).join(" ");
    settings.set(PLACES[place].kept[0], places[place].words);
  }

  function choose({ where = "page", preset, settings: single = {}, fps, ...others }) {
    const [odd] = Object.keys(others);
    if (odd) throw new Error(`There is no "${odd}". There are: where, preset, settings, fps.`);
    if (!Object.hasOwn(places, where)) throw new Error("Where has to be page or desktop.");
    if (!single || typeof single !== "object" || Array.isArray(single)) throw new Error("The settings have to be names with what is chosen for each.");
    if (fps !== undefined && !isFps(fps)) throw new Error("The pictures a second have to be a whole number from 5 to 120.");
    const wanted = Object.entries(single);
    if (preset !== undefined || wanted.length) {
      if (!list) throw new Error("The engine is still starting. Try again in a moment.");
      const from = list.presets.find((one) => one.name === preset);
      if (preset !== undefined && !from) throw new Error(`There is no "${preset}" for preset. There are: ${names(list.presets)}.`);
      for (const [name, choice] of wanted) {
        const setting = offered(where).find((one) => one.name === name);
        if (!setting) throw new Error(`There is no setting "${name}". There are: ${names(offered(where))}.`);
        if (!setting.choices.some((one) => one.name === choice)) throw new Error(`There is no "${choice}" for ${name}. There are: ${names(setting.choices)}.`);
      }
      const chosen = { ...(from ? from.chooses : read(places[where].words)), ...single };
      for (const setting of offered(where)) {
        const why = fixed(setting, chosen);
        if (!why) continue;
        const usual = setting.choices[0].name;
        // Whoever changes the other one doesn't have to know about this one.
        if ((single[setting.name] ?? usual) !== usual) throw new Error(why);
        chosen[setting.name] = usual;
      }
      write(where, chosen);
    }
    if (fps !== undefined) {
      places[where].fps = fps;
      settings.set(PLACES[where].kept[1], String(fps));
    }
    changed(where, lines(where));
  }

  function about(place) {
    const chosen = read(places[place].words);
    const settings = offered(place).map(({ name, title, choices, ...setting }) => ({ name, title, choices, chosen: chosen[name], fixed: fixed(setting, chosen) }));
    return { preset: presetOf(place, chosen) ?? "own", settings, fps: places[place].fps };
  }

  return {
    choose,
    lines,
    /** What the engine can do, as it says itself when it starts. */
    offered(now) {
      list = now;
      for (const place of Object.keys(places)) {
        const before = places[place].words;
        write(place, read(before));
        if (places[place].words !== before) changed(place, lines(place));
      }
    },
    about: () => list && { presets: list.presets.map(({ name, title, about }) => ({ name, title, about })), page: about("page"), desktop: about("desktop") },
  };
}
