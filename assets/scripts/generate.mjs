#!/usr/bin/env node
// Central QXP icon/asset generator.
//
//   spec/assets/qxp.svg   — the ONE canonical logomark (solid silhouette)
//        |
//        v   node generate.mjs [--platform desktop|ios|all]
//   spec/assets/generated/*   — committed canonical derivatives
//        |
//        v   (fan-out to sibling checkouts)
//   ../../desktop/...   ../../ios/...
//
// All colour/background lives here, not in the svg: a vertical brand
// gradient (#00FF9D -> #22CCAA) painted through the silhouette on an
// opaque dark tile. Rasterisation uses sharp (libvips + librsvg); no
// imagemagick / nix required.
//
// Adding a platform = drop a module in lib/platforms/ and register it in
// PLATFORMS below.

import { fileURLToPath } from "node:url";
import { dirname, resolve, join } from "node:path";
import { loadCanonical } from "./lib/svg.mjs";
import { generateDesktop } from "./lib/platforms/desktop.mjs";
import { generateIos } from "./lib/platforms/ios.mjs";

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url)); // spec/assets/scripts
const ASSETS_DIR = resolve(SCRIPT_DIR, ".."); // spec/assets
const SPEC_ROOT = resolve(ASSETS_DIR, ".."); // spec
const QXP_ROOT = resolve(SPEC_ROOT, ".."); // repo parent (sibling checkouts)

const CANONICAL = join(ASSETS_DIR, "qxp.svg");
const GEN_DIR = join(ASSETS_DIR, "generated");
const gen = (name) => join(GEN_DIR, name);

const PLATFORMS = {
  desktop: (ctx) => generateDesktop({ ...ctx, desktopRoot: join(QXP_ROOT, "desktop") }),
  ios: (ctx) => generateIos({ ...ctx, iosRoot: join(QXP_ROOT, "ios") }),
};

function parseArgs(argv) {
  let platform = "all";
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--platform" || a === "-p") platform = argv[++i];
    else if (a.startsWith("--platform=")) platform = a.slice("--platform=".length);
    else if (a === "--help" || a === "-h") platform = "help";
    else throw new Error(`unknown arg: ${a}`);
  }
  return { platform };
}

async function main() {
  const { platform } = parseArgs(process.argv.slice(2));
  if (platform === "help") {
    console.log("usage: node generate.mjs [--platform desktop|ios|all]");
    return;
  }
  const targets = platform === "all" ? Object.keys(PLATFORMS) : [platform];
  for (const t of targets) {
    if (!PLATFORMS[t]) throw new Error(`unknown platform: ${t} (have: ${Object.keys(PLATFORMS).join(", ")}, all)`);
  }

  const canonical = loadCanonical(CANONICAL);
  const ctx = { canonical, canonicalPath: CANONICAL, gen };
  console.log(`canonical: ${CANONICAL}  viewBox=${canonical.viewBox}  subpaths=${canonical.subpaths.length}`);

  for (const t of targets) {
    console.log(`\n[${t}]`);
    await PLATFORMS[t](ctx);
  }
  console.log("\ndone.");
}

main().catch((e) => {
  console.error(`generate.mjs: ${e.message}`);
  process.exit(1);
});
