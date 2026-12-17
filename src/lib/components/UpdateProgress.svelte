<script>
    import { update } from '$lib/stores/update.js'
    import { RotateCw } from '@lucide/svelte'

    let installing = false
    let progress = 0

    update.installing.subscribe(v => installing = v)
    update.progress.subscribe(v => progress = v)
</script>

{#if installing}
    <div class="overlay">
        <div class="dialog" role="status" aria-live="polite">
            <div class="title">
                <RotateCw size={16} strokeWidth={1.75} class="spin" aria-hidden="true" />
                Installing update…
                <span class="spacer"></span>
                <span class="muted small num">{Math.round(progress * 100)}%</span>
            </div>
            <div class="track" role="progressbar" aria-valuemin="0" aria-valuemax="100"
                 aria-valuenow={Math.round(progress * 100)}>
                <div class="fill" style="width: {Math.max(0, Math.min(1, progress)) * 100}%"></div>
            </div>
        </div>
    </div>
{/if}

<style>
    .overlay {
        position: fixed;
        inset: 0;
        z-index: 1100;
        background: rgba(10, 13, 17, 0.7);
        display: flex;
        align-items: center;
        justify-content: center;
    }
    .dialog {
        width: 340px;
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
        padding: var(--sp-5);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
    }
    .title {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        font-weight: 600;
    }
    .title :global(svg) {
        color: var(--accent);
    }
    .track {
        height: 6px;
        border-radius: var(--radius-full);
        background: var(--surface);
        overflow: hidden;
    }
    .fill {
        height: 100%;
        background: var(--accent);
        transition: width var(--dur) var(--ease);
    }
</style>
