<script>
    import { createEventDispatcher } from "svelte";
    import { dndzone } from "svelte-dnd-action";
    import PreferenceChip from "./PreferenceChip.svelte";

    export let type;
    export let data = [];/* function passed from parent */

    const dispatch = createEventDispatcher();

    let items = [];

    $: items = data.map((name) => ({ id: name, name }));

    const remove = (name) => {
        dispatch("update", data.filter((d) => d !== name));
    };

    const handleConsider = (event) => {
        // keep local items in sync while dragging (for smooth preview)
        items = event.detail.items;
    };

    const handleFinalize = (event) => {
        // final order from dndzone
        items = event.detail.items;

        // convert back to plain string array for the parent
        const next = items.map((i) => i.id);
        dispatch("update", next);
    };
</script>

<section class="section pref">
    <div class="section-head">
        <h3>{type}s</h3>
        <span class="muted small num">{data.length}</span>
    </div>

    <div class="input-slot">
        <slot name="input" />
    </div>

    <div
            class="list"
            use:dndzone={{
            items,
            flipDurationMs: 150,
            dragDisabled: false,
            dropFromOthersDisabled: true
        }}
            on:consider={handleConsider}
            on:finalize={handleFinalize}
    >
        {#each items as item, index (item.id)}
            <PreferenceChip
                    name={item.name}
                    index={index}
                    ban={type === "Ban"}
                    on:remove={() => remove(item.name)}
            />
        {/each}
    </div>
    {#if !items.length}
        <p class="field-help empty-list">No {type.toLowerCase()}s yet. Search above to add one; drag to reorder.</p>
    {/if}
</section>

<style>
    .pref {
        min-width: 0;
    }

    .input-slot {
        min-width: 0;
    }

    .list {
        display: flex;
        flex-direction: column;
        gap: var(--sp-1);
        min-width: 0;
        overflow-x: hidden;
    }

    .empty-list {
        margin: 0;
    }
</style>
