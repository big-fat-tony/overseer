<script>
    import { onMount, onDestroy } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { Swords, Sparkles, Shuffle, X, CircleX } from "@lucide/svelte"

    const OPTIONS = [
        { id: "engage", label: "Engage", icon: Swords },
        { id: "enchanter", label: "Enchanter", icon: Sparkles },
        { id: "other", label: "Other", icon: Shuffle },
    ]
    const SOURCES = /** @type {Record<string, string>} */ ({
        manual: "You set this",
        chat: "From their chat",
        hover: "From their hover",
    })

    /** @type {{ pillar: string, source: string } | null} */
    let known = null
    let error = ""
    let busy = false
    /** @type {ReturnType<typeof setInterval> | null} */
    let timer = null

    async function poll() {
        try {
            known = /** @type {any} */ (await invoke("get_support_pillar")) ?? null
        } catch {
            // the next poll tries again
        }
    }

    /** @param {string | null} pillar */
    async function set(pillar) {
        busy = true
        error = ""
        try {
            await invoke("set_support_pillar", { pillar })
            await poll()
        } catch (e) {
            error = String(e)
        } finally {
            busy = false
        }
    }

    /** @param {string} id */
    const toggle = (id) => set(manual === id ? null : id)

    onMount(() => {
        poll()
        timer = setInterval(poll, 1000)
    })
    onDestroy(() => timer && clearInterval(timer))

    $: manual = known?.source === "manual" ? known.pillar : null
    $: current = OPTIONS.find((o) => o.id === known?.pillar)
</script>

<div class="support">
    <div class="row">
        <span class="label">Our support plays</span>
        <div class="segmented" role="group" aria-label="Our support plays">
            {#each OPTIONS as o (o.id)}
                <button type="button" aria-pressed={known?.pillar === o.id} disabled={busy}
                        title={manual === o.id ? "Click again to clear" : `Pick as if our support plays ${o.label.toLowerCase()}`}
                        on:click={() => toggle(o.id)}>
                    <svelte:component this={o.icon} size={14} strokeWidth={2} aria-hidden="true" />{o.label}
                </button>
            {/each}
        </div>
        {#if current}
            <span class="state">
                <span class="strong">{current.label}</span>
                <span class="muted"> · {SOURCES[known?.source ?? ""] ?? known?.source}</span>
            </span>
        {:else}
            <span class="muted">Not known: read from their hover</span>
        {/if}
        {#if manual}
            <button type="button" class="btn btn-ghost btn-sm" disabled={busy} on:click={() => set(null)}>
                <X size={14} strokeWidth={2} aria-hidden="true" />Clear
            </button>
        {/if}
    </div>
    <span class="field-help">Overrides what Overseer reads from the support's hover or chat for this champ select's pick.</span>
    {#if error}
        <span class="err"><CircleX size={14} strokeWidth={2} aria-hidden="true" />{error}</span>
    {/if}
</div>

<style>
    .support { display: flex; flex-direction: column; gap: var(--sp-2); }
    .row { display: flex; align-items: center; flex-wrap: wrap; gap: var(--sp-3); }
    .label { font-size: var(--fs-sm); font-weight: 600; color: var(--text-muted); }
    .state { font-size: var(--fs-sm); }
    .strong { font-weight: 600; }
    .err { display: inline-flex; align-items: center; gap: 6px; color: var(--danger); font-size: var(--fs-sm); }
</style>
