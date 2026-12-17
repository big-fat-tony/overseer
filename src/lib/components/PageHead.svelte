<script>
    // The top of every page: icon, title, one line on what it does, the feature's on/off switch
    // (when the page belongs to a feature) and page actions (slot "actions").
    import { enableFeature, disableFeature } from "$lib/commands.js"
    import { features } from "$lib/stores/features.js"

    /** A Lucide icon component, the page's icon from nav.js. @type {any} */
    export let icon = null
    export let title = ""
    /** One line under the title. */
    export let sub = ""
    /** A feature id ("MatchReady"): shows its on/off switch. */
    export let feature = ""

    let busy = false
    $: enabled = feature ? !!$features.find((f) => f.id === feature)?.enabled : false

    async function toggle(/** @type {Event} */ e) {
        const on = /** @type {HTMLInputElement} */ (e.currentTarget).checked
        busy = true
        try {
            await (on ? enableFeature(feature) : disableFeature(feature))
        } finally {
            await features.refresh()
            busy = false
        }
    }
</script>

<header class="page-head">
    <div>
        <div class="title">
            {#if icon}<svelte:component this={icon} size={22} strokeWidth={1.75} aria-hidden="true" />{/if}
            <h1>{title}</h1>
        </div>
        {#if sub}<p class="sub">{sub}</p>{/if}
    </div>
    <div class="actions">
        <slot name="actions" />
        {#if feature}
            <label class="check" title={enabled ? "Turn off" : "Turn on"}>
                <span class="muted">{enabled ? "On" : "Off"}</span>
                <input type="checkbox" class="switch" role="switch" checked={enabled} disabled={busy}
                       aria-label="{title} on or off" on:change={toggle} />
            </label>
        {/if}
    </div>
</header>
