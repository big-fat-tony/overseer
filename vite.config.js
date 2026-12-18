import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";

const ROOT = path.dirname(fileURLToPath(import.meta.url));

// Top-level folders the dev server watches. Everything else at the top (tools/ alone holds 130k+
// files of training data, plus docs/, promo/, build/) is skipped: crawling it at start-up filled
// Node's file-system threads, so the first page load waited 30-90 s on its own module reads.
const WATCHED = new Set(["src", "static", ".svelte-kit"]);

/** Whether the file watcher skips this path: anything inside a top-level folder not in WATCHED. */
function unwatched(file) {
  const rel = path.relative(ROOT, file);
  if (!rel || rel.startsWith("..") || path.isAbsolute(rel)) return false;
  const parts = rel.split(path.sep);
  return parts.length > 1 && !WATCHED.has(parts[0]);
}

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [sveltekit()],

  // Prepare these before the first page load. Vite otherwise finds them while the app is
  // loading, then asks the page to reload: without hot reload (scripts/dev.mjs) that request
  // never arrives, and the page is stuck on files Vite now refuses, so navigation stops working.
  optimizeDeps: {
    include: [
      "@tauri-apps/api/core",
      "@tauri-apps/api/event",
      "@tauri-apps/api/window",
      "@tauri-apps/plugin-opener",
      "@tauri-apps/plugin-dialog",
      "svelte-dnd-action",
      "@lucide/svelte",
    ],
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    // scripts/dev.mjs turns hot reload off: the app reloads only when it says so.
    // @ts-expect-error process is a nodejs global
    hmr: process.env.OVERSEER_NO_HMR
      ? false
      : host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`, and every other folder the app isn't built from
      ignored: ["**/src-tauri/**", unwatched],
    },
    // Compile the app shell while scripts/dev.mjs builds the Rust side, so the window's first
    // load doesn't wait on it.
    warmup: {
      clientFiles: ["./src/routes/+layout.svelte", "./src/routes/+page.svelte"],
    },
  },
}));
