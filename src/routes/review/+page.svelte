<script>
    // Reviews: the games waiting for one, the learning objective every review looks for, what the
    // exploratory tags keep pointing at, and the reviews done so far.
    import { onMount } from "svelte"
    import { listMatchStats, listChampions, reviewSetObjective } from "$lib/commands.js"
    import { book, refreshBook } from "$lib/stores/review.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { methodById, trends, categoryById } from "$lib/review/methods.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { NotebookPen, ArrowRight, Target, TrendingUp, Bookmark, ChevronRight, Lock, X, Save } from "@lucide/svelte"

    const { settings, saveSetting } = useFeatureSettings("Review")

    /** @type {Map<number, any>} */
    let games = new Map()
    let champions = new Map()

    onMount(async () => {
        refreshBook()
        const [g, c] = await Promise.allSettled([listMatchStats(), listChampions()])
        if (g.status === "fulfilled") games = new Map(g.value.map((x) => [x.gameId, x]))
        if (c.status === "fulfilled") champions = new Map(c.value.map(([name, id]) => [id, name]))
    })

    $: champ = (/** @type {number} */ id) => champions.get(id) ?? `#${id}`
    $: name = (/** @type {number} */ id) => {
        const g = games.get(id)
        if (!g) return `Game ${id}`
        return `${champ(g.me.championId)}${g.opponent ? ` vs ${champ(g.opponent.championId)}` : ""}`
    }
    $: won = (/** @type {number} */ id) => games.get(id)?.win
    $: done = [...$book.reviews].filter((r) => r.doneAt).sort((a, b) => b.doneAt - a.doneAt)
    $: tags = trends(done.filter((r) => !r.skipped))
    $: blockQueue = $settings.blockQueue ?? true

    // the objective being edited
    let text = ""
    let until = ""
    let editing = false
    $: if (!editing) {
        text = $book.objective?.text ?? ""
        until = $book.objective?.untilMin ? String($book.objective.untilMin) : ""
    }
    async function saveObjective() {
        const t = text.trim()
        const u = Number(until)
        await reviewSetObjective(t ? { text: t, untilMin: u > 0 ? u : null, setAt: Date.now() } : null)
        editing = false
        refreshBook()
    }
    async function clearObjective() {
        text = ""
        await saveObjective()
    }
    function objectiveFrom(/** @type {string} */ id) {
        const c = categoryById(id)
        if (!c) return
        editing = true
        text = `${c.label}: watch for ${c.signs.slice(0, 3).join(", ").toLowerCase()}`
        until = ""
    }

    const when = (/** @type {number} */ ms) =>
        new Date(ms).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" })
</script>

