# Overseer

A Windows companion app for the League of Legends client. It talks to the client's local API
(LCU) and the in-game Live Client API, and runs a set of features you can turn on and off
individually.

## Features

| Feature | What it does |
| --- | --- |
| **Auto Pick/Ban** | Per-role priority lists of picks and bans (drag to reorder). In champ select it hovers, bans and picks for your assigned role, with optional bans to try first for a planned pick. |
| **Rune Picker** | Saved rune pages per champion and role, applied to the client during champ select. |
| **Champion Builds** | Saved item builds (and summoner spells) per champion and role, written into the client as an item set in champ select. |
| **Match Ready Auto-Accept** | Accepts the "match found" prompt once. |
| **Match Stats** | Records every game played on this computer: rank before it, the full match and timeline, and the LP change after it. Can import the client's recent match history. The page charts CS, KDA, gold and diffs over time, early/mid/late game phases, who was stronger in lane minute by minute, and rank with an estimated MMR. |
| **Game Recorder** | Records each game to MP4 (quality, resolution, 30/60 fps, ranked-only options) with the game's events (kills, objectives) as chapters. Detects games through the Live Client API and the game window, so it also picks up a game already in progress. |
| **YouTube Uploads** | Uploads recordings to your own channel (private, unlisted or public), automatically or on demand, paused while you play. Can upload an edited copy: loading screen cut, rune and lane gold panels at the start, item notices during the game. |
| **League / Ingame Event Log** | Show raw client and in-game events, for debugging. |

### YouTube setup

Uploads use **your own Google OAuth client**; Overseer ships none. The YouTube page walks you
through it:

1. In Google Cloud Console, create a project and enable **YouTube Data API v3**.
2. Configure the OAuth consent screen as **External**, add yourself as a test user, then
   **Publish app** so the sign-in does not expire after 7 days.
3. Create an OAuth client of type **Desktop app** and paste its client ID and secret into Overseer.

A new project can upload about 6 videos a day, and YouTube may keep uploads private until the
project passes YouTube's API audit.

The video panels need a **Riot API key** from [developer.riotgames.com](https://developer.riotgames.com/).
A development key lasts 24 hours. The client secret, refresh token and Riot key are stored in
Windows Credential Manager.

Video editing needs `ffmpeg` and `ffprobe` on `PATH`, and Microsoft Edge (it draws the panels).
The recorder also uses `ffmpeg` to embed chapters; without it the chapters are kept in a
`.chapters.txt` next to the video.

## Install

Download the latest release from
[GitHub Releases](https://github.com/big-fat-tony/overseer/releases):

- `Overseer_<version>_x64-setup.exe`: NSIS installer.
- `Overseer_<version>_x64_en-US.zip`: portable version. Needs the
  [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (preinstalled on
  current Windows 10/11).

Each release lists SHA-256 checksums of its assets. Overseer can check for updates and install
them in place (signed updates via the Tauri updater).

## Development

Requirements:

- Windows
- Node 20 and pnpm 9
- Rust **nightly**: pinned by `src-tauri/rust-toolchain.toml` (rustup picks it up). It is needed
  for Cargo's unstable artifact dependencies (`bindeps`, enabled in `src-tauri/.cargo/config.toml`).
- The recorder uses [libobs-recorder](https://github.com/big-fat-tony/libobs-recorder), which runs
  libobs in a separate process (`extprocess_recorder.exe`). Cargo builds that binary as an
  artifact dependency, and the build copies it and libobs to `src-tauri/target/libobs`, which is
  bundled next to `overseer.exe`.
- Optional: `ffmpeg`/`ffprobe` on `PATH` to try chapters and video editing.

```sh
pnpm install
pnpm tauri dev      # run the app with hot reload
pnpm tauri build    # release build and installer
```

Tests and checks:

```sh
pnpm test           # Vitest unit tests (src/**/*.test.js)
pnpm check          # svelte-check
cd src-tauri && cargo test
```

### Layout

- `src/`: SvelteKit (Svelte 5) front end, built as a static site. Feature pages are in
  `src/routes/features/`, Match Stats calculations in `src/lib/stats/`.
- `src-tauri/`: Rust back end. `domain/` holds the feature and event model and ports,
  `application/features/` one module per feature, `adapters/` the LCU, Live Client, Data
  Dragon and recorder integrations.
- `.github/workflows/release.yml`: builds and publishes a release.
