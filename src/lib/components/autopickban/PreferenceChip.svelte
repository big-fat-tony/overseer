<script>
    import { createEventDispatcher } from "svelte";
    import { championKey } from "$lib/championArt.js";
    import { GripVertical, X } from "@lucide/svelte";

    export let name;
    export let index;
    /** A ban list entry: gets the red edge. */
    export let ban = false;

    const dispatch = createEventDispatcher();

    const remove = () => {
        dispatch("remove", name);
    };

    $: key = championKey(name);
</script>

<div class="pref-row" class:ban>
    <span class="grip" aria-hidden="true"><GripVertical size={16} strokeWidth={1.75} /></span>
    <span class="index num">{index + 1}</span>
    {#if key}
        <img src="https://ddragon.leagueoflegends.com/cdn/img/champion/tiles/{key}_0.jpg" alt="" loading="lazy" draggable="false" />
    {/if}
    <span class="name">{name}</span>
    <button type="button" class="btn btn-ghost btn-icon btn-sm" aria-label="Remove {name}" title="Remove {name}"
            on:click={remove}>
        <X size={14} strokeWidth={2} aria-hidden="true" />
    </button>
</div>

<style>
    .pref-row {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        min-height: 40px;
        padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-2);
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius-sm);
        cursor: grab;
        transition: border-color var(--dur-fast) var(--ease);
    }

    .pref-row:hover {
        border-color: var(--border-strong);
    }

    .pref-row:active {
        cursor: grabbing;
        background: var(--surface-2);
    }

    .pref-row.ban {
        border-left: 2px solid var(--loss);
    }

    .grip {
        display: flex;
        color: var(--text-muted);
    }

    .index {
        width: 20px;
        text-align: center;
        font-family: var(--font-display);
        font-weight: 700;
        font-size: var(--fs-md);
        color: var(--accent);
        flex-shrink: 0;
    }

    img {
        width: 28px;
        height: 28px;
        border-radius: var(--radius-sm);
        flex-shrink: 0;
    }

    .name {
        flex: 1;
        min-width: 0;
        font-weight: 600;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }
</style>
