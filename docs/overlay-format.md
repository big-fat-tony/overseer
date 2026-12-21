# Review overlay (format v1)

Overseer's player draws this file live over a recording (`src/lib/components/ReviewOverlay.svelte`,
helpers in `src/lib/videos/overlay.js`), so a rule change means re-writing a JSON file, not
re-rendering a video. Layers switch on and off in the player (Layers button, `V` for all).

## Where it lives

Beside the recording: `A:\Videos\league_recordings\<name>.mp4` -> `<name>.overlay.json`.
The Tauri command `review_overlay(path)` (src-tauri/src/application/youtube_commands.rs) reads it
for a recording the app knows; no file means no overlay and no Layers button.

## Making one from the vision prototype

    python overlay/convert.py (in overseer-training) tools/vision/out/ashe_vs_caitlyn_thresh_cd.json "A:/Videos/league_recordings/2026-12-18_17-03 Ashe.mp4" --clip-start 110

`--clip-start` = recording second at the clip's frame 0 (the prototype's clip starts 110 s into the
recording; `gameS = videoS + 33.42` and the sidecar's `gameStartS` 76.58 agree). `--step 2` (default)
keeps every 2nd frame; the player interpolates. Rings are re-derived from each detection's box with
`tools/vision/camera_calib.json` (fitted to the game's own attack-range indicator): feet = box
bottom-centre + the calibrated offset, ring = ground circle of range + 65 (what the game draws), then an
ellipse fitted to its projection (fit error < 2 px, integer rounding). `--camera FILE` picks another
camera JSON; `--camera analysis` keeps the camera the analysis JSON was made with. Data Dragon is
asked for the champions' spell icon file names (public static data only).

## Format

```jsonc
{
  "version": 1,
  "source": { "w": 2560, "h": 1440 },        // pixel space of every coordinate below
  "recording": "2026-12-18_17-03 Ashe.mp4",
  "time": { "base": "recording_s", ... },    // every t / t0 / t1 = seconds into the recording
  "ddragon": { "version": "16.24.1" },       // icon URL: cdn/<version>/img/spell/<icon>
  "legend": [{ "state": "window", "color": "#1e8cff", "text": "Blue: ..." }],
  "frames": [{                                // sorted by t; positions interpolated by unit id
    "t": 210.0,
    "units": [{
      "id": 6, "name": "Thresh", "team": "self|ally|enemy",
      "feet": [x, y], "box": [x0, y0, x1, y1], "range": 450,
      "ring": { "cx", "cy", "rx", "ry", "rot" },   // ellipse; rot radians, clockwise (y down)
      "state": null | "window" | "triangle" | "danger" | "hook",
      "label": "Thresh 450"
    }]
  }],
  "ability_rows": [{                          // drawn above that champion's box (box top-left)
    "champion": "Thresh", "anchor": "box_top_left",
    "segments": [{ "t0", "t1", "level",       // one segment per change
      "abilities": [{ "key": "Q", "icon": "ThreshQ.png", "tracked": true /* key ability: gold border */,
        "seen": true, "cd": 19.0 /* total */,
        "state": "up|assumed_up|cooldown|assumed_up_actually_cd|not_learned|not_tracked|known_not_learned",
        "ready_at": 228.5,                     // cooldown: remaining = ready_at - t
        "really_ready_at": 0 }] }]            // assumed_up_actually_cd: "really Ns"
  }],
  "flags": [{ "t0", "t1", "type", "text", "color" }],   // warnings, held at least 0.75 s
  "flag_anchor": { "x": 1013, "y": 320, "line": 64 },
  "jungle": null | [{ "t0", "t1", "text", "pos"?: [x, y], "color"? }],
  "waves":  null | [{ "t0", "t1", "text"?, "pos"?: [x, y], "color"? }]
}
```

Null/empty `jungle` or `waves` greys out that layer's switch. A live analysis should write the same
shape (it can append frames as it goes; `t` is still the recording/video second).

## Minion units (last-hit brackets)

Enemy minions go in the same `frames[].units[]` list as champions, with `kind: "minion"`. The player
draws a `>` left and a `<` right of the bar (about 3 px from its ends at 1440p, as tall as the bar),
following the bar between frames by `id` like the rings follow champions. Nothing is drawn at a
position frozen on the screen: after a death, keep sending the unit (for about 1 s) at where the
minion was, moved with the camera.

```jsonc
{
  "id": "m17",                 // unique per minion (string or number, never a champion's id)
  "kind": "minion",
  "team": "enemy",
  "bar": [x0, y0, x1, y1],     // the whole bar container (not just the red fill), source px
  "fill": 0.42,                // health fraction 0..1 (optional; not drawn)
  "type": "caster|melee|siege|super",   // optional; shown with the "Minion types" debug layer
  "truth": { ... },            // optional, anything (e.g. replay ground truth); not drawn
  "state": null                // no brackets
         | "next"              // grey: the next one to last-hit
         | "hitnow"            // white: one auto kills it now ("killable" = the same)
         | "last_hit"          // green: your last hit (death colours pop, then fade over 1 s)
         | "support"           // yellow: a support item's execute gave it to you
         | "missed",           // red: lost (a guess)
  "since": 0.2,                // death states: seconds since the death (drives the pop and fade)
  "low_conf": true,            // optional: brackets drawn dashed (a guess)
  "float": "+1" | "-1",        // optional: a CS won / lost, rising above the bar (green / red)
  "float_since": 0.2           // seconds since the float started (else `since`); gone after 1 s
}
```

Since the live layers (tools/live), a minion unit can also carry:

```jsonc
{
  "state": "hitnow",           // white wins over grey when both apply
  "next": true,                // grey: predicted to die next (rank 0, or a second within 0.35 s)
  "dies_in": 0.8,              // seconds to the predicted death (with `next`)
  "type": "caster",            // one per track (a vote of body crops), not per frame
  "type_low_conf": true        // the vote hasn't settled yet
}
```

Layers: "Hit now" draws white, "Dies next" grey, "Last hits" the death colours and floats; "Minion
types" (off by default, debug) writes `type` beside each bar. Both switches are greyed out when no frame has a minion unit. The player
reads the overlay file again each time a video is opened, so a rewritten file shows without
restarting Overseer.

## Jungle, hooks and player stats (live)

```jsonc
"jungle": [{ "id": 3, "t0": 412.1, "t1": 412.6, "champion": "Ekko",
             "pos": [2270, 1169],          // last sighting on the minimap, source px
             "seen_t": 410.0,              // when he was seen there
             "r0": 10.3, "grow": 11.3,     // reach circle: r0 + grow x (t - seen_t), source px
             "warn": true, "text": "Ekko could be near", "color": "#ff8c00" }],
"casts":  [{ "id": 1, "t0": 382.65, "t1": 384.15, "champion": "Thresh", "key": "Q",
             "source": "castdet|stun", "conf": 0.85 }],
"frames": [{ "t": 380.0, "units": [...], "player": { "level": 4, "ad": 78.2, "as": 0.867, "crit": 0,
             "source": "items|panel", "panel_ad": 78 } }]   // `player` about once a second
```

A prepared file's jungle spans (`text`, `pos` only) draw as before. "Hooks" marks a cast at its caster
for 1.5 s; "Player stats" (debug, off) writes the readout over the HUD's stats panel.
