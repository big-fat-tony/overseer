<script>
    import { openLogFolder } from "$lib/commands.js"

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
</script>

<section class="log-view">
    <div class="controls">
        <input
                type="text"
                bind:value={input}
                placeholder="Search logs…"
                class="search"
        />

        <div class="count">
            {filtered.length} / {source.length}
        </div>

        <button class="btn" on:click={togglePause}>{paused ? "Resume" : "Pause"}</button>
        <button class="btn" on:click={() => openLogFolder()}>Open log folder</button>
    </div>

    <div class="log-container">
        {#if filtered.length === 0}
            <div class="empty">No matching entries.</div>
        {:else}
            {#each visible as entry (entry.id)}
                <div class="log-line">
                    <div class="line-meta">
                        <span class="ts">{new Date(entry.ts).toLocaleTimeString()}</span>
                        <span class="src">{entry.source}</span>
                    </div>

                    <pre class="json">{entry.text}</pre>
                </div>
            {/each}
            {#if filtered.length > shown}
                <button class="btn more" on:click={() => (shown += PAGE)}>
                    Show {Math.min(PAGE, filtered.length - shown)} more
                </button>
            {/if}
        {/if}
    </div>
</section>

<style>
    .log-view {
        display: grid;
        grid-template-columns: 1fr;
        grid-template-rows: auto 1fr;
        grid-gap: 14px;
        height: 79vh;
    }

    .controls {
        display: flex;
        align-items: center;
        gap: 12px;
        background: var(--surface);
        border-radius: var(--radius);
        box-shadow: var(--shadow);
        border: 1px solid var(--border);
        padding: 12px 16px;
    }

    .search {
        flex: 1;
        padding: 10px 12px;
        font-size: 1rem;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
        transition: border-color 0.2s;
    }

    .search:focus {
        border-color: var(--accent);
        outline: none;
    }

    .count {
        font-size: 0.9rem;
        font-weight: 600;
        color: var(--text);
        opacity: 0.7;
        min-width: 70px;
        text-align: right;
    }

    .log-container {
        overflow-y: auto;
        background: var(--surface);
        border-radius: var(--radius);
        box-shadow: var(--shadow);
        border: 1px solid var(--border);
        padding: 12px 16px;
    }

    .log-line {
        border-bottom: 1px solid var(--border);
        padding: 10px 0;
    }

    .log-line:last-child {
        border-bottom: none;
    }

    .line-meta {
        font-size: 0.75rem;
        color: var(--text);
        opacity: 0.6;
        display: flex;
        gap: 12px;
        margin-bottom: 6px;
        font-weight: 500;
    }

    .btn {
        padding: 8px 12px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
        cursor: pointer;
        white-space: nowrap;
    }

    .btn:hover {
        border-color: var(--accent);
    }

    .more {
        display: block;
        margin: 12px auto 0;
    }

    .json {
        margin: 0;
        font-family: monospace;
        font-size: 0.85rem;
        background: var(--bg);
        padding: 12px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        white-space: pre-wrap;
        overflow-x: auto;
    }

    .empty {
        color: var(--text);
        opacity: 0.6;
        font-style: italic;
        padding: 20px;
        text-align: center;
    }
</style>
