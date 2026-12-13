// Rebuilds every packaged icon from src/brand/mark.ts.
//
//   node --experimental-strip-types scripts/brand-icons.mjs
//
// Writes brand/app-icon.svg and public/favicon.svg, then runs `tauri icon`,
// which renders src-tauri/icons/* (png, ico, icns) from the SVG.
import { mkdirSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { markDocument } from "../src/brand/mark.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
mkdirSync(join(root, "brand"), { recursive: true });
// 1024 canvas with a 4% transparent margin, matching the previous icon.
writeFileSync(join(root, "brand/app-icon.svg"), markDocument(1024, 40));
writeFileSync(join(root, "public/favicon.svg"), markDocument(512, 0));
execFileSync("npx", ["tauri", "icon", "brand/app-icon.svg"], { cwd: root, stdio: "inherit" });
