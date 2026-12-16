<script>
    // When and in what state you win: by game in a session, after wins or losses, by time of
    // day and session length. Each win rate shows its 95% range, so small samples look small.
    import { byGameInSession, afterResults, byTimeOfDay, bySessionLength, sessions, habitHint } from "$lib/stats/sessions.js"

    /** @type {any[]} games, oldest first */
    export let games = []

    $: groups = [
        { title: "Game of the session", note: "A session ends after an hour without play.", rows: byGameInSession(games) },
        { title: "After the last game", note: "The next game in the same session.", rows: afterResults(games) },
        { title: "Session length", note: "Every game of a session, by how long it ran.", rows: bySessionLength(games) },
        { title: "Time of day", note: "When the game started, your local time.", rows: byTimeOfDay(games) },
    ]
    $: all = sessions(games)
    $: overall = games.length ? games.filter((g) => g.win).length / games.length : 0
    $: hint = habitHint(games)
    const pct = (v) => `${Math.round(v * 100)}%`
</script>

{#if !games.length}
    <div class="card"><p class="muted">No games with these filters.</p></div>
{:else}
    <p class="muted small">
        {games.length} games in {all.length} sessions, {(games.length / all.length).toFixed(1)} games per session.
        Bars show the win rate; the line through each is where the true rate likely is (95%). The dashed line is your
        overall {pct(overall)}. Rows whose line crosses it don't differ in a way the data can show yet.
    </p>
    {#if hint}<div class="notice">{hint}</div>{/if}

    <div class="groups">
        {#each groups as g}
            <section class="card">
                <h3>{g.title}</h3>
                <p class="muted small">{g.note}</p>
                <ul>
                    {#each g.rows as r}
                        <li class:empty={!r.n}>
                            <span class="label">{r.label}</span>
                            <span class="track">
                                {#if r.n}
                                    <span class="fill" class:good={r.lo > overall} class:bad={r.hi < overall}
                                          style="width:{r.rate * 100}%"></span>
                                    <span class="range" style="left:{r.lo * 100}%; width:{(r.hi - r.lo) * 100}%"></span>
                                {/if}
                                <span class="mean" style="left:{overall * 100}%"></span>
                            </span>
                            <span class="value">
                                {#if r.n}{pct(r.rate)} <span class="muted">{r.wins}/{r.n}</span>{:else}<span class="muted">–</span>{/if}
                            </span>
                        </li>
                    {/each}
                </ul>
            </section>
        {/each}
    </div>
{/if}

<style>
    .groups {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
        gap: 14px;
    }
    h3 {
        margin: 0;
    }
    ul {
        list-style: none;
        margin: 8px 0 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 8px;
    }
    li {
        display: grid;
        grid-template-columns: 130px 1fr 80px;
        gap: 10px;
        align-items: center;
        font-size: 0.9rem;
    }
    li.empty {
        opacity: 0.5;
    }
    .track {
        position: relative;
        height: 14px;
        background: var(--border);
        border-radius: 4px;
    }
    .fill {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        border-radius: 4px;
        background: #8aa4c8;
    }
    .fill.good {
        background: #2f9e6e;
    }
    .fill.bad {
        background: #d0505a;
    }
    .range {
        position: absolute;
        top: 6px;
        height: 2px;
        background: rgba(0, 0, 0, 0.55);
    }
    .mean {
        position: absolute;
        top: -3px;
        bottom: -3px;
        border-left: 1px dashed currentColor;
        opacity: 0.6;
    }
    .value {
        text-align: right;
        white-space: nowrap;
    }
</style>
