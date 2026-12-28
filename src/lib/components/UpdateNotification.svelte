<script>
    import { update } from '$lib/stores/update.js'
    import { news, newsSeen } from '$lib/stores/news.js'
    import { summary, versionName } from '$lib/news.js'
    import NewsDialog from './NewsDialog.svelte'
    import { Check, Download, Sparkles } from '@lucide/svelte'

    const { info, installing } = update
    let open = false

    $: fresh = $news?.fresh ?? []
    $: offered = $info?.news ?? []

    function install() {
        open = false
        update.install()
    }
</script>

{#if $info && !$installing}
    <div class="toasts">
        <div class="toast" role="status">
            <Download size={16} strokeWidth={1.75} aria-hidden="true" />
            <div>
                <div class="toast-title">Update {$info.latest} available</div>
                <div class="toast-body">{summary(offered)}</div>
                <div class="toast-body">Current: {$info.current}</div>
                <div class="actions">
                    {#if offered.length}
                        <button class="btn btn-primary btn-sm" on:click={() => (open = true)}>
                            <Sparkles size={14} aria-hidden="true" />What's new
                        </button>
                    {/if}
                    <button class="btn btn-sm" class:btn-primary={!offered.length} on:click={install}>
                        <Download size={14} aria-hidden="true" />Install
                    </button>
                </div>
            </div>
        </div>
    </div>
{/if}

{#if open && $info}
    <NewsDialog title="What's new in {versionName($info.latest)}" releases={offered} on:close={() => (open = false)} let:close>
        <button class="btn btn-ghost" on:click={close}>Later</button>
        <button class="btn btn-primary" on:click={install}><Download size={16} strokeWidth={1.75} aria-hidden="true" />Install</button>
    </NewsDialog>
{:else if fresh.length}
    <NewsDialog title="Updated to {versionName(fresh[0].version)}" releases={fresh} on:close={newsSeen} let:close>
        <a class="btn btn-ghost" href="/news" on:click={close}>Older versions</a>
        <button class="btn btn-primary" on:click={close}><Check size={16} strokeWidth={1.75} aria-hidden="true" />OK</button>
    </NewsDialog>
{/if}

<style>
    .actions {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-2);
        margin-top: var(--sp-2);
    }
</style>
