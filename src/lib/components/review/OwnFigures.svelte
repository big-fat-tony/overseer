<script>
    // Overseer's own figures are chosen although League's models are here: one line that says so, and the way back.
    import { createEventDispatcher } from "svelte"
    import { viewerChoose } from "$lib/commands.js"
    import { Info } from "@lucide/svelte"

    // `change`: League's are chosen from now on, so that what is open is to be opened anew
    const dispatch = createEventDispatcher()
    let trouble = ""
    async function useLeagues() {
        trouble = ""
        try {
            await viewerChoose("models", null)
            dispatch("change")
        } catch (e) {
            trouble = `That could not be saved: ${e}`
        }
    }
</script>

<div class="notice own-figures" role="status">
    <Info size={16} aria-hidden="true" />
    <span class="grow">{trouble || "Showing Overseer's own figures. League's models are here too."}</span>
    <button class="btn btn-sm" on:click={useLeagues}>Use League's models</button>
</div>

<style>
    .own-figures {
        align-items: center;
        padding: var(--sp-1) var(--sp-3);
        font-size: var(--fs-sm);
    }
    .own-figures > :global(svg) {
        margin-top: 0;
    }
    .grow {
        flex: 1;
    }
</style>
