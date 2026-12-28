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
| **WAD Swap** | Off unless turned on. Wears any skin: pick a skin per champion and, once you lock that champion, its package is made from your game's own files (the way Rose's library packages are) and built into the game's WADs with Rose's skin rules: each file goes into an existing slot with that slot's exact size and checksum, so every archive's table of contents stays the game's. Can also use .fantome skin packages from a folder, or ready patched WADs (a folder laid out like `Game/DATA/FINAL`). The patched files go in during champ select, and the game's own files go back a few seconds after the match has loaded; the running game keeps reading the patched ones. Keeps a copy of each original next to it (as big as the WAD), made once and again after a game update. |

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

Next to the version in the top bar, choose the update channel:

- **Stable**: published releases.
- **Nightly**: a build of every push to `main` ([Nightly](https://github.com/big-fat-tony/overseer/releases/tag/nightly)
  pre-release), for testing changes before a release. Switching back to Stable offers the latest
  release, even if it is older than the nightly you run.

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
- `.github/workflows/ci.yml`: lint and tests on every pull request, and for every nightly.
- `.github/workflows/release.yml`: builds and publishes nightlies and releases (below).

### What's new

Every change a player notices gets one small file in `changes/next`, named after it, in the same commit:

```toml
kind = "new"            # new, better or fixed
text = "What is different, in one or two lines for a player."
where = "Where in the app"
test = "What to try."
known = "What is still wrong."   # only if there is something
```

Plain words, no names of players and no match numbers. `changes/tool` collects them when a nightly is made: new is every file that is
not in the commit of the tag `nightly`, and that tag's message holds the versions before. So nobody has to move or delete files
after a nightly (old ones may go at any time), a nightly that failed or was stopped leaves its entries to the next, and **a push
without a new file is tested but makes no nightly**. The last 20 versions are built into the app and written into `latest.json`.

### Releasing

- **Nightly**: automatic. Every push to `main` that brings something new (above; Markdown alone never counts) builds
  `<next patch>-nightly.<run>`, replaces the files of the `nightly` pre-release and its
  `latest.json`, which apps on the Nightly channel update from. The lint and tests run beside the
  build, and nothing is published unless they pass. A newer push cancels a nightly still building.
  Publishing (`.github/release.sh`) removes the old files only once the new ones are there. If it fails,
  *Re-run failed jobs* within a day repeats it without a new build.
- **Stable**: Actions → Release → *Run workflow* on `main`, or

  ```sh
  gh workflow run release.yml                    # next patch, e.g. 0.2.1 -> 0.2.2
  gh workflow run release.yml -f version=0.3.0   # a version of your choice
  ```

  It builds, creates the GitHub release `v<version>` (and its tag) with generated notes, and
  points the stable updater (the gist every installed version reads) at it. No manual tagging.

`src-tauri/decoder.json` names the decoder a version is made with: two commits, each by its whole name, and a number for what its
games have in them. Overseer updates the decoder on the PC to that one by itself, so the commits have to be out before the push.

Both reuse one Rust cache that nightly builds save, so a release compiles little more than the
`overseer` crate itself.
