<script>
    import { update } from '$lib/stores/update.js'
    import { progressView } from '$lib/updateProgress.js'
    import { RotateCw, TriangleAlert } from '@lucide/svelte'

    const { installing, progress, problem } = update

    $: view = progressView($progress)
</script>

{#if $installing}
    <div class="overlay">
        <div class="dialog">
            <div class="title">
                <RotateCw size={16} strokeWidth={1.75} class="spin" aria-hidden="true" />
                <span role="status">{view.title}</span>
                <span class="spacer"></span>
                {#if view.percent !== null}<span class="muted small num">{view.percent}%</span>{/if}
            </div>
            <div class="track" role="progressbar" aria-label={view.title} aria-valuemin="0" aria-valuemax="100"
                 aria-valuenow={view.percent ?? undefined}>
                {#if view.percent === null}
                    <div class="fill busy"></div>
                {:else}
                    <div class="fill" style="width: {view.percent}%"></div>
                {/if}
            </div>
            <div class="detail muted small num">{view.detail}</div>
        </div>
    </div>
{:else if $problem}
    <div class="overlay">
        <div class="dialog" role="alert">
            <div class="title failed">
                <TriangleAlert size={16} strokeWidth={1.75} aria-hidden="true" />
                The update failed
            </div>
            <div class="detail muted small">{$problem}</div>
            <div class="actions">
                <button class="btn btn-ghost" on:click={() => problem.set(null)}>Close</button>
                <button class="btn btn-primary" on:click={() => update.install()}>
                    <RotateCw size={16} strokeWidth={1.75} aria-hidden="true" />Try again
                </button>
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
    .title.failed :global(svg) {
        color: var(--danger);
    }
    .detail {
        /* its line is there from the start: the box does not jump */
        min-height: 1.4em;
        overflow-wrap: anywhere;
    }
    .actions {
        display: flex;
        justify-content: flex-end;
        gap: var(--sp-2);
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
        transition: width var(--dur) linear;
    }
    /* how long is not known: a piece that runs along; without motion, the whole bar, faint */
    .busy {
        opacity: 0.5;
        animation: along 1.4s linear infinite;
    }
    @keyframes along {
        from { width: 30%; transform: translateX(-100%); }
        to { width: 30%; transform: translateX(334%); }
    }
</style>
