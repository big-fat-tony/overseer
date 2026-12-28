<script>
    // What is new, over the page: before an update is installed, and once after it. Esc closes it.
    import { createEventDispatcher, onMount } from "svelte"
    import NewsList from "./NewsList.svelte"
    import { X } from "@lucide/svelte"

    export let title = ""
    /** @type {import("$lib/news.js").Release[]} */
    export let releases = []

    const dispatch = createEventDispatcher()
    /** @type {HTMLDialogElement} */
    let dialog
    onMount(() => dialog.showModal())
</script>

<dialog bind:this={dialog} aria-labelledby="news-title" on:close={() => dispatch("close")}>
    <header>
        <h2 id="news-title">{title}</h2>
        <button type="button" class="btn btn-ghost btn-icon btn-sm" aria-label="Close" title="Close" on:click={() => dialog.close()}>
            <X size={14} aria-hidden="true" />
        </button>
    </header>
    <!-- focused first, so that the arrow keys scroll it -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex a11y_autofocus -->
    <div class="list" tabindex="0" role="region" aria-labelledby="news-title" autofocus>
        <NewsList {releases} />
    </div>
    <footer>
        <slot close={() => dialog.close()} />
    </footer>
</dialog>

<style>
    dialog {
        width: min(720px, calc(100vw - var(--sp-10)));
        max-height: min(760px, calc(100vh - var(--sp-12)));
        padding: 0;
        color: var(--text);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        overflow: hidden;
    }
    dialog[open] {
        display: flex;
        flex-direction: column;
    }
    dialog::backdrop {
        background: rgba(10, 13, 17, 0.7);
    }
    header,
    footer {
        display: flex;
        align-items: center;
        gap: var(--sp-3);
        padding: var(--sp-4) var(--sp-5);
    }
    header {
        justify-content: space-between;
        border-bottom: 1px solid var(--border-strong);
    }
    footer {
        justify-content: flex-end;
        border-top: 1px solid var(--border-strong);
    }
    h2 {
        margin: 0;
        overflow-wrap: anywhere;
    }
    .list {
        display: flex;
        flex-direction: column;
        gap: var(--sp-6);
        min-height: 0;
        padding: var(--sp-5);
        overflow-y: auto;
    }
    .list:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: -2px;
    }
</style>
