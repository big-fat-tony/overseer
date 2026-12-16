<script>
    import { initLogsListener } from '$lib/stores/logs.js'
    import { features } from '$lib/stores/features.js'
    import { update } from '$lib/stores/update.js'
    import { version } from '$lib/stores/version.js'
    import '../app.css'
    import '../theme.css'
    import Breadcrumbs from '$lib/components/Breadcrumbs.svelte'
    import UpdateNotification from '$lib/components/UpdateNotification.svelte'
    import UpdateProgress from '$lib/components/UpdateProgress.svelte'

    let v = null
    version.value.subscribe(x => v = x)
    let channel = null
    update.channel.subscribe(x => channel = x)

    initLogsListener()
    features.refresh()
    update.check()
    update.loadChannel()
    // a nightly can land any time: look again every few minutes
    setInterval(() => update.check(), 5 * 60 * 1000)
    version.load()
</script>

<main>
    <UpdateNotification />
    <UpdateProgress />

    <div class="topbar">
        <div class="nav">
            <Breadcrumbs />
            <a class="quick" href="/videos" title="Find a recording">Videos</a>
        </div>
        <div class="ver">
            {#if v}v{v}{/if}
            {#if channel}
                <select title="Which builds to update to. Nightly: a build of every change, for testing."
                        value={channel} on:change={(e) => update.setChannel(e.currentTarget.value)}>
                    <option value="stable">Stable</option>
                    <option value="nightly">Nightly</option>
                </select>
            {/if}
        </div>
    </div>

    <div class="surface">
        <slot />
    </div>
</main>

<style>
    main {
        display: grid;
        height: 100vh;
        grid-gap: 20px;
        grid-template-rows: auto 1fr;
    }

    .topbar {
        display: grid;
        grid-template-columns: 1fr auto;
        align-items: center;
        padding: 8px 14px;
        background: var(--surface);
        border-bottom: 1px solid var(--border);
    }

    .nav {
        display: flex;
        align-items: center;
        gap: 16px;
    }

    .quick {
        color: var(--text);
        text-decoration: none;
        font-weight: 600;
        opacity: 0.8;
    }

    .quick:hover {
        opacity: 1;
    }

    .ver {
        opacity: 0.7;
        font-size: 0.9rem;
        display: flex;
        align-items: center;
        gap: 8px;
    }

    .ver select {
        font: inherit;
        color: inherit;
        background: transparent;
        border: 1px solid var(--border);
        border-radius: 4px;
        padding: 1px 4px;
    }
</style>
