<script>
    import { enableFeature, disableFeature } from "$lib/commands.js";

    export let id;
    export let enabled;
    /** Visible label next to the switch; empty shows "On"/"Off". */
    export let label = "";

    let checked = enabled;

    async function toggle(event) {
        checked = event.currentTarget.checked;

        if (checked) {
            await enableFeature(id);
        } else {
            await disableFeature(id);
        }
    }
</script>

<label class="check" title={checked ? "Turn off" : "Turn on"}>
    <span class="muted small">{label || (checked ? "On" : "Off")}</span>
    <input
            type="checkbox"
            class="switch"
            role="switch"
            aria-label="{id} on or off"
            bind:checked={checked}
            on:change={toggle}
    />
</label>
