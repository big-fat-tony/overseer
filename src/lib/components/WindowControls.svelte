<script>
    // Minimize, maximize/restore and close for a window drawn without the Windows title bar
    // (the main window's TitleBar, the pop-out video). Full height of whatever bar holds them.
    import { onMount, createEventDispatcher } from 'svelte'
    import { getCurrentWindow } from '@tauri-apps/api/window'
    import { Minus, Square, Copy, X } from '@lucide/svelte'

    /** dispatch `close` instead of closing the window (the owner tidies up first) */
    export let ownClose = false

    const dispatch = createEventDispatcher()
    /** @type {any} */
    let appWindow = null
    let maximized = false

    onMount(() => {
        /** @type {any} */
        let unlisten = null
        let gone = false
        try {
            appWindow = getCurrentWindow()
        } catch {
            return // plain browser (vite dev without Tauri): no window to drive
        }
        const sync = async () => { maximized = await appWindow.isMaximized() }
        sync()
        // On macOS isMaximized() briefly gives a borderless window a title bar, which fires a
        // resize: asking on every resize loops forever. So ask once resizing settles, and only
        // if the size really changed.
        /** @type {any} */
        let timer = null
        let last = ''
        const resized = (/** @type {any} */ e) => {
            clearTimeout(timer)
            timer = setTimeout(() => {
                const size = `${e.payload.width}x${e.payload.height}`
                if (size === last) return
                last = size
                sync()
            }, 150)
        }
        appWindow.onResized(resized).then((/** @type {any} */ u) => { if (gone) u(); else unlisten = u })
        return () => { gone = true; clearTimeout(timer); unlisten?.() }
    })

    const minimize = () => appWindow?.minimize()
    const toggleMaximize = () => appWindow?.toggleMaximize()
    const close = () => (ownClose ? dispatch('close') : appWindow?.close())
</script>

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

<style>
    .controls {
        display: flex;
        align-self: stretch;
        /* the bar it sits in shows through */
        background: transparent;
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
