<script>
    import {createEventDispatcher} from "svelte"
    import Teleport from "$lib/components/Teleport.svelte"
    import {iconUrl} from "$lib/iconUrl.js"

    export let rune = null
    export let selected = false
    export let showText = false
    export let tooltip = true
    export let size = 48

    const dispatch = createEventDispatcher()

    let hovering = false
    let x = 0
    let y = 0

    function click() {
        dispatch("select", {id: rune.id, rune})
    }

    function move(e) {
        x = e.clientX
        y = e.clientY
    }

    $: cssSize = size + "px"
</script>

<button
        type="button"
        class="rune"
        class:selected={selected}
        style={`--size:${cssSize}`}
        on:click={click}
        on:mouseenter={() => hovering = true}
        on:mouseleave={() => hovering = false}
        on:mousemove={move}
>
    <img class="icon" src={iconUrl(rune.icon)} alt={rune.name} draggable="false"/>

    {#if showText}
        <div class="label-block">
            <div class="title">{rune.name.toUpperCase()}</div>
            {#if rune.shortDesc}
                <div class="short">{@html rune.shortDesc}</div>
            {/if}
        </div>
    {/if}
</button>

{#if tooltip && rune.longDesc && hovering}
    <Teleport x={x} y={y}>
        <div class="tooltip">
            <div class="tooltip-title">{rune.name.toUpperCase()}</div>
            <div class="tooltip-body">{@html rune.longDesc}</div>
        </div>
    </Teleport>
{/if}

<style>
    .rune {
        position: relative;
        display: grid;
        grid-auto-flow: column;
        justify-content: start;
        align-items: center;
        gap: var(--sp-3);
        height: auto;
        padding: 0;
        margin: 0;
        background: transparent;
        border: 0;
        border-radius: 0;
        cursor: pointer;
        color: var(--text);
        text-align: left;
        white-space: normal;
        font-weight: 400;
    }

    .rune:hover {
        background: transparent;
    }

    .icon {
        width: var(--size);
        height: var(--size);
        border-radius: 50%;
        object-fit: contain;
        padding: 4px;
        background: var(--surface-3);
        box-shadow: 0 0 0 1px var(--border);
        transition: box-shadow var(--dur-fast) var(--ease);
    }

    .rune:hover .icon {
        box-shadow: 0 0 0 1px var(--border-strong);
    }

    .rune.selected .icon {
        background: var(--accent-soft);
        box-shadow: 0 0 0 2px var(--accent);
    }

    .rune:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
        border-radius: var(--radius-sm);
    }

    .label-block {
        display: grid;
        gap: 2px;
        min-width: 0;
    }

    .title {
        font-family: var(--font-display);
        font-size: var(--fs-md);
        font-weight: 700;
        letter-spacing: 0.02em;
        line-height: 1.1;
    }

    .short {
        font-size: var(--fs-sm);
        color: var(--text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        line-height: 1.3;
    }

    .tooltip {
        position: fixed;
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        box-shadow: var(--shadow);
        padding: var(--sp-3);
        border-radius: var(--radius);
        max-width: 320px;
        font-size: var(--fs-sm);
        color: var(--text);
        pointer-events: none;
        z-index: 999999;
        opacity: 0;
        animation: fade-in var(--dur-fast) var(--ease) forwards;
    }

    .tooltip-title {
        font-family: var(--font-display);
        font-size: var(--fs-md);
        font-weight: 700;
        letter-spacing: 0.02em;
        margin-bottom: var(--sp-1);
    }

    .tooltip-body {
        line-height: 1.45;
        color: var(--text-muted);
    }

    @keyframes fade-in {
        from {
            opacity: 0;
            transform: translate(-50%, 4px);
        }
        to {
            opacity: 1;
            transform: translate(-50%, 0);
        }
    }
</style>
