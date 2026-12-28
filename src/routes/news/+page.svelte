<script>
    // What is new in this version and in those before it, from the file built into the app.
    import NewsList from "$lib/components/NewsList.svelte"
    import PageHead from "$lib/components/PageHead.svelte"
    import { news } from "$lib/stores/news.js"
    import { update } from "$lib/stores/update.js"
    import { version } from "$lib/stores/version.js"
    import { Sparkles, WifiOff } from "@lucide/svelte"

    const { failed } = update
    const current = version.value
</script>

<div class="page">
    <PageHead icon={Sparkles} title="What's new" sub={$current ? `You have ${$current}.` : ""} />
    {#if $failed}
        <div class="notice" role="status">
            <WifiOff size={16} strokeWidth={1.75} aria-hidden="true" />
            <span>Overseer could not look for updates. It tries again by itself.</span>
        </div>
    {/if}
    {#if $news?.versions.length}
        <NewsList releases={$news.versions} />
    {:else if $news}
        <p class="muted">This build came without notes.</p>
    {/if}
</div>
