"""Name every League item icon in a screenshot by matching pixels against Data Dragon's icons.

Usage:
    python scripts/identify_items.py <screenshot.png> [--build "Miss Fortune"] [--threshold 0.8]

Every Summoner's Rift shop item icon from the latest patch is slid over the screenshot at a range
of sizes (OpenCV normalized cross-correlation, inner 80% of the icon so frames and borders don't
matter). The best non-overlapping matches are listed row by row, left to right, with their score
and the runner-up, so a close call is visible instead of guessed. Price is printed for checking
against the numbers under the icons, never used to decide.

With --build, the rows are compared, in order, with the blocks of that overseer item build
(read from overseer's settings file), and any difference is listed.

Needs: pip install opencv-python-headless
Icons are cached per patch in %LOCALAPPDATA%/overseer-item-icons/<patch>/.
"""

import argparse
import json
import os
import sys
import urllib.request
from pathlib import Path

import cv2
import numpy as np

DDRAGON = "https://ddragon.leagueoflegends.com"
_APP_DIR = Path(os.environ.get("APPDATA", "")) / "bigfatlp.overseer"
# overseer.json since the settings rename; older installs only have overseer-test.json
SETTINGS = next((p for p in (_APP_DIR / "overseer.json", _APP_DIR / "overseer-test.json") if p.exists()),
                _APP_DIR / "overseer.json")
CACHE = Path(os.environ.get("LOCALAPPDATA", Path.home() / ".cache")) / "overseer-item-icons"


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=30) as r:
        return r.read()


def shop_items():
    """{id: item} for the latest patch's Summoner's Rift shop, plus the patch and its icon folder."""
    version = json.loads(fetch(f"{DDRAGON}/api/versions.json"))[0]
    folder = CACHE / version
    folder.mkdir(parents=True, exist_ok=True)
    data_file = folder / "item.json"
    if not data_file.exists():
        data_file.write_bytes(fetch(f"{DDRAGON}/cdn/{version}/data/en_US/item.json"))
    data = json.loads(data_file.read_text(encoding="utf-8"))["data"]
    items = {
        id_: it
        for id_, it in data.items()
        if len(id_) <= 4
        and it.get("maps", {}).get("11")
        and it.get("gold", {}).get("purchasable")
        and it.get("inStore", True) is not False
    }
    return version, folder, items


def icon(version: str, folder: Path, id_: str):
    path = folder / f"{id_}.png"
    if not path.exists():
        path.write_bytes(fetch(f"{DDRAGON}/cdn/{version}/img/item/{id_}.png"))
    return cv2.imread(str(path), cv2.IMREAD_COLOR)


def inner(img, keep=0.8):
    h, w = img.shape[:2]
    dy, dx = int(h * (1 - keep) / 2), int(w * (1 - keep) / 2)
    return img[dy : h - dy, dx : w - dx]


def candidates(shot, icons, sizes, threshold):
    """Every (score, id, x, y, size) where an icon matches at or above `threshold`."""
    found = []
    for id_, img in icons.items():
        for size in sizes:
            tpl = inner(cv2.resize(img, (size, size), interpolation=cv2.INTER_AREA))
            if tpl.shape[0] > shot.shape[0] or tpl.shape[1] > shot.shape[1]:
                continue
            res = cv2.matchTemplate(shot, tpl, cv2.TM_CCOEFF_NORMED)
            ys, xs = np.where(res >= threshold)
            margin = (size - tpl.shape[0]) // 2
            for x, y in zip(xs, ys):
                found.append((float(res[y, x]), id_, int(x) - margin, int(y) - margin, size))
    return found


def runner_up(shot, icons, spot, name_of):
    """The best score of a differently named item at this spot."""
    x, y, size = spot["box"]
    pad = 3
    crop = shot[max(0, y - pad) : y + size + pad, max(0, x - pad) : x + size + pad]
    best = None
    for id_, img in icons.items():
        if name_of(id_) == name_of(spot["id"]):
            continue
        tpl = inner(cv2.resize(img, (size, size), interpolation=cv2.INTER_AREA))
        if tpl.shape[0] > crop.shape[0] or tpl.shape[1] > crop.shape[1]:
            continue
        score = float(cv2.matchTemplate(crop, tpl, cv2.TM_CCOEFF_NORMED).max())
        if best is None or score > best[1]:
            best = (id_, score)
    return best


def overlaps(a, b):
    ax, ay, asz = a
    bx, by, bsz = b
    w = min(ax + asz, bx + bsz) - max(ax, bx)
    h = min(ay + asz, by + bsz) - max(ay, by)
    return w > 0 and h > 0 and w * h > 0.3 * min(asz, bsz) ** 2


