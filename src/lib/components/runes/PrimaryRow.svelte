<script>
    import { createEventDispatcher } from "svelte"
    import { runesData } from "$lib/runes/data.js"
    import Rune from "$lib/components/runes/Rune.svelte"
    import { ChevronDown } from "@lucide/svelte"

    export let primaryTreeId = null
    export let rowIndex = 0
    export let selectedRuneId = null

    const dispatch = createEventDispatcher()
    let open = false

    $: tree = runesData.find(t => t.id === primaryTreeId)
    $: slot = tree ? tree.slots[rowIndex] : null

    $: pickedRune = slot && selectedRuneId
        ? slot.runes.find(r => r.id === selectedRuneId)
        : null

    $: label = rowIndex === 0 ? "Select a Keystone" : "Select a Rune"

    function toggle() {
        if (!slot) return
        open = !open
    }

    function pick(rune) {
        dispatch("change", {
            primaryRow: { rowIndex, runeId: rune.id }
        })
        open = false
    }
</script>

<div class="primary-row inset" class:disabled={!slot}>

    <div
            class="collapsed"
            on:click={toggle}
            style="display: {open ? 'none' : 'grid'}"
    >
        {#if pickedRune}
            <Rune
                    rune={pickedRune}
                    selected={true}
                    showText={true}
                    tooltip={true}
                    size={48}
            />
        {:else}
            <div class="empty-icon"></div>

            <div class="text">
                <div class="label">{label}</div>
            </div>
        {/if}
        <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" class="chev" />
    </div>

    <div
            class="expanded"
            style="display: {open ? 'grid' : 'none'}"
    >
        {#each slot?.runes || [] as rune}
            <button
                    class="choice"
                    on:click={() => pick(rune)}
            >
                <Rune
                        rune={rune}
                        selected={selectedRuneId === rune.id}
                        showText={false}
                        tooltip={true}
                        size={48}
                />
            </button>
        {/each}
    </div>

</div>

<style>
    .primary-row {
        padding: var(--sp-2) var(--sp-4);
        height: 64px;
        display: grid;
        place-items: center;
        cursor: pointer;
        overflow: visible; /* tooltip fix */
        transition: background var(--dur-fast) var(--ease);
    }

    .primary-row:hover {
        background: var(--surface-3);
    }

    .primary-row.disabled {
        cursor: default;
    }

    .primary-row.disabled:hover {
        background: var(--surface-2);
    }

    .collapsed {
        width: 100%;
        height: 100%;
        display: grid;
        grid-template-columns: auto 1fr auto;
        align-items: center;
        gap: var(--sp-3);
    }

    .collapsed :global(.chev) {
        grid-column: 3;
        color: var(--text-muted);
    }

    .text {
        display: grid;
        align-content: center;
    }

    .label {
        font-size: var(--fs-base);
        color: var(--text-muted);
    }

    .empty-icon {
        width: 48px;
        height: 48px;
        border-radius: 50%;
        border: 1px dashed var(--border-strong);
    }

    .expanded {
        width: 100%;
        height: 100%;
        display: grid;
        grid-auto-flow: column;
        grid-auto-columns: 1fr;
        gap: var(--sp-2);
        align-items: center;
        animation: fade var(--dur-fast) var(--ease) forwards;
    }

    .choice {
        background: transparent;
        border: 0;
        padding: 0;
        width: 48px;
        height: 48px;
        display: grid;
        place-items: center;
        cursor: pointer;
        justify-self: center;
        border-radius: 50%;
    }

    .choice:hover {
        background: transparent;
    }

    @keyframes fade {
        from { opacity: 0; transform: scale(0.96); }
        to { opacity: 1; transform: scale(1); }
    }
</style>
