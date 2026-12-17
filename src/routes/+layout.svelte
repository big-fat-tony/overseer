<script>
    import { page } from '$app/stores'
    import { initLogsListener } from '$lib/stores/logs.js'
    import { features } from '$lib/stores/features.js'
    import { update } from '$lib/stores/update.js'
    import { version } from '$lib/stores/version.js'
    import { NAV, isActive } from '$lib/nav.js'
    import '../app.css'
    import '../theme.css'
    import Breadcrumbs from '$lib/components/BreadCrumbs.svelte'
    import UpdateNotification from '$lib/components/UpdateNotification.svelte'
    import UpdateProgress from '$lib/components/UpdateProgress.svelte'

    let v = null
    version.value.subscribe(x => v = x)
    let channel = null
    update.channel.subscribe(x => channel = x)

    // The in-game HUD is its own window: just the page, none of the app around it.
    const hud = window.location.pathname.startsWith('/hud')

    if (!hud) {
        initLogsListener()
        features.refresh()
        update.check()
        update.loadChannel()
        // a nightly can land any time: look again every few minutes
        setInterval(() => update.check(), 5 * 60 * 1000)
        version.load()
    }

    $: path = $page.url.pathname
    $: on = (id) => $features.find((f) => f.id === id)?.enabled
    // deeper than one level (a rune page, say): show where you are
    $: nested = path.split('/').filter(Boolean).length > 2
</script>

{#if hud}
    <slot />
{:else}
<div class="shell">
    <aside class="sidebar">
        <a class="brand" href="/">Overseer</a>
        <nav>
            {#each NAV as section}
                {#if section.title}<div class="section">{section.title}</div>{/if}
                {#each section.items as item}
                    <a class="item" class:active={isActive(item.href, path)} href={item.href}>
                        <span class="icon" aria-hidden="true">{item.icon}</span>
                        <span class="label">{item.label}</span>
                        {#if item.feature}
                            <span class="dot" class:enabled={on(item.feature)}
                                  title={on(item.feature) ? 'On' : 'Off'}></span>
                        {/if}
                    </a>
                {/each}
            {/each}
        </nav>
        <div class="ver">
            {#if v}<span>v{v}</span>{/if}
            {#if channel}
                <select title="Which builds to update to. Nightly: a build of every change, for testing."
                        value={channel} on:change={(e) => update.setChannel(e.currentTarget.value)}>
                    <option value="stable">Stable</option>
                    <option value="nightly">Nightly</option>
                </select>
            {/if}
        </div>
    </aside>

    <main>
        <UpdateNotification />
        <UpdateProgress />
        {#if nested}
            <div class="crumbs"><Breadcrumbs /></div>
        {/if}
        <div class="surface">
            <slot />
        </div>
    </main>
</div>
{/if}

<style>
    .shell {
        display: grid;
        grid-template-columns: 200px 1fr;
        height: 100vh;
    }

    .sidebar {
        display: flex;
        flex-direction: column;
        background: var(--surface);
        border-right: 1px solid var(--border);
        padding: 14px 10px;
        overflow-y: auto;
    }

    .brand {
        font-weight: 800;
        letter-spacing: 1.5px;
        text-transform: uppercase;
        color: var(--accent);
        padding: 4px 10px 14px;
        font-size: 1.05rem;
    }

    .brand:hover {
        text-shadow: none;
        opacity: 1;
    }

    nav {
        display: flex;
        flex-direction: column;
        gap: 2px;
        flex: 1;
    }

    .section {
        font-size: 0.7rem;
        text-transform: uppercase;
        letter-spacing: 1px;
        color: var(--text-muted);
        padding: 14px 10px 4px;
    }

    .item {
        display: grid;
        grid-template-columns: 20px 1fr auto;
        align-items: center;
        gap: 8px;
        padding: 7px 10px;
        border-radius: 7px;
        color: var(--text);
        font-size: 0.92rem;
    }

    .item:hover {
        background: rgba(255, 255, 255, 0.04);
        text-shadow: none;
        opacity: 1;
        color: var(--text);
    }

    .item.active {
        background: rgba(200, 170, 110, 0.12);
        color: var(--accent-glow);
    }

    .icon {
        text-align: center;
        opacity: 0.8;
    }

    .dot {
        width: 7px;
        height: 7px;
        border-radius: 50%;
        background: var(--border-strong);
    }

    .dot.enabled {
        background: #2f9e6e;
        box-shadow: 0 0 6px rgba(47, 158, 110, 0.7);
    }

    .ver {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 10px 10px 0;
        font-size: 0.8rem;
        color: var(--text-muted);
        border-top: 1px solid var(--border);
        margin-top: 10px;
    }

    .ver select {
        font: inherit;
        color: inherit;
        background: transparent;
        border: 1px solid var(--border);
        border-radius: 4px;
        padding: 1px 4px;
    }

    main {
        display: flex;
        flex-direction: column;
        min-width: 0;
        min-height: 0;
        padding-top: 16px;
    }

    .crumbs {
        margin: 0 16px 10px;
    }

    .surface {
        flex: 1;
        min-height: 0;
    }
</style>
