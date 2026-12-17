<script>
    import { onMount, onDestroy } from "svelte"
    import { dodgeTimerStatus, dodgeTimerAdd, dodgeTimerRemove, enableFeature } from "$lib/commands.js"
    import { features } from "$lib/stores/features.js"
    import { dodgeStatus, replay, minutesText } from "$lib/dodge/penalty.js"
    import DodgeCard from "$lib/components/dodge/DodgeCard.svelte"

    /** @type {{ accounts: Record<string, { name: string, dodges: any[] }>, current: { puuid: string, name: string } | null } | null} */
    let status = null
    let error = ""
    let now = Date.now()

    async function load() {
        try {
            status = /** @type {any} */ (await dodgeTimerStatus())
            error = ""
        } catch (e) {
            error = String(e)
        }
    }
    async function act(/** @type {() => Promise<any>} */ f) {
        try {
            await f()
        } catch (e) {
            error = String(e)
        }
        await load()
    }

    const tick = setInterval(() => (now = Date.now()), 1000)
    const poll = setInterval(load, 15000)
    onMount(() => {
        load()
        features.refresh()
    })
    onDestroy(() => {
        clearInterval(tick)
        clearInterval(poll)
    })

    $: on = $features.find((/** @type {any} */ f) => f.id === "DodgeTimer")?.enabled
    $: accounts = Object.entries(status?.accounts ?? {}).map(([puuid, a]) => ({ puuid, ...a }))
    $: current = status?.current
    $: mine = current ? accounts.find((a) => a.puuid === current.puuid) : null
    $: others = accounts
        .filter((a) => a.puuid !== current?.puuid && dodgeStatus(a.dodges, now).level > 0)
    $: history = accounts
        .flatMap((a) => replay(a.dodges).counted.map((d) => ({ ...d, puuid: a.puuid, name: a.name })))
        .sort((a, b) => b.at - a.at)
        .slice(0, 20)
    const when = (/** @type {number} */ ms) =>
        new Date(ms).toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
    const QUEUES = /** @type {Record<number, string>} */ ({ 420: "Solo/Duo", 440: "Flex", 400: "Draft", 430: "Blind", 490: "Quickplay", 450: "ARAM" })
</script>

<div class="page">
    {#if on === false}
        <div class="notice">
            Dodge timer is off, so dodges aren't noticed.
            <button on:click={() => act(async () => { await enableFeature("DodgeTimer"); await features.refresh() })}>Turn on</button>
        </div>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}

    <section class="card">
        <h3>{current ? current.name : "Current account"}</h3>
        {#if !status}
            <p class="muted">Loading…</p>
        {:else if !current}
            <p class="muted">Open the League client to see the account signed in.</p>
        {:else}
            <DodgeCard dodges={mine?.dodges ?? []} {now} />
            <div class="actions">
                <button on:click={() => act(() => dodgeTimerAdd())} title="For a dodge overseer missed, e.g. when the client was closed during champ select">I dodged just now</button>
            </div>
        {/if}
    </section>

    {#if others.length}
        <section class="card">
            <h3>Other accounts</h3>
            {#each others as a (a.puuid)}
                <div class="other">
                    <div class="name">{a.name || "Unknown account"}</div>
                    <DodgeCard dodges={a.dodges} {now} compact />
                </div>
            {/each}
        </section>
    {/if}

    <section class="card">
        <h3>Recent dodges</h3>
        {#if !history.length}
            <p class="muted">None in the last week.</p>
        {:else}
            <table>
                <tbody>
                    {#each history as d (d.puuid + d.at)}
                        <tr>
                            <td>{when(d.at)}</td>
                            <td>{d.name}</td>
                            <td class="muted">{QUEUES[d.queueId ?? 0] ?? `Queue ${d.queueId}`}</td>
                            <td>Level {Math.min(d.level, 3)}</td>
                            <td>{d.lockoutS ? minutesText(Math.round(d.lockoutS / 60)) : minutesText(Math.round((d.lockoutEnd - d.at) / 60000))} lockout{d.lockoutS ? " (from client)" : ""}</td>
                            <td>{d.lp ? `−${d.lp} LP` : ""}</td>
                            <td class="muted">{d.manual ? "added by hand" : ""}</td>
                            <td><button class="x" title="Remove this dodge" on:click={() => act(() => dodgeTimerRemove(d.puuid, d.at))}>×</button></td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        {/if}
    </section>

    <p class="muted small">
        Riot's rules: 1st dodge 6 min and −5 LP, 2nd 30 min and −15 LP, 3rd and later 12 h and −15 LP.
        Each dodge adds 24 h and a level; a level comes off for every 24 h without one. LP only goes in
        ranked. In Master and above a dodge costs more and counts as a loss. Dodges are noticed when the
        client reports your party dodged; closing the client in champ select isn't seen, so add those by hand.
    </p>
</div>

<style>
    .page { display: flex; flex-direction: column; gap: 14px; max-width: 820px; }
    .card {
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        padding: 16px 18px;
    }
    h3 { margin: 0 0 10px; }
    .actions { margin-top: 12px; }
    .other { padding: 8px 0; border-top: 1px solid var(--border); }
    .other:first-of-type { border-top: none; }
    .name { font-weight: 600; margin-bottom: 4px; }
    table { width: 100%; border-collapse: collapse; font-size: 0.9rem; }
    td { padding: 5px 10px 5px 0; border-top: 1px solid var(--border); }
    td:first-child, td:nth-child(4), td:nth-child(6) { white-space: nowrap; }
    tr:first-child td { border-top: none; }
    .x { background: none; border: none; color: var(--text-muted, #8b949e); cursor: pointer; font-size: 1rem; }
    .x:hover { color: #f85149; }
    .notice { padding: 10px 14px; border: 1px solid var(--border); border-radius: var(--radius); display: flex; gap: 12px; align-items: center; }
    .muted { color: var(--text-muted, #8b949e); }
    .small { font-size: 0.85rem; }
    .error { color: #f85149; }
</style>
