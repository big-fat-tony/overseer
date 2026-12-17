# Overseer

Tauri 2 app: Rust backend in `src-tauri/`, SvelteKit + Svelte 5 frontend in `src/` (components use the legacy `$:` syntax).

## Packages: pnpm, never npm

This repo is installed with **pnpm 12.29.0**. pnpm is not on PATH; run it through corepack:

```
corepack pnpm@12.29.0 add <package>
corepack pnpm@12.29.0 install
```

Do not run `npm install`: it walks pnpm's `node_modules/.pnpm` tree for 15+ minutes, then fails on the
pnpm-only `link:./src/types` dependency (`EUNSUPPORTEDPROTOCOL`) without changing anything.
pnpm may end with `ERR_PNPM_IGNORED_BUILDS` for esbuild; the packages are still added, and esbuild already works.

## Running the app

- `npm run dev:app` (in its own terminal) runs the app without hot reload.
- `node scripts/dev.mjs reload` builds and restarts it once League is in a safe phase (not in champ
  select or a game). `node scripts/dev.mjs status` says whether it's safe now.
- Checks: `cargo test --lib`, `cargo clippy --lib --tests` and `cargo fmt` in `src-tauri/`;
  `npx vite build` for the frontend.

## UI

Follow `docs/style-guide.md`. Tokens and global classes are in `src/theme.css`; icons are Lucide
(`@lucide/svelte`), never Unicode glyphs or emoji.
