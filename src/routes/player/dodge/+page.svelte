<script>
    // The dodge trainer's own window: nothing but the trainer, and two buttons while no round is on.
    import { onMount } from "svelte"
    import { emitTo } from "@tauri-apps/api/event"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import Trainer from "$lib/dodge/Trainer.svelte"
    import { Minus, X } from "@lucide/svelte"

    const win = getCurrentWindow()
    onMount(() => {
        const ends = win.onCloseRequested(async () => {
            await emitTo("main", "dodge-closed", null).catch(() => {})
        })
        return () => ends.then((end) => end())
    })
</script>

<div class="window">
    <Trainer />
    <div class="buttons">
        <button class="btn btn-ghost btn-icon" on:click={() => win.minimize()} title="Minimize" aria-label="Minimize"><Minus size={18} strokeWidth={1.75} aria-hidden="true" /></button>
        <button class="btn btn-ghost btn-icon" on:click={() => win.close()} title="Close" aria-label="Close"><X size={18} strokeWidth={1.75} aria-hidden="true" /></button>
    </div>
</div>

<style>
    .window {
        position: fixed;
        inset: 0;
        background: var(--bg);
        color: var(--text);
    }
    .buttons {
        position: absolute;
        top: var(--sp-2);
        right: var(--sp-2);
        display: flex;
        gap: var(--sp-1);
    }
    .window:has(:global(.ovr-train.playing)) .buttons {
        display: none;
    }
</style>
