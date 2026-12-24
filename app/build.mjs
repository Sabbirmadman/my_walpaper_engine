// Makes the standalone app: target/Terrarium.app, with the engine, the artwork
// and everything else inside. For now only on a Mac.
//
//   node app/build.mjs

import { execFileSync } from "node:child_process";
import { chmodSync, constants, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";

if (process.platform !== "darwin") {
  console.error("This makes the Mac app, so it needs a Mac. Elsewhere, use: node tools/live.mjs");
  process.exit(1);
}

const VERSION = "0.1.0";
const root = path.resolve(import.meta.dirname, "..");
const engine = path.join(root, "engine");
const bundle = path.join(root, "target", "Terrarium.app");
const resources = path.join(bundle, "Contents/Resources");
const programs = path.join(bundle, "Contents/MacOS");
const run = (program, options, cwd = root) => execFileSync(program, options, { cwd, stdio: "inherit" });
// Shares the space on disk with the original where it can.
const copy = (from, to, filter) => cpSync(from, to, { recursive: true, filter, mode: constants.COPYFILE_FICLONE });

const cargo = path.join(homedir(), ".cargo/bin/cargo");
run(existsSync(cargo) ? cargo : "cargo", ["build", "--release"], engine);

rmSync(bundle, { recursive: true, force: true });
for (const folder of [programs, path.join(resources, "bin"), path.join(resources, "skills"), path.join(resources, "licences")]) {
  mkdirSync(folder, { recursive: true });
}

copy(path.join(engine, "target/release/terrarium-engine"), path.join(resources, "bin/terrarium-engine"));
const node = realpathSync(process.execPath);
copy(node, path.join(resources, "bin/node"));
for (const file of readdirSync(path.join(resources, "bin"))) chmodSync(path.join(resources, "bin", file), 0o755);

for (const file of readdirSync(import.meta.dirname).filter((name) => name !== "mac" && name !== "build.mjs")) {
  copy(path.join(import.meta.dirname, file), path.join(resources, "app", file));
}
for (const guide of ["SCENES.md", "ANIMALS.md", "DINOSAURS.md"]) copy(path.join(engine, guide), path.join(resources, guide));
if (existsSync(path.join(engine, "skills"))) copy(path.join(engine, "skills"), path.join(resources, "skills"));
copy(path.join(engine, "scenes"), path.join(resources, "scenes"));
// The raw scans are only needed to make the models in the library.
const assets = path.join(engine, "assets");
copy(assets, path.join(resources, "assets"), (file) => file !== path.join(assets, "models"));

const licence = path.join(path.dirname(node), "../LICENSE");
if (existsSync(licence)) copy(licence, path.join(resources, "licences/node.txt"));
copy(path.join(root, "art/creatures/found/ready/CREDITS.txt"), path.join(resources, "licences/models.txt"));

// The icon, in every size a Mac asks for.
const work = mkdtempSync(path.join(tmpdir(), "terrarium-"));
const icons = path.join(work, "icon.iconset");
mkdirSync(icons);
for (const size of [16, 32, 128, 256, 512]) {
  for (const [scale, name] of [[1, ""], [2, "@2x"]]) {
    const out = path.join(icons, `icon_${size}x${size}${name}.png`);
    execFileSync("sips", ["-z", size * scale, size * scale, path.join(import.meta.dirname, "mac/icon.png"), "--out", out].map(String), { stdio: "ignore" });
  }
}
run("iconutil", ["-c", "icns", icons, "-o", path.join(resources, "icon.icns")]);
rmSync(work, { recursive: true });

writeFileSync(path.join(bundle, "Contents/Info.plist"), `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Terrarium</string>
  <key>CFBundleIdentifier</key><string>app.terrarium.wallpapers</string>
  <key>CFBundleExecutable</key><string>Terrarium</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.entertainment</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
`);
run("swiftc", ["-O", "-swift-version", "5", path.join(import.meta.dirname, "mac/main.swift"), "-o", path.join(programs, "Terrarium")]);
// Signed for this Mac only. Giving it to others needs an Apple developer account.
run("codesign", ["--force", "--sign", "-", bundle]);
console.log(`Made ${path.relative(process.cwd(), bundle) || bundle}`);
