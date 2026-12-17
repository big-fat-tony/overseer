<script>
    import { openLogFolder } from "$lib/commands.js"
    import { Search, Pause, Play, FolderOpen, ChevronDown, ScrollText } from "@lucide/svelte"

    /** Newest first, each with its JSON already as `text` and lowercased as `lower`. */
    export let entries = []

    // Only this many are drawn at a time: drawing thousands of JSON blocks is what made
    // the page lag. "Show more" draws the next page.
    const PAGE = 50

    let input = ""
    let query = ""
    let shown = PAGE
    let paused = false
    let frozen = []
    let debounce

    // Searching on every keystroke would re-filter while you type.
    $: {
        clearTimeout(debounce)
        const next = input.trim().toLowerCase()
        debounce = setTimeout(() => {
            query = next
            shown = PAGE
        }, 150)
    }

    function togglePause() {
        paused = !paused
        if (paused) frozen = entries
    }

    $: source = paused ? frozen : entries
    $: filtered = query ? source.filter(e => e.lower.includes(query)) : source
    $: visible = filtered.slice(0, shown)

    /** The entry's level, when its payload carries one: error, warn, info or debug. */
    /** @param {any} entry */
    function levelOf(entry) {
        const raw = entry.payload && typeof entry.payload === "object" ? (entry.payload.level ?? entry.payload.severity) : null
        const l = typeof raw === "string" ? raw.toLowerCase() : ""
        if (l.startsWith("err") || l === "fatal") return "error"
        if (l.startsWith("warn")) return "warn"
        if (l === "info") return "info"
        if (l === "debug" || l === "trace") return "debug"
        return ""
    }
</script>

<section class="log-view">
    <div class="controls">
        <div class="input-wrap search">
            <Search size={16} aria-hidden="true" />
            <input
                    type="text"
                    class="input"
                    bind:value={input}
                    placeholder="Search logs…"
                    aria-label="Search logs"
            />
        </div>

        <span class="count muted small num">
            {filtered.length} / {source.length}
        </span>

        <button class="btn" on:click={togglePause} aria-pressed={paused}>
            {#if paused}<Play size={16} aria-hidden="true" />Resume{:else}<Pause size={16} aria-hidden="true" />Pause{/if}
        </button>
        <button class="btn btn-ghost" on:click={() => openLogFolder()}>
            <FolderOpen size={16} aria-hidden="true" />Open log folder
        </button>
    </div>

    <div class="log-container">
        {#if filtered.length === 0}
            <div class="empty">
                <div class="empty-icon"><ScrollText size={28} strokeWidth={1.5} /></div>
                <div class="empty-title">No matching entries.</div>
            </div>
        {:else}
            <ol class="lines">
                {#each visible as entry (entry.id)}
                    {@const level = levelOf(entry)}
                    <li class="line {level}">
                        <span class="ts">{new Date(entry.ts).toLocaleTimeString()}</span>
                        <span class="src">{entry.source}</span>
                        <pre class="json">{entry.text}</pre>
                    </li>
                {/each}
            </ol>
            {#if filtered.length > shown}
                <button class="btn btn-ghost btn-sm more" on:click={() => (shown += PAGE)}>
                    <ChevronDown size={14} aria-hidden="true" />Show {Math.min(PAGE, filtered.length - shown)} more
                </button>
            {/if}
        {/if}
    </div>
</section>

<style>
    .log-view {
        display: grid;
        grid-template-rows: auto 1fr;
        gap: var(--sp-3);
        height: 72vh;
        min-height: 0;
    }

    .controls {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
    }

    .search {
        flex: 1;
    }

    .count {
        min-width: 80px;
        text-align: right;
        padding-right: var(--sp-2);
    }

    .log-container {
        overflow-y: auto;
        min-height: 0;
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
    }

    .lines {
        list-style: none;
        margin: 0;
        padding: 0;
        font-family: var(--font-mono);
        font-size: var(--fs-sm);
        line-height: 1.5;
    }

    .line {
        display: grid;
        grid-template-columns: auto auto 1fr;
        gap: var(--sp-3);
        align-items: start;
        padding: var(--sp-1) var(--sp-3);
        border-left: 3px solid transparent;
        border-bottom: 1px solid var(--border);
    }

    .line:hover {
        background: var(--surface-2);
    }

    .line.error { border-left-color: var(--danger); }
    .line.warn { border-left-color: var(--warn); }
    .line.info { border-left-color: var(--info); }
    .line.error .json { color: var(--danger); }
    .line.warn .json { color: var(--warn); }
    .line.debug .json { color: var(--text-muted); }

    .ts {
        color: var(--text-muted);
        white-space: nowrap;
    }

    .src {
        color: var(--info);
        white-space: nowrap;
    }

    .json {
        margin: 0;
        font: inherit;
        color: var(--text);
        white-space: pre-wrap;
        word-break: break-word;
        min-width: 0;
    }

    .more {
        display: flex;
        margin: var(--sp-3) auto;
    }
</style>
