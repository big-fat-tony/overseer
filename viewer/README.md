# The 3D replay viewer

Plays a decoded League game again in 3D, without League. Written in Rust, compiled to WebAssembly, drawn with WebGPU (WebGL2 where there is
none). `pnpm viewer` in the repository's folder builds it into `static/viewer`; the page `/review/<game>/replay` loads it.

| Crate | What it does |
|---|---|
| `format` | Reads and writes `.ovr`, a decoded game |
| `player` | What is where at a moment |
| `map` | Heights, walls and brush |
| `scene` | Models, skeletons and movements, and the files they come in (`.ova`) |
| `motion` | Who moves how: running, attacks, spells, shots |
| `render` | Draws it |
| `own` | Our own figures and map, made by code |
| `web` | The viewer in a page: controls, health bars, small map |
| `build` | Builds `web` |
| `clean` | Fails when a private file would get into the repository or a release |

## Models

**Our own** (`own`) are code and ship with overseer. They are not made from the game's files: the shapes are written by hand, and the walls of
the map come from where champions walked in decoded games (`own/examples/trodden.rs`). They leave out the brush.

**A pack** is a folder of `.ova` files. Overseer only reads it. Packs made from League's files hold Riot's work: they
stay on the computer they were made on. What a pack lacks is drawn with our own models.

## Games

Every game has a Review button. What is missing is made ready when it is pressed: the replay is downloaded through the League client, then decoded.
The program that decodes is **not part of overseer**. Overseer calls one that is on the computer already as

    TOOL replay FILE.rofl --out FOLDER --progress --me CHAMPION

which has to write `FOLDER/<game id>.ovr`, and may print `progress <0 to 1> <what it does>`. `--me` is the
number of the champion the user played (Data Dragon's "key"), and left out when overseer does not know it. New replays are decoded by themselves, at low
priority; while a game is running nothing is decoded.

Decoded games, models and program are chosen on the Review page. Not chosen, they are looked for in `overseer-replays/viewer` at the root of a
drive or in the user's folder: the games in it, the models in `cache`, the program as `tool/ovr`. A file `map11.ovmap` beside the games gives the
small map the real river, brush and walls; without it a simpler one is drawn.

## What it shows

Gold, damage, kills, levels, timers and buffs are drawn from what the replay says, never from price lists or rules of the game. What a file does
not hold is left out. Healing is not among it. Tooltips take names and texts of items and abilities from Data Dragon, for the patch of the game;
without internet they lack them. `G` and `D` switch the gold and damage numbers between the followed champion, everybody and nobody.

Under the target button (`H`) are the helpers, each with a switch of its own: attack ranges and free hits, last hits, skill shots that come at you,
their jungler, enemies out of sight, camps taken, key spells, hooks in reach, and when to go in or back off. Those that need more than the replay
says are worked out by the program that decodes it, most of them for all ten players, the coach's notes for the champion given with `--me`; without
them the rest still works. Where a helper has nothing for the followed player, it says so and why.

If Overseer saved where the user's mouse was while they played, "Mouse on your screen" is there too: a small picture of their screen with the mouse in
it. It is not on the map, since where their camera stood is not known. `crates/mouse` has the file and how it is read; the recorder in `src-tauri`
writes it, and a test of each holds against `crates/mouse/contract/minute.mouse`.

## Private files

The viewer builds and is tested with what is in this repository alone. What reads League's files or the decoder's output, and every model made
from League's files, lives in a private repository, which uses the crates here through a link to this folder. Its `hooks/pre-push`, copied into
`.git/hooks`, stops a push of such files to this repository; `ovr-clean` below finds them too.

`.ova`, `.ovr` and `.rofl` files never belong in this repository. `cargo run -p ovr-clean -- repo` looks through every commit, and
`cargo run -p ovr-clean -- release <folder>...` through what is about to ship; CI and the release workflow run both.

Numbers of real matches don't belong here either: the first command refuses them in the current files. Tests and examples use 1000000001 and so
on; a number that only looks like one is listed as `HARMLESS` in `crates/clean/src/main.rs`, with its file and why.
