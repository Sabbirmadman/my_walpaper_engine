// Where the finished app keeps everything a person makes. It stays there when
// the app is replaced by a newer one.

import path from "node:path";

const { HOME, LOCALAPPDATA, XDG_DATA_HOME, TERRARIUM_HOME } = process.env;
const PLACES = {
  darwin: () => path.join(HOME, "Library/Application Support"),
  win32: () => LOCALAPPDATA,
  linux: () => XDG_DATA_HOME || path.join(HOME, ".local/share"),
};

export const homeFolder = () => TERRARIUM_HOME || path.join(PLACES[process.platform](), "Terrarium");
/** Written while the app is open, so that the MCP bridge can find it. */
export const addressFile = (root) => path.join(root, "target", "live", "address.json");
