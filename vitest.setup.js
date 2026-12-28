import { vi } from "vitest";

// Before each test file. Files share a thread (vitest.config.js), but nothing in it: each reads its
// modules anew, without what the file before put in their place, and has the real clock.
vi.resetModules();
vi.useRealTimers();
