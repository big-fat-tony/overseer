<script>
    import { onMount } from 'svelte'
    import { getCurrentWindow } from '@tauri-apps/api/window'
    import { Minus, Square, Copy, X } from '@lucide/svelte'

    /** Muted text after the brand: the current page's name. */
    export let title = ''

    let appWindow = null
    let maximized = false

    onMount(() => {
        let unlisten = null
        let gone = false
        try {
            appWindow = getCurrentWindow()
        } catch {
            return // plain browser (vite dev without Tauri): no window to drive
        }
        const sync = async () => { maximized = await appWindow.isMaximized() }
        sync()
        appWindow.onResized(sync).then((u) => { if (gone) u(); else unlisten = u })
        return () => { gone = true; unlisten?.() }
    })

    const minimize = () => appWindow?.minimize()
    const toggleMaximize = () => appWindow?.toggleMaximize()
    const close = () => appWindow?.close()
</script>

<header class="titlebar" data-tauri-drag-region>
    <div class="lead" data-tauri-drag-region>
        <a class="brand" href="/">Overseer</a>
    </div>
    <div class="title" data-tauri-drag-region>
        {#if title}<span data-tauri-drag-region>{title}</span>{/if}
    </div>
    <div class="controls">
        <button type="button" class="ctl" aria-label="Minimize" title="Minimize" on:click={minimize}>
            <Minus size={16} strokeWidth={1.5} aria-hidden="true" />
        </button>
        <button type="button" class="ctl" aria-label={maximized ? 'Restore' : 'Maximize'}
                title={maximized ? 'Restore' : 'Maximize'} on:click={toggleMaximize}>
            {#if maximized}
                <Copy size={13} strokeWidth={1.5} aria-hidden="true" />
            {:else}
                <Square size={13} strokeWidth={1.5} aria-hidden="true" />
            {/if}
        </button>
        <button type="button" class="ctl close" aria-label="Close" title="Close" on:click={close}>
            <X size={16} strokeWidth={1.5} aria-hidden="true" />
        </button>
    </div>
</header>

<style>
    .titlebar {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: var(--sidebar-w) 1fr auto;
        align-items: stretch;
        height: var(--titlebar-h);
        background: var(--surface);
        border-bottom: 1px solid var(--border);
        user-select: none;
        -webkit-user-select: none;
    }

    /* Same width and right line as the sidebar below, so the two read as one column. */
    .lead {
        display: flex;
        align-items: center;
        /* sidebar padding + nav item padding: lines the brand up with the nav labels' icons */
        padding: 0 calc(var(--sp-2) + var(--sp-3));
        border-right: 1px solid var(--border);
    }

    .brand {
        font-family: var(--font-display);
        font-weight: 800;
        font-size: 1.125rem;
        letter-spacing: 0.06em;
        text-transform: uppercase;
        color: var(--accent);
        line-height: 1;
    }

    .brand:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
        border-radius: var(--radius-sm);
    }

    .title {
        display: flex;
        align-items: center;
        min-width: 0;
        padding: 0 var(--sp-4);
        background: var(--bg);
        font-size: var(--fs-sm);
        font-weight: 500;
        color: var(--text-muted);
    }

    .title span {
        overflow: hidden;
        white-space: nowrap;
        text-overflow: ellipsis;
    }

    .controls {
        display: flex;
        background: var(--bg);
    }

    .ctl {
        display: grid;
        place-items: center;
        width: 46px;
        height: 100%;
        padding: 0;
        border: 0;
        border-radius: 0;
        background: transparent;
        color: var(--text-muted);
        cursor: default;
        transition: background 120ms var(--ease), color 120ms var(--ease);
    }

    .ctl:hover {
        background: var(--surface-2);
        color: var(--text);
    }

    .ctl:active {
        background: var(--surface-3);
    }

    .ctl.close:hover,
    .ctl.close:active {
        background: var(--danger-fill);
        color: white;
    }

    .ctl:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: -2px;
    }
</style>
