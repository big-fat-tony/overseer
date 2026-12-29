<script>
    import { page } from '$app/stores'
    import { goto } from '$app/navigation'
    import { listen } from '@tauri-apps/api/event'
    import { getCurrentWindow } from '@tauri-apps/api/window'
    import { features } from '$lib/stores/features.js'
    import { update } from '$lib/stores/update.js'
    import { version } from '$lib/stores/version.js'
    import { loadNews } from '$lib/stores/news.js'
    import { NAV, isActive } from '$lib/nav.js'
    import { book, initReviewListener } from '$lib/stores/review.js'
    import { initReplayTrouble } from '$lib/stores/replays.js'
    import { initChampSelectNav } from '$lib/stores/champSelectNav.js'
    import '../app.css'
    import '../theme.css'
    import Breadcrumbs from '$lib/components/BreadCrumbs.svelte'
    import UpdateNotification from '$lib/components/UpdateNotification.svelte'
    import UpdateProgress from '$lib/components/UpdateProgress.svelte'
    import QueueHeldToast from '$lib/components/QueueHeldToast.svelte'
    import ReplayBlockedToast from '$lib/components/ReplayBlockedToast.svelte'
    import NoRoomToast from '$lib/components/NoRoomToast.svelte'
    import TitleBar from '$lib/components/TitleBar.svelte'
    import {
        House, Clapperboard, ChartColumn, CircleCheckBig, Timer, Swords, Hexagon, Backpack,
        ScanEye, CircleDot, Upload, LayoutGrid, ScrollText, SquareTerminal, Circle, NotebookPen,
        Users, UserSearch, Shirt, Sparkles, Footprints,
    } from '@lucide/svelte'
    import '@fontsource/barlow/latin-400.css'
    import '@fontsource/barlow/latin-500.css'
    import '@fontsource/barlow/latin-600.css'
    import '@fontsource/barlow/latin-700.css'
    import '@fontsource/barlow-condensed/latin-600.css'
    import '@fontsource/barlow-condensed/latin-700.css'
    import '@fontsource/barlow-condensed/latin-800.css'
    import '@fontsource/jetbrains-mono/latin-400.css'

    /** nav.js names its icons; these are the Lucide components. */
    const NAV_ICONS = {
        House, Clapperboard, ChartColumn, CircleCheckBig, Timer, Swords, Hexagon, Backpack,
        ScanEye, CircleDot, Upload, LayoutGrid, ScrollText, SquareTerminal, NotebookPen, Users,
        UserSearch, Shirt, Sparkles, Footprints,
    }

    let v = null
    version.value.subscribe(x => v = x)
    let channel = null
    update.channel.subscribe(x => channel = x)

    // the sidebar as icons only, remembered between runs
    let compact = localStorage.getItem('sidebar.compact') === '1'
    function toggleCompact() {
        compact = !compact
        localStorage.setItem('sidebar.compact', compact ? '1' : '0')
    }

    // The in-game HUD, the pop-out video and the pop-out replay are their own windows: just the page, none of the
    // app around it.
    const hud = window.location.pathname.startsWith('/hud') || window.location.pathname.startsWith('/player')

    if (!hud) {
        features.refresh()
        update.check()
        update.loadChannel()
        // a nightly can land any time: look again every few minutes
        setInterval(() => update.check(), 5 * 60 * 1000)
        version.load()
        loadNews()
        initReviewListener()
        initReplayTrouble()
        initChampSelectNav()
        // the pop-out video was left for the 3D replay, which is shown here
        listen('player-replay', (e) => {
            goto(String(e.payload))
            getCurrentWindow().setFocus().catch(() => {})
        }).catch(() => {})
    }

    $: path = $page.url.pathname
    $: on = (id) => $features.find((f) => f.id === id)?.enabled
    // deeper than one level (a rune page, say): show where you are
    $: nested = path.split('/').filter(Boolean).length > 2
    // the title bar names the page; the deepest nav entry that contains it
    $: pageTitle = NAV.flatMap((s) => s.items)
        .filter((i) => isActive(i.href, path) || (i.href !== '/' && path.startsWith(i.href + '/')))
        .sort((a, b) => b.href.length - a.href.length)[0]?.label ?? ''