def pick(found, name_of):
    """Best match per icon spot, with the best score of a differently named item there."""
    found.sort(key=lambda f: -f[0])
    spots = []
    for score, id_, x, y, size in found:
        box = (x, y, size)
        spot = next((s for s in spots if overlaps(s["box"], box)), None)
        if spot is None:
            spots.append({"box": box, "id": id_, "score": score, "runner": None})
        elif spot["runner"] is None and name_of(id_) != name_of(spot["id"]):
            spot["runner"] = (id_, score)
    return spots


def rows(spots):
    """Spots grouped into rows (by vertical overlap), each left to right, rows top to bottom."""
    out = []
    for s in sorted(spots, key=lambda s: s["box"][1]):
        y, size = s["box"][1], s["box"][2]
        row = next((r for r in out if abs(r[0]["box"][1] - y) < size / 2), None)
        if row is None:
            out.append([s])
        else:
            row.append(s)
    return [sorted(r, key=lambda s: s["box"][0]) for r in out]


def stored_build(name):
    data = json.loads(SETTINGS.read_text(encoding="utf-8"))
    for b in data.get("item_builds", []):
        if b.get("name", "").lower() == name.lower() or name.lower() in [c.lower() for c in b.get("champions", [])]:
            return b
    sys.exit(f"No item build named {name!r} in {SETTINGS}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("screenshot")
    ap.add_argument("--build", help="overseer item build (name or champion) to compare with")
    ap.add_argument("--threshold", type=float, default=0.8, help="lowest match score kept (0-1)")
    ap.add_argument("--min-size", type=int, default=24, help="smallest icon size in pixels")
    ap.add_argument("--max-size", type=int, default=96, help="largest icon size in pixels")
    args = ap.parse_args()

    shot = cv2.imread(args.screenshot, cv2.IMREAD_COLOR)
    if shot is None:
        sys.exit(f"Can't read {args.screenshot}")

    version, folder, items = shop_items()
    icons = {id_: icon(version, folder, id_) for id_ in items}
    name_of = lambda id_: items[id_]["name"]

    # Find the icon size with a coarse pass, then search finely around it.
    coarse = candidates(shot, icons, range(args.min_size, args.max_size + 1, 6), args.threshold - 0.1)
    if not coarse:
        sys.exit("No item icons found. Try a lower --threshold or other --min-size/--max-size.")
    best = sorted(coarse, key=lambda f: -f[0])[: max(5, len(coarse) // 20)]
    size = int(np.median([f[4] for f in best]))
    spots = pick(candidates(shot, icons, range(size - 4, size + 5), args.threshold), name_of)
    for s in spots:
        s["runner"] = runner_up(shot, icons, s, name_of)
    found_rows = rows(spots)

    print(f"Patch {version}, icons about {size}px\n")
    low = 0
    for r, row in enumerate(found_rows, 1):
        print(f"Row {r}")
        for i, s in enumerate(row, 1):
            it = items[s["id"]]
            note = ""
            if s["runner"]:
                rid, rscore = s["runner"]
                gap = s["score"] - rscore
                note = f"   next: {name_of(rid)} {rscore:.2f}"
                if gap < 0.1:
                    note += "   <-- CLOSE, check by eye"
                    low += 1
            print(f"  {i}. {it['name']:<28} {s['id']:>5}  {it['gold']['total']:>5}g  score {s['score']:.2f}{note}")
        print()

    if args.build:
        build = stored_build(args.build)
        blocks = build.get("blocks", [])
        print(f"Compared with overseer build {build.get('name')!r}:")
        same = True
        for r, row in enumerate(found_rows):
            seen = [s["id"] for s in row]
            if r >= len(blocks):
                print(f"  Row {r + 1}: not in the build: {', '.join(name_of(i) for i in seen)}")
                same = False
                continue
            want = blocks[r].get("items", [])
            if [name_of(i) for i in seen] != [items[i]["name"] if i in items else i for i in want]:
                same = False
                print(f"  Row {r + 1} vs block {blocks[r].get('title')!r}:")
                for k in range(max(len(seen), len(want))):
                    a = name_of(seen[k]) if k < len(seen) else "-"
                    b = (items[want[k]]["name"] if want[k] in items else want[k]) if k < len(want) else "-"
                    print(f"    {'  ' if a == b else '!='} {k + 1}. screenshot {a:<28} build {b}")
        for b in blocks[len(found_rows):]:
            print(f"  Block {b.get('title')!r} has no row in the screenshot")
        if same:
            print("  Every row matches its block.")
    if low:
        print(f"\n{low} close call(s): look at those icons before trusting them.")


if __name__ == "__main__":
    main()
