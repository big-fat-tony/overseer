<script>
    import {createEventDispatcher} from "svelte"
    import {runesData} from "$lib/runes/data.js"
    import Rune from "$lib/components/runes/Rune.svelte"
    import { ChevronDown } from "@lucide/svelte"

    export let secondaryTreeId = null
    export let pickedRuneId = null
    export let otherPickedRuneId = null
    export let slotIndex = 0      // 0 or 1

    const dispatch = createEventDispatcher()
    let open = false

    // -------------------------------
    // Resolve tree + runes (excluding keystone row)
    // -------------------------------
    $: tree = runesData.find(t => t.id === secondaryTreeId)

    // Secondary uses rows 1, 2, 3 → flatten into 9 runes
    $: availableSlots = tree ? tree.slots.slice(1) : []
    $: allRunes = availableSlots.flatMap(s => s.runes)

    // Selected rune object (null-safe)
    $: pickedRune = pickedRuneId
        ? allRunes.find(r => r.id === pickedRuneId)
        : null

    // Label shown when empty
    $: label = "Select a Rune"

    // -------------------------------
    // UI toggle
    // -------------------------------
    function toggle() {
        if (!tree) return
        open = !open
    }

    // -------------------------------
    // Handle picking
    // -------------------------------
    function pick(rune) {
        dispatch("change", {
            secondarySlot: {
                slotIndex,
                runeId: rune.id
            }
        })
        open = false
    }
</script>

<div class="secondary-slot">
    <!-- COLLAPSED VIEW -->
    {#if !open}
        <button
                class="collapsed"
                on:click={toggle}
                disabled={!tree}
        >
            {#if pickedRune}
                <Rune
                        rune={pickedRune}
                        selected={true}
                        showText={true}
                        size={38}
                        tooltip={true}
                />
            {:else}
                <div class="empty-icon"></div>
                <div class="text">
                    <div class="label">{label}</div>
                </div>
            {/if}
            <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" class="chev" />
        </button>
    {/if}

    <!-- EXPANDED GRID -->
    {#if open}
        <div class="expanded">
            {#each allRunes as rune}
                <button
                        class="choice"
                        on:click={() => pick(rune)}
                >
                    <Rune
                            rune={rune}
                            selected={pickedRuneId === rune.id}
                            showText={false}
                            tooltip={true}
                            size={38}
                    />
                </button>
            {/each}
        </div>
    {/if}
</div>

<style>
    .secondary-slot {
        display: grid;
        color: var(--text);
    }

    .collapsed {
        display: grid;
        grid-template-columns: auto 1fr auto;
        align-items: center;
        gap: var(--sp-3);
        height: auto;
        min-height: 64px;
        padding: var(--sp-2) var(--sp-4);
        background: var(--surface-2);
        border: 0;
        border-radius: var(--radius-sm);
        text-align: left;
        white-space: normal;
        color: var(--text);
    }

    .collapsed:hover {
        background: var(--surface-3);
    }

    .collapsed:disabled:hover {
        background: var(--surface-2);
    }

    .collapsed :global(.chev) {
        grid-column: 3;
        color: var(--text-muted);
    }

    .empty-icon {
        width: 38px;
        height: 38px;
        border-radius: 50%;
        border: 1px dashed var(--border-strong);
    }

    .text {
        display: grid;
        align-content: center;
    }

    .label {
        font-size: var(--fs-base);
        color: var(--text-muted);
    }

    .expanded {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
        gap: var(--sp-3);
        padding: var(--sp-3);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
        box-shadow: var(--shadow);
        animation: open var(--dur-fast) var(--ease) forwards;
    }

    .choice {
        height: auto;
        padding: var(--sp-1);
        background: transparent;
        border: 1px solid transparent;
        border-radius: var(--radius-sm);
        text-align: left;
        justify-content: flex-start;
    }

    .choice:hover {
        background: var(--surface-2);
        border-color: var(--border-strong);
    }

    @keyframes open {
        from {
            opacity: 0;
            transform: scale(0.98);
        }
        to {
            opacity: 1;
            transform: scale(1);
        }
    }
</style>