</script>

{#if hud}
    <slot />
{:else}
<div class="shell" class:compact>
    <TitleBar title={pageTitle} {compact} version={v} {channel}
              on:toggle={toggleCompact} on:channel={(e) => update.setChannel(e.detail)} />
    <aside class="sidebar">
        <nav>
            {#each NAV as section}
                {#if section.title}<div class="nav-label">{compact ? '' : section.title}</div>{/if}
                {#each section.items as item}
                    <a class="item" class:active={isActive(item.href, path)} href={item.href}
                       title={compact ? item.label : undefined} aria-label={compact ? item.label : undefined}>
                        <svelte:component this={NAV_ICONS[item.icon] ?? Circle} size={18} strokeWidth={1.75} aria-hidden="true" />
                        <span class="label">{item.label}</span>
                        {#if item.href === '/review' && $book.reminded.length}
                            <span class="badge accent" title="Games waiting for a review">{$book.reminded.length}</span>
                        {:else if item.feature}
                            <span class="dot" class:on={on(item.feature)}
                                  title={on(item.feature) ? 'On' : 'Off'}></span>
                        {/if}
                    </a>
                {/each}
            {/each}
        </nav>
    </aside>

    <main>
        <UpdateNotification />
        <UpdateProgress />
        <QueueHeldToast />
        <ReplayBlockedToast />
        <NoRoomToast />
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
        grid-template-columns: var(--sidebar-w) 1fr;
        grid-template-rows: auto minmax(0, 1fr);
        height: 100vh;
        background: var(--bg);
    }

    .shell.compact {
        --sidebar-w: 60px;
    }

    .sidebar {
        display: flex;
        flex-direction: column;
        background: var(--surface);
        border-right: 1px solid var(--border);
        padding: var(--sp-2) var(--sp-2) var(--sp-4);
        overflow-y: auto;
    }

    nav {
        display: flex;
        flex-direction: column;
        gap: 2px;
        flex: 1;
    }

    .nav-label {
        font-size: var(--fs-micro);
        font-weight: 700;
        letter-spacing: 0.12em;
        text-transform: uppercase;
        color: var(--text-faint);
        padding: var(--sp-5) var(--sp-3) var(--sp-2);
    }

    .item {
        display: grid;
        grid-template-columns: 18px 1fr auto;
        align-items: center;
        gap: var(--sp-3);
        height: 36px;
        padding: 0 var(--sp-3);
        border-radius: var(--radius-sm);
        color: var(--text-muted);
        font-size: var(--fs-base);
        font-weight: 500;
        transition: background 120ms var(--ease), color 120ms var(--ease);
    }

    .item:hover {
        background: var(--surface-2);
        color: var(--text);
    }

    .item:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: -2px;
    }

    .item.active {
        background: var(--surface-2);
        color: var(--text);
        box-shadow: inset 3px 0 0 var(--accent);
    }

    .item.active :global(svg) {
        color: var(--accent);
    }

    /* icons only: the labels go, section titles become a line, the counts sit on the icon */
    .compact .sidebar {
        overflow-x: hidden;
    }
    .compact .nav-label {
        height: 1px;
        padding: 0;
        margin: var(--sp-3) var(--sp-2);
        background: var(--border);
    }
    .compact .item {
        position: relative;
        grid-template-columns: 1fr;
        justify-items: center;
        padding: 0;
    }
    .compact .item .label {
        display: none;
    }
    .compact .item .badge {
        position: absolute;
        top: 1px;
        right: 4px;
        padding: 0 4px;
        font-size: 10px;
        line-height: 14px;
    }
    .compact .item .dot {
        position: absolute;
        top: 7px;
        right: 10px;
    }

    main {
        display: flex;
        flex-direction: column;
        min-width: 0;
        min-height: 0;
    }

    .crumbs {
        padding: var(--sp-4) var(--page-pad-x) 0;
    }
</style>
