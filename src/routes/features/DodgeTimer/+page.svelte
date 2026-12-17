<script>
    import { onMount, onDestroy } from "svelte"
    import { dodgeTimerStatus, dodgeTimerAdd, dodgeTimerRemove, enableFeature } from "$lib/commands.js"
    import { features } from "$lib/stores/features.js"
    import { dodgeStatus, replay, minutesText } from "$lib/dodge/penalty.js"
    import DodgeCard from "$lib/components/dodge/DodgeCard.svelte"
    import PageHead from "$lib/components/PageHead.svelte"
    import { Timer, TriangleAlert, CircleX, Power, Plus, Trash2, UserRound, History, Info } from "@lucide/svelte"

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
    <PageHead icon={Timer} title="Dodge timer" feature="DodgeTimer"
              sub="Your queue lockout, dodge level and what the next dodge costs." />

    {#if on === false}
        <div class="notice warn">
            <TriangleAlert size={16} strokeWidth={1.75} aria-hidden="true" />
            <span class="notice-text">Dodge timer is off, so dodges aren't noticed.</span>
            <button class="btn btn-sm" on:click={() => act(async () => { await enableFeature("DodgeTimer"); await features.refresh() })}>
                <Power size={14} strokeWidth={2} aria-hidden="true" />Turn on
            </button>
        </div>
    {/if}
    {#if error}
        <div class="notice error" role="alert">
            <CircleX size={16} strokeWidth={1.75} aria-hidden="true" />
            <span>{error}</span>
        </div>
    {/if}

    <section class="card account">
        <div class="card-head">
            <h2>{current ? current.name : "Current account"}</h2>
            {#if current}
                <button class="btn btn-sm" on:click={() => act(() => dodgeTimerAdd())} title="For a dodge overseer missed, e.g. when the client was closed during champ select">
                    <Plus size={14} strokeWidth={2} aria-hidden="true" />I dodged just now
                </button>
            {/if}
        </div>
        {#if !status}
            <div class="skeleton" style="height: 64px"></div>
        {:else if !current}
            <div class="empty inline">
                <div class="empty-icon"><UserRound size={16} strokeWidth={1.75} aria-hidden="true" /></div>
                <span>Open the League client to see the account signed in.</span>
            </div>
        {:else}
            <DodgeCard dodges={mine?.dodges ?? []} {now} />
        {/if}
    </section>

    {#if others.length}
        <section class="section">
            <div class="section-head"><h3>Other accounts</h3></div>
            <ul class="rows">
                {#each others as a (a.puuid)}
                    <li class="list-row other">
                        <span class="row-title">{a.name || "Unknown account"}</span>
                        <DodgeCard dodges={a.dodges} {now} compact />
                    </li>
                {/each}
            </ul>
        </section>
    {/if}

    <section class="section">
        <div class="section-head"><h3>Recent dodges</h3></div>
        {#if !history.length}
            <div class="empty inline">
                <div class="empty-icon"><History size={16} strokeWidth={1.75} aria-hidden="true" /></div>
                <span>None in the last week.</span>
            </div>
        {:else}
            <table class="table">
                <thead>
                    <tr>
                        <th>When</th>
                        <th>Account</th>
                        <th>Queue</th>
                        <th>Level</th>
                        <th>Lockout</th>
                        <th class="num">LP</th>
                        <th></th>
                        <th><span class="sr-only">Remove</span></th>
                    </tr>
                </thead>
                <tbody>
                    {#each history as d (d.puuid + d.at)}
                        <tr>
                            <td class="nowrap">{when(d.at)}</td>
                            <td>{d.name}</td>
                            <td class="muted">{QUEUES[d.queueId ?? 0] ?? `Queue ${d.queueId}`}</td>
                            <td class="nowrap num">Level {Math.min(d.level, 3)}</td>
                            <td>{d.lockoutS ? minutesText(Math.round(d.lockoutS / 60)) : minutesText(Math.round((d.lockoutEnd - d.at) / 60000))} lockout{d.lockoutS ? " (from client)" : ""}</td>
                            <td class="num nowrap" class:neg={d.lp}>{d.lp ? `−${d.lp} LP` : ""}</td>
                            <td class="muted">{d.manual ? "added by hand" : ""}</td>
                            <td class="act">
                                <button class="btn btn-ghost btn-icon btn-sm" title="Remove this dodge" aria-label="Remove this dodge"
                                        on:click={() => act(() => dodgeTimerRemove(d.puuid, d.at))}>
                                    <Trash2 size={14} strokeWidth={2} aria-hidden="true" />
                                </button>
                            </td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        {/if}
    </section>

    <p class="hint">
        <Info size={14} strokeWidth={2} aria-hidden="true" />
        <span>Riot's rules: 1st dodge 6 min and −5 LP, 2nd 30 min and −15 LP, 3rd and later 12 h and −15 LP.
        Each dodge adds 24 h and a level; a level comes off for every 24 h without one. LP only goes in
        ranked. In Master and above a dodge costs more and counts as a loss. Dodges are noticed when the
        client reports your party dodged; closing the client in champ select isn't seen, so add those by hand.</span>
    </p>
</div>

<style>
    .page { max-width: 880px; }
    .notice { align-items: center; }
    .notice-text { flex: 1; }
    .card-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--sp-3);
        flex-wrap: wrap;
    }
    .other {
        grid-template-columns: minmax(120px, 200px) 1fr;
        align-items: start;
    }
    .other .row-title { padding-top: 4px; }
    .nowrap { white-space: nowrap; }
    .act { width: 1%; text-align: right; }
    .hint { margin: 0; max-width: 72ch; }
</style>
