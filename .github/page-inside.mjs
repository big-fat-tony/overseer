// node page-inside.mjs PAGE EXE: every file of the page has to be built into the app. Without it the window stays empty, and
// nobody could update from there. Tauri keeps the files under their paths ("/index.html"), which stand in the exe as they are.
import { readdirSync, readFileSync } from "node:fs";

const [page, exe] = process.argv.slice(2);
const app = readFileSync(exe);
const files = readdirSync(page, { recursive: true, withFileTypes: true })
  .filter((f) => f.isFile())
  .map((f) => `${f.parentPath}/${f.name}`.replaceAll("\\", "/").slice(page.length));
const must = ["/index.html", /^\/viewer\/.*\.wasm$/, /^\/_app\/immutable\/.*\.js$/];
const none = must.filter((m) => !files.some((f) => (m instanceof RegExp ? m.test(f) : m === f)));
const missing = files.filter((f) => !app.includes(f));
if (none.length || missing.length) {
  console.log(`::error::the page is not whole. Not in ${page}: ${none.join(" ") || "-"}; not in the app: ${missing.slice(0, 9).join(" ") || "-"}`);
  process.exit(1);
}
console.log(`all ${files.length} files of the page are in the app (${(app.length / 1e6).toFixed(1)} MB)`);
