import { writable } from "svelte/store";
import { listen } from "@tauri-apps/api/event";
import { onMount } from "svelte";

// The newest entries per source, newest first. Everything is also saved to the log files,
// so the pages only need enough to look at what just happened.
const KEEP = 500;
// Entries arrive in bursts (a champ select sends many updates a second): collect them and
// update the page a few times a second instead of once per entry.
const FLUSH_MS = 150;

export const leagueLogs = writable([]);
export const ingameLogs = writable([]);
const stores = { league: leagueLogs, ingame: ingameLogs };

let pending = { league: [], ingame: [] };
let timer = null;
let nextId = 0;

function prepare(entry) {
    const text = JSON.stringify(entry.payload, null, 2);
    return {
        id: nextId++,
        source: entry.source,
        ts: entry.ts ?? Date.now(),
        payload: entry.payload,
        text,
        lower: text.toLowerCase(),
    };
}

function flush() {
    timer = null;
    const batch = pending;
    pending = { league: [], ingame: [] };
    for (const [source, list] of Object.entries(batch)) {
        if (list.length === 0) continue;
        const fresh = list.reverse();
        stores[source].update(old => fresh.concat(old).slice(0, KEEP));
    }
}

let initialized = false;

export function initLogsListener() {
    if (initialized) return;
    initialized = true;

    onMount(async () => {
        const unlisten = await listen("log-entry", event => {
            const list = pending[event.payload.source];
            if (!list) return;
            list.push(prepare(event.payload));
            timer ??= setTimeout(flush, FLUSH_MS);
        });

        return () => {
            unlisten();
            initialized = false;
        };
    });
}

export function clearLogs() {
    pending = { league: [], ingame: [] };
    leagueLogs.set([]);
    ingameLogs.set([]);
}
