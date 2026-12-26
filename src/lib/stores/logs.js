import { writable } from "svelte/store";
import { listen } from "@tauri-apps/api/event";
import { logFeedOpen, logFeedClose, logFeedClear } from "$lib/commands.js";

// The newest entries per source, newest first, while that source's log page is open. The app
// keeps them otherwise (log_feed.rs): the client sends tens of MB when a game ends, and taking
// that in here on every page froze the review.
const KEEP = 500;
// Entries arrive in bursts (a champ select sends many updates a second): collect them and
// update the page a few times a second instead of once per entry.
const FLUSH_MS = 150;

export const leagueLogs = writable([]);
export const ingameLogs = writable([]);
const stores = { league: leagueLogs, ingame: ingameLogs };

function prepare(entry) {
    const text = JSON.stringify(entry.payload, null, 2);
    return { ...entry, text, lower: text.toLowerCase() };
}

/**
 * Fills a source's store while its page is open: what came before, then what comes in.
 * @param {"league" | "ingame"} source
 * @returns {() => void} stops it and lets the entries go
 */
export function watchLogs(source) {
    const store = stores[source];
    let pending = [];
    let timer = null;
    let stopped = false;
    let unlisten = null;

    function flush() {
        timer = null;
        const fresh = pending.reverse().map(prepare);
        pending = [];
        store.update(old => fresh.concat(old).slice(0, KEEP));
    }

    (async () => {
        const off = await listen("log-entry", event => {
            if (stopped || event.payload.source !== source) return;
            pending.push(event.payload);
            timer ??= setTimeout(flush, FLUSH_MS);
        });
        if (stopped) return off();
        unlisten = off;
        const before = await logFeedOpen(source);
        if (stopped) return logFeedClose(source);
        // entries that came in while this was asked for can be in both
        const last = before.at(-1)?.id ?? -1;
        pending = before.concat(pending.filter(e => e.id > last));
        clearTimeout(timer);
        flush();
    })().catch(e => console.warn("log page:", e));

    return () => {
        stopped = true;
        clearTimeout(timer);
        unlisten?.();
        logFeedClose(source).catch(() => {});
        store.set([]);
    };
}

export function clearLogs() {
    logFeedClear().catch(() => {});
    leagueLogs.set([]);
    ingameLogs.set([]);
}
