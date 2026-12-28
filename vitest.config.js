import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// The tests are of plain modules. Without the app's own set-up (vite.config.js) and in threads they
// take half the time.
export default defineConfig({
  resolve: { alias: { $lib: fileURLToPath(new URL("./src/lib", import.meta.url)) } },
  test: { include: ["src/**/*.test.js"], pool: "threads" },
});
