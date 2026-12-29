<script>
    // Says why the queue just stopped: a game is waiting for its review.
    import { tick } from "svelte"
    import { page } from "$app/stores"
    import { goto } from "$app/navigation"
    import { queueHeld, book } from "$lib/stores/review.js"
    import { Lock, X, ArrowRight } from "@lucide/svelte"

    $: count = $book.reminded.length
    $: here = $queueHeld != null && $page.url.pathname === `/review/${$queueHeld}`

    async function open() {
        const id = $queueHeld
        queueHeld.set(null)
        if (!here) await goto(`/review/${id}`)
        await tick()
        document.getElementById("moments")?.scrollIntoView({ behavior: "smooth", block: "start" })
    }
</script>

{#if $queueHeld}
    <div class="toasts" role="status" aria-live="polite">
        <div class="toast warn">
            <Lock size={18} aria-hidden="true" />
            <div class="stack">
                <span class="toast-title">Queue cancelled: review first</span>
                <span class="toast-body">
                    {count > 1 ? `${count} games are` : "Your last game is"} waiting for a review. Overseer holds the
                    queue until it's done; you can turn that off on the Review page.
                </span>
                <button class="btn btn-sm btn-primary go" on:click={open}>
                    {here ? "Go to the moments" : "Review now"}<ArrowRight size={14} aria-hidden="true" />
                </button>
            </div>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Dismiss" title="Dismiss" on:click={() => queueHeld.set(null)}>
                <X size={14} />
            </button>
        </div>
    </div>
{/if}

<style>
    .stack {
        gap: var(--sp-2);
    }
    .go {
        align-self: flex-start;
    }
</style>
