# WTL wiki

A wiki about bot lane, built from Bot Lane Academy (bot.weteachleague.com, "WTL") and similar coaching. It follows
Karpathy's "LLM wiki" pattern: Claude reads sources once, files what they say into wiki pages, and keeps those pages
current, so later questions start from the wiki instead of re-finding and re-transcribing videos.

The content is paid course material for the user's own use: everything here except this file and `.gitignore` stays
out of git.

## Layout

- `raw/`: sources, exactly as fetched. Never edit them; add new ones.
  - `raw/transcripts/<name>.md`: one per video. Frontmatter has `title`, `source` (the video URL, or `unknown`), `course`, `transcribed` (how it was made) and `kind: transcript`. Lines start with `[mm:ss]`.
  - `raw/pages/<name>.md`: text lessons copied from the site, with the same frontmatter and `kind: page`.
- `wiki/`: pages Claude writes and maintains.
  - `index.md`: the catalog. It lists every wiki page and every raw source with one line each, grouped by kind. Read it first.
  - `log.md`: an append-only record of what was ingested or changed and when. Newest entries go at the bottom.
  - `champions/<champion>.md`: one page per champion: identity, supports, matchups and builds, each claim citing its source.
  - `supports/<champion>.md`: one page per support: identity, which marksmen they want, drafting and tier lists, each claim citing its source.
  - `concepts/<topic>.md`: support classes, drafting, lane types, trading patterns and similar topics.
  - `overseer.md`: how the wiki feeds Overseer's settings (bans, pick conditions, builds).

## Search: qmd

The folder is the qmd collection `wtl` (`qmd collection add docs/wtl-wiki --name wtl`).

- `qmd query "<question>" -c wtl` (hybrid search, best results) or `qmd search "<words>" -c wtl` (keywords only, fast).
- `qmd get <path>:<line>:<count>` reads part of a document.
- After adding or changing files, run `qmd update` and then `qmd embed`.

## Ingesting a source

1. **Find it.** Use Claude in Chrome on bot.weteachleague.com; the user is signed in. Lesson pages hold a cloudfront `.mp4`. Builds come from https://bot.weteachleague.com/builds/.
2. **Transcribe it.** Use faster-whisper small.en on CPU at idle priority (see `transcribe.py` in a session scratchpad, or rewrite it). For YouTube, download the existing captions with yt-dlp.
3. **Store it.** Save the result as `raw/transcripts/<name>.md` with the frontmatter above.
4. **File it.** Update every wiki page the source affects. Cite claims as `[name](../../raw/transcripts/<name>.md)`, adjusting the relative path to the page's folder. Mark anything inferred, rather than said by a coach, as *(inferred)*.
5. **Record it.** Add the source and any new pages to `index.md`, and append a dated line to `log.md`.
6. **Re-index.** Run `qmd update && qmd embed`.

## Answering a question

1. Read `wiki/index.md`, then the relevant pages.
2. Use `qmd query` for anything the pages don't cover, and read the raw source it finds.
3. If the answer is worth keeping, file it as a page or a section, and log it.

## Lint (now and then)

- Look for contradictions between pages, and claims with no source.
- Look for champions mentioned often that have no page of their own.
- Check that `index.md` matches the files on disk.
- Look for pages a newer source makes out of date, such as patch tier lists.
