<script>
    import { createEventDispatcher } from 'svelte'
    import { PanelLeftClose, PanelLeftOpen } from '@lucide/svelte'
    import WindowControls from './WindowControls.svelte'
    import { IS_MAC } from '$lib/platform.js'

    /** Muted text after the brand: the current page's name. */
    export let title = ''
    /** the sidebar is icons only: just the brand's initial */
    export let compact = false
    /** the app's version, and which builds it updates to ("stable" | "nightly") */
    export let version = ''
    export let channel = ''

    const dispatch = createEventDispatcher()

</script>

<header class="titlebar" data-tauri-drag-region>
    <div class="lead" class:compact data-tauri-drag-region>
        {#if compact}
        {:else if IS_MAC}
            <!-- the native title bar says Overseer already: the version takes the brand's place -->
            <span class="mac-meta" data-tauri-drag-region>
                {#if version}<a class="ver" href="/news" title="What's new in this version">v{version}</a>{/if}
                {#if channel}
                    <select class="channel" title="Which builds to update to. Nightly: a build of every change, for testing."
                            aria-label="Update channel" value={channel} on:change={(e) => dispatch('channel', e.currentTarget.value)}>
                        <option value="stable">Stable</option>
                        <option value="nightly">Nightly</option>
                    </select>
                {/if}
            </span>
        {:else}
            <a class="brand" href="/">Overseer</a>
        {/if}
        <button type="button" class="toggle" on:click={() => dispatch('toggle')}
                title={compact ? 'Show the menu labels' : 'Icons only'} aria-label={compact ? 'Show the menu labels' : 'Icons only'}
                aria-pressed={compact}>
            <svelte:component this={compact ? PanelLeftOpen : PanelLeftClose} size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
    </div>
    <div class="title" data-tauri-drag-region>
        {#if title}<span data-tauri-drag-region>{title}</span>{/if}
    </div>
    <div class="meta" data-tauri-drag-region>
        {#if version && !IS_MAC}<a class="ver" href="/news" title="What's new in this version">v{version}</a>{/if}
        {#if channel && !IS_MAC}
            <select class="channel" title="Which builds to update to. Nightly: a build of every change, for testing."
                    aria-label="Update channel" value={channel} on:change={(e) => dispatch('channel', e.currentTarget.value)}>
                <option value="stable">Stable</option>
                <option value="nightly">Nightly</option>
            </select>
        {/if}
    </div>
    {#if !IS_MAC}<WindowControls />{/if}
</header>

<style>
    .titlebar {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: var(--sidebar-w) 1fr auto auto;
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

    .lead {
        justify-content: space-between;
    }
    .lead.compact {
        justify-content: center;
        padding: 0;
    }
    .meta {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        padding: 0 var(--sp-3);
        background: var(--bg);
        font-size: var(--fs-sm);
        color: var(--text-faint);
    }
    .mac-meta {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        min-width: 0;
    }
    .ver {
        font-family: var(--font-mono);
        font-size: var(--fs-micro);
        color: var(--text-faint);
    }
    .ver:hover {
        color: var(--text);
        text-decoration: underline;
    }
    .ver:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
        border-radius: var(--radius-sm);
    }
    .channel {
        height: 24px;
        padding: 0 var(--sp-2);
        border: 1px solid var(--border);
        border-radius: var(--radius-sm);
        background: var(--surface);
        color: var(--text-muted);
        font: inherit;
        font-size: var(--fs-micro);
        cursor: pointer;
    }
    .channel:hover {
        border-color: var(--border-strong);
        color: var(--text);
    }
    .channel:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 1px;
    }
    .toggle {
        display: grid;
        place-items: center;
        width: 28px;
        height: 28px;
        margin-right: calc(-1 * var(--sp-2));
        padding: 0;
        border: 0;
        border-radius: var(--radius-sm);
        background: transparent;
        color: var(--text-faint);
        cursor: pointer;
    }
    .compact .toggle {
        margin: 0;
    }
    .toggle:hover {
        background: var(--surface-2);
        color: var(--text);
    }
    .toggle:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: -2px;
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






</style>
