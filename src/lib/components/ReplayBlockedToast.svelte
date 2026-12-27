<script>
    // Says that League can't save replays, and how to fix it. Stays until closed; comes back
    // only after a replay was saved in between.
    import { trouble } from "$lib/stores/replays.js"
    import { replayRetry } from "$lib/commands.js"
    import { TriangleAlert, X, RotateCw } from "@lucide/svelte"

    let dismissed = false
    $: blocked = $trouble?.kind === "blocked"
    $: if (!blocked) dismissed = false
</script>

{#if blocked && !dismissed}
    <div class="toasts" role="status" aria-live="polite">
        <div class="toast warn">
            <TriangleAlert size={18} aria-hidden="true" />
            <div class="stack">
                <span class="toast-title">Replays aren't being saved</span>
                <span class="toast-body">
                    League could not save your last replay in {$trouble?.folder}. Windows may be blocking it: choose
                    another folder in the League client under Settings, Replays, or allow LeagueClient.exe in Windows
                    Security under Ransomware protection.
                </span>
                <button class="btn btn-sm btn-primary go" on:click={replayRetry}>
                    <RotateCw size={14} aria-hidden="true" />Try again
                </button>
            </div>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Dismiss" title="Dismiss" on:click={() => (dismissed = true)}>
                <X size={14} />
            </button>
        </div>
    </div>
{/if}

<style>
    .stack {
        gap: var(--sp-2);
        overflow-wrap: anywhere;
    }
    .go {
        align-self: flex-start;
    }
</style>
