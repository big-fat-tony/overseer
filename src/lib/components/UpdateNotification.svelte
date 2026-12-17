<script>
    import { update } from '$lib/stores/update.js'
    import { Download } from '@lucide/svelte'

    let info = null
    update.info.subscribe(v => info = v)

    const install = () => update.install()
</script>

{#if info}
    <div class="toasts">
        <div class="toast" role="status">
            <Download size={16} strokeWidth={1.75} aria-hidden="true" />
            <div>
                <div class="toast-title">Update {info.latest} available</div>
                <div class="toast-body">Current: {info.current}</div>
            </div>
            <button class="btn btn-primary btn-sm" on:click={install}>
                <Download size={14} aria-hidden="true" />Install
            </button>
        </div>
    </div>
{/if}

<style>
    .toast {
        align-items: center;
    }
    .toast > :global(svg) {
        margin-top: 0;
    }
</style>
