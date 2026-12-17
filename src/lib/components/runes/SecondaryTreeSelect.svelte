<script>
    import { createEventDispatcher } from "svelte"
    import { runesData } from "$lib/runes/data.js"
    import { iconUrl } from "$lib/iconUrl.js"
    import { ChevronDown } from "@lucide/svelte"

    export let primaryTreeId = null
    export let secondaryTreeId = null

    const dispatch = createEventDispatcher()
    let open = false

    $: available = runesData.filter(t => t.id !== primaryTreeId)

    $: picked = secondaryTreeId
        ? runesData.find(t => t.id === secondaryTreeId)
        : null

    function toggle() {
        if (!primaryTreeId) return
        open = !open
    }

    function pick(tree) {
        dispatch("change", { secondaryTree: { treeId: tree.id } })
        open = false
    }
</script>

<div class="secondary-path">
    <button
            class="selector"
            class:picked={!!picked}
            type="button"
            aria-expanded={open}
            on:click={toggle}
            disabled={!primaryTreeId}
    >
        {#if picked}
            <img class="icon" src={iconUrl(picked.icon)} alt={picked.name} />
            <div class="text">
                <div class="name">{picked.name}</div>
            </div>
        {:else}
            <div class="empty"></div>
            <div class="text">
                <div class="name">Select Secondary Path</div>
                <div class="hint">Choose a different Path</div>
            </div>
        {/if}
        <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" class="chev" />
    </button>

    {#if open}
        <div class="choices-inline">
            {#each available as tree}
                <button
                        class="choice"
                        class:selected={tree.id === secondaryTreeId}
                        type="button"
                        data-label={tree.name}
                        on:click={() => pick(tree)}
                >
                    <img src={iconUrl(tree.icon)} alt={tree.name} />
                </button>
            {/each}
        </div>
    {/if}
</div>

<style>
    .secondary-path {
        position: relative;
        display: grid;
        gap: var(--sp-1);
        color: var(--text);
    }

    .selector {
        display: flex;
        align-items: center;
        justify-content: flex-start;
        gap: var(--sp-3);
        padding: var(--sp-2) var(--sp-4);
        width: 100%;
        height: 64px;
        border-radius: var(--radius-sm);
        background: var(--surface-2);
        border: 1px solid var(--border);
        color: var(--text);
        text-align: left;
        white-space: normal;
        position: relative;
        z-index: 2;
    }

    .selector:hover {
        background: var(--surface-3);
        border-color: var(--border-strong);
    }

    .selector.picked {
        border-color: var(--accent-line);
    }

    .selector :global(.chev) {
        margin-left: auto;
        color: var(--text-muted);
    }

    .icon {
        width: 40px;
        height: 40px;
        object-fit: contain;
    }

    .text {
        display: grid;
        gap: 2px;
        color: var(--text);
    }

    .name {
        font-family: var(--font-display);
        font-size: var(--fs-h2);
        font-weight: 700;
        line-height: 1.1;
        text-transform: uppercase;
        letter-spacing: 0.02em;
    }

    .selector:not(.picked) .name {
        font-family: var(--font-ui);
        font-size: var(--fs-base);
        font-weight: 600;
        text-transform: none;
        letter-spacing: 0;
    }

    .selector:disabled:hover {
        background: var(--surface-2);
        border-color: var(--border);
    }

    .hint {
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }

    .choices-inline {
        position: absolute;
        top: 0;
        left: 0;
        right: 0;
        height: 64px;
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
        box-shadow: var(--shadow);
        display: flex;
        align-items: center;
        padding: 0 var(--sp-3);
        gap: var(--sp-2);
        animation: fadeIn var(--dur-fast) var(--ease) forwards;
        z-index: 2;
    }

    .choice {
        width: 48px;
        height: 48px;
        padding: var(--sp-1);
        background: transparent;
        border: 1px solid transparent;
        border-radius: var(--radius-sm);
        position: relative;
    }

    .choice:hover {
        background: var(--surface-2);
        border-color: var(--border-strong);
    }

    .choice.selected {
        background: var(--accent-soft);
        border-color: var(--accent);
    }

    .choice img {
        width: 38px;
        height: 38px;
    }

    /* tooltip */
    .choice::after {
        opacity: 0;
        transition: opacity var(--dur-fast) var(--ease);
        color: var(--text);
    }

    .choice:hover::after {
        content: attr(data-label);
        position: absolute;
        left: 50%;
        bottom: -32px;
        transform: translateX(-50%);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        padding: 2px var(--sp-2);
        border-radius: var(--radius-sm);
        font-size: var(--fs-sm);
        white-space: nowrap;
        pointer-events: none;
        opacity: 1;
    }

    .empty {
        width: 40px;
        height: 40px;
        border-radius: 50%;
        border: 1px dashed var(--border-strong);
        flex-shrink: 0;
    }

    @keyframes fadeIn {
        from { opacity: 0; transform: scale(0.98); }
        to   { opacity: 1; transform: scale(1); }
    }
</style>