<div class="page">
    <PageHead icon={NotebookPen} title="Review" feature="Review"
              sub="A short review after every game: the moments that decided it, and what to do next time." />

    <section class="section">
        <div class="section-head">
            <h3>Due</h3>
            <label class="check small">
                <input type="checkbox" class="switch" checked={blockQueue} on:change={(e) => saveSetting("blockQueue", e.currentTarget.checked)} />
                <Lock size={14} aria-hidden="true" />Hold the queue until it's done
            </label>
        </div>
        {#if $book.pending.length}
            <ul class="rows">
                {#each [...$book.pending].reverse() as id}
                    <li>
                        <a class="list-row" class:win={won(id) === true} class:loss={won(id) === false} href="/review/{id}">
                            <span class="row-lead"><NotebookPen size={16} aria-hidden="true" /></span>
                            <div class="row-main">
                                <span class="row-title">{name(id)}</span>
                                {#if games.get(id)}<span class="row-meta">{when(games.get(id).playedAt)}</span>{/if}
                            </div>
                            <span class="btn btn-sm btn-primary row-action">Review<ArrowRight size={14} aria-hidden="true" /></span>
                        </a>
                    </li>
                {/each}
            </ul>
        {:else}
            <div class="empty inline">
                <div class="empty-icon"><NotebookPen size={16} /></div>
                <p>Nothing due. When a game ends, its review opens here.</p>
            </div>
        {/if}
    </section>

    <section class="section">
        <div class="section-head"><h3>Learning objective</h3></div>
        {#if $book.objective && !editing}
            <div class="card objective">
                <span class="lo"><Target size={18} aria-hidden="true" />{$book.objective.text}</span>
                {#if $book.objective.untilMin}<span class="muted small">First {$book.objective.untilMin} minutes of each game</span>{/if}
                <div class="cluster">
                    <button class="btn btn-sm" on:click={() => (editing = true)}>Change</button>
                    <button class="btn btn-sm btn-ghost" on:click={clearObjective}><X size={14} aria-hidden="true" />Clear</button>
                </div>
            </div>
        {:else}
            <form class="card objective" on:submit|preventDefault={saveObjective}>
                <p class="muted small">One thing every review checks for, set by a coach or by you from what keeps coming back. For example: "Look over the first 8 minutes for good resets and wave states."</p>
                <div class="field">
                    <label for="lo">Objective</label>
                    <input id="lo" class="input" bind:value={text} on:input={() => (editing = true)} placeholder="Resets and wave states before 8 minutes" />
                </div>
                <div class="field narrow">
                    <label for="lo-until">Only the first … minutes (optional)</label>
                    <input id="lo-until" class="input input-num" type="number" min="1" max="60" bind:value={until} on:input={() => (editing = true)} />
                </div>
                <div class="cluster">
                    <button class="btn btn-primary btn-sm" disabled={!text.trim()}><Save size={14} aria-hidden="true" />Save objective</button>
                    {#if editing}<button type="button" class="btn btn-ghost btn-sm" on:click={() => (editing = false)}>Cancel</button>{/if}
                </div>
            </form>
        {/if}
        {#if $book.pastObjectives?.length}
            <p class="muted small">Before: {$book.pastObjectives.slice(-3).reverse().map((o) => o.text).join(" · ")}</p>
        {/if}
    </section>

    <section class="section">
        <div class="section-head"><h3>What keeps coming back</h3><span class="muted small">From exploratory reviews</span></div>
        {#if tags.length}
            <ul class="rows">
                {#each tags as t}
                    <li class="list-row">
                        <span class="row-lead"><TrendingUp size={16} aria-hidden="true" /></span>
                        <div class="row-main">
                            <span class="row-title">{t.label}</span>
                            <span class="row-meta">{t.count} moment{t.count === 1 ? "" : "s"} in {t.games} game{t.games === 1 ? "" : "s"}</span>
                        </div>
                        <button class="btn btn-sm row-action" on:click={() => objectiveFrom(t.id)}><Target size={14} aria-hidden="true" />Make it the objective</button>
                    </li>
                {/each}
            </ul>
        {:else}
            <p class="muted small">Tag moments in exploratory reviews; a tag that shows up game after game is your next objective.</p>
        {/if}
    </section>

    <section class="section">
        <div class="section-head"><h3>Done</h3>{#if done.length}<span class="muted small">{done.length}</span>{/if}</div>
        {#if done.length}
            <ul class="rows">
                {#each done.slice(0, 30) as r}
                    <li>
                        <a class="list-row" class:win={won(r.gameId) === true} class:loss={won(r.gameId) === false} href="/review/{r.gameId}">
                            <span class="row-time">{when(r.doneAt)}</span>
                            <div class="row-main">
                                <span class="row-title">{name(r.gameId)}</span>
                                <span class="row-meta">
                                    {#if r.skipped}Skipped: {r.skipped}{:else}{methodById(r.method).label} · {r.moments.length} moment{r.moments.length === 1 ? "" : "s"}{#if r.bookmark?.trim()} · <Bookmark size={12} aria-hidden="true" /> {r.bookmark}{/if}{/if}
                                </span>
                            </div>
                            <ChevronRight size={16} aria-hidden="true" class="muted" />
                        </a>
                    </li>
                {/each}
            </ul>
        {:else}
            <p class="muted small">No reviews yet.</p>
        {/if}
    </section>
</div>

<style>
    .small {
        font-size: var(--fs-sm);
    }
    .objective {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
    }
    .objective p {
        margin: 0;
    }
    .lo {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-2);
        font-size: var(--fs-md);
        font-weight: 600;
    }
    .lo :global(svg) {
        color: var(--accent);
    }
    .narrow {
        max-width: 240px;
    }
</style>
