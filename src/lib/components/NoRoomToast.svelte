<script>
    // Before and at the start of a game: the drive has too little room for the recording. Stays until closed, and
    // comes back with the next game or when it gets worse.
    import { onDestroy, onMount } from "svelte"
    import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window"
    import { HardDrive, X } from "@lucide/svelte"
    import { recorderStatus } from "$lib/commands.js"
    import { noRoom } from "$lib/features/noRoom.js"

    let shown = noRoom(null, null)
    /** @type {any} */
    let timer

    async function look() {
        try {
            const status = await recorderStatus()
            const before = shown.text
            shown = noRoom(shown, status)
            // (the League client is in front: the taskbar tells too)
            if (shown.text && !before) await getCurrentWindow().requestUserAttention(UserAttentionType.Critical)
        } catch (e) {
            console.warn("room for recordings:", e)
        }
    }
    onMount(() => {
        look()
        timer = setInterval(look, 5000)
    })
    onDestroy(() => clearInterval(timer))
</script>

{#if shown.text}
    <div class="toasts" role="alert">
        <div class="toast warn">
            <HardDrive size={18} aria-hidden="true" />
            <div class="stack">
                <span class="toast-title">Too little room to record</span>
                <span class="toast-body">{shown.text}</span>
            </div>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Dismiss" title="Dismiss"
                    on:click={() => (shown = { ...shown, text: "", closed: true })}>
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
</style>
