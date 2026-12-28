import { availableParallelism } from "node:os";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const THREADS = Math.min(6, availableParallelism());

// The tests are of plain modules. Without the app's own set-up (vite.config.js) and in a few threads
// that go from file to file they take well under half the time. vitest.setup.js keeps the files apart.
export default defineConfig({
  resolve: { alias: { $lib: fileURLToPath(new URL("./src/lib", import.meta.url)) } },
  test: {
    include: ["src/**/*.test.js"],
    setupFiles: ["./vitest.setup.js"],
    pool: "threads",
    isolate: false,
    // (as many from the start: vitest 3 breaks off when it ends one that is idle)
    minWorkers: THREADS,
    maxWorkers: THREADS,
  },
});
