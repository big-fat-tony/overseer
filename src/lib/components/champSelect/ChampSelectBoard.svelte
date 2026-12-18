<script>
    // Champ select laid out like the client: our team down the left, theirs down the right, bans
    // and the timer across the top, and whatever goes in the middle (our pick) in the slot.
    import { onMount, onDestroy } from "svelte"
    import { splashUrl, tileUrl } from "$lib/championArt.js"
    import {
        positionLabel, phaseLabel, secondsLeft, pickOrder, slotState, bansOf, playerFor, padTo,
        allySlot, pillarOf, rolePool,
    } from "$lib/champSelect/board.js"
    import { Ban, Timer, Crown, Swords, Shield, Crosshair, Sparkles, Trees, CircleDashed } from "@lucide/svelte"

    /** @type {any} the `champ-select` board */
    export let board = null
    /** @type {any[]} lobby-reveal players, to name our team */
    export let players = []
    /** @type {Map<number, string>} champion id -> name */
    export let champions = new Map()
    /** @type {[string, string][]} support name -> "engage" | "enchanter", from `support_pillar_lists` */
    export let pillarLists = []

    let now = Date.now()
    /** @type {ReturnType<typeof setInterval> | undefined} */
    let tick
    onMount(() => (tick = setInterval(() => (now = Date.now()), 250)))
    onDestroy(() => clearInterval(tick))

    const POS_ICON = /** @type {Record<string, any>} */ ({
        top: Shield, jungle: Trees, middle: Sparkles, bottom: Crosshair, utility: Swords,
    })
    const TIERS = /** @type {Record<string, string>} */ ({
        IRON: "Iron", BRONZE: "Bronze", SILVER: "Silver", GOLD: "Gold", PLATINUM: "Plat",
        EMERALD: "Emerald", DIAMOND: "Diamond", MASTER: "Master", GRANDMASTER: "GM", CHALLENGER: "Chall",
    })
    const DIV = /** @type {Record<string, string>} */ ({ I: "1", II: "2", III: "3", IV: "4" })
    const rankText = (/** @type {any} */ r) =>
        r ? `${TIERS[r.tier] ?? r.tier}${r.division && !["MASTER", "GRANDMASTER", "CHALLENGER"].includes(r.tier) ? " " + (DIV[r.division] ?? r.division) : ""}` : ""

    $: actions = board?.actions ?? []
    $: ours = padTo(pickOrder(board?.myTeam, actions), 5)
    $: theirs = padTo(pickOrder(board?.theirTeam, actions), 5)
    $: bans = bansOf(board)
    $: phase = phaseLabel(board)
    $: left = secondsLeft(board, now)
    $: total = board?.totalMs ? Math.round(board.totalMs / 1000) : null
    $: share = left != null && total ? Math.min(1, left / total) : null
    $: myTurn = actions.some((/** @type {any} */ a) => a.actorCellId === board?.localPlayerCellId && a.isInProgress && !a.completed)
    // champions already locked, greyed in the pool popovers
    $: taken = new Set((board?.actions ?? []).flat().filter((a) => a.completed && a.type === "pick" && a.championId > 0).map((a) => a.championId))
    const name = (/** @type {number} */ id) => (id ? champions.get(id) ?? "" : "")
</script>

<div class="board" class:ended={board && !board.active}>
    <!-- bans and the timer -->
    <div class="band">
        <div class="bans ours" aria-label="Our bans">
            {#each padTo(bans.ours, 5) as b}
                <span class="ban" class:active={b?.active} title={b?.championId ? name(b.championId) : "Ban"}>
                    {#if b?.championId && name(b.championId)}<img src={tileUrl(name(b.championId))} alt="" />{:else}<Ban size={14} strokeWidth={1.75} aria-hidden="true" />{/if}
                </span>
            {/each}
        </div>
        <div class="clock" class:mine={myTurn}>
            <span class="phase">{board ? (board.active ? phase || "Champ select" : "Last champ select") : "Champ select"}</span>
            {#if board?.active && left != null}
                <span class="time"><Timer size={16} strokeWidth={2} aria-hidden="true" />{left}</span>
            {/if}
            {#if myTurn}<span class="turn">Your turn</span>{/if}
            {#if share != null && board?.active}<span class="bar" style="--w:{share * 100}%"></span>{/if}
        </div>
        <div class="bans theirs" aria-label="Their bans">
            {#each padTo(bans.theirs, 5) as b}
                <span class="ban" class:active={b?.active} title={b?.championId ? name(b.championId) : "Ban"}>
                    {#if b?.championId && name(b.championId)}<img src={tileUrl(name(b.championId))} alt="" />{:else}<Ban size={14} strokeWidth={1.75} aria-hidden="true" />{/if}
                </span>
            {/each}
        </div>
    </div>

    <div class="cols">
        <!-- our team -->
        <ol class="team ally" aria-label="Your team">
            {#each ours as cell, i (cell?.cellId ?? `a${i}`)}
                {#if cell}
                    {@const s = allySlot(cell, actions)}
                    {@const champ = name(s.championId)}
                    {@const guess = s.likely ? name(s.likely.championId) : ""}
                    {@const p = playerFor(players, cell, board.localPlayerCellId)}
                    {@const me = cell.cellId === board.localPlayerCellId}
                    {@const Icon = POS_ICON[cell.assignedPosition] ?? CircleDashed}
                    {@const support = cell.assignedPosition === "utility"}
                    {@const pool = me ? [] : rolePool(p, cell.assignedPosition)}
                    <li class="slot-wrap" tabindex={pool.length ? 0 : undefined}>
                    <div class="slot" class:me class:picking={s.picking} class:hovered={s.mode === "hover"} class:split={s.mode === "split"}>
                        {#if s.mode === "split"}
                            {#if champ}<div class="art half left" style="background-image:url('{splashUrl(champ)}')"></div>{/if}
                            {#if guess}<div class="art half right" style="background-image:url('{splashUrl(guess)}')"></div>{/if}
                            <svg class="slash" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><line x1="62" y1="-2" x2="50" y2="102" /></svg>
                            <div class="shade"></div>
                        {:else if champ}
                            <div class="art" style="background-image:url('{splashUrl(champ)}')"></div>
                        {/if}
                        <div class="slot-body">
                            <span class="pos"><Icon size={14} strokeWidth={2} aria-hidden="true" />{positionLabel(cell.assignedPosition) || "Fill"}{#if me}<span class="you">You</span>{/if}</span>
                            {#if s.mode === "split"}
                                <span class="champ" title="{champ ? `Hovering ${champ}` : 'No hover'} / likely {guess}">
                                    <span class:none={!champ}>{champ || "–"}</span><span class="sep" aria-hidden="true">/</span><span class="guess">{guess}</span>
                                </span>
                            {:else}
                                <span class="champ">{champ || (s.picking ? "Picking…" : "")}</span>
                            {/if}
                            <span class="who">
                                {#if p}
                                    <span class="pname">{p.gameName}</span>
                                    {#if p.rank}<span class="rank">{rankText(p.rank)}{#if p.rank.tier === "MASTER" || p.rank.tier === "GRANDMASTER" || p.rank.tier === "CHALLENGER"} {p.rank.lp} LP{/if}</span>{/if}
                                    {#if p.recent?.games}
                                        <span class="pips" aria-label="{p.recent.wins} wins in the last {p.recent.games}">
                                            {#each p.recent.results.slice(0, 10) as win}<span class="pip" class:win></span>{/each}
                                        </span>
                                    {/if}
                                {:else}
                                    <span class="pname faint">{me ? "" : "Hidden"}</span>
                                {/if}
                            </span>
                            {#if s.mode === "split" && s.likely}
                                <span class="state likely" title="Their most played champion lately that is still free">
                                    Likely · {s.likely.games} of {s.likely.of}{#if support && guess} · {pillarOf(guess, pillarLists)}{/if}
                                </span>
                            {:else if s.mode === "hover" && !s.picking}
                                <span class="state">Hovering{#if s.likely} · usual pick{/if}</span>
                            {/if}
                        </div>
                    </div>
                    {#if pool.length}
                        {@const games = pool.reduce((n, c) => n + c.games, 0)}
                        <div class="pool" role="tooltip">
                            <span class="pool-head">{positionLabel(cell.assignedPosition)} pool · {games} games</span>
                            <ul>
                                {#each pool.slice(0, 8) as c (c.championId)}
                                    {@const n = name(c.championId)}
                                    <li class:taken={taken.has(c.championId)}>
                                        {#if n}<img src={tileUrl(n)} alt="" />{/if}
                                        <span class="pool-name">{n || "Unknown"}</span>
                                        <span class="pool-games">{c.games}</span>
                                        <span class="pool-wr" class:good={c.wins * 2 > c.games} class:bad={c.wins * 2 < c.games}>{c.wins}W {c.games - c.wins}L</span>
                                    </li>
                                {/each}
                            </ul>
                            {#if pool.length > 8}<span class="pool-more">+{pool.length - 8} more</span>{/if}
                        </div>
                    {/if}
                    </li>
                {:else}
                    <li class="slot empty"><div class="slot-body"><span class="champ faint">–</span></div></li>
                {/if}
            {/each}
        </ol>

        <!-- the middle: our pick -->
        <div class="centre">
            <slot />
        </div>

        <!-- their team: locked picks only, as in the client -->
        <ol class="team enemy" aria-label="Their team">
            {#each theirs as cell, i (cell?.cellId ?? `e${i}`)}
                {#if cell}
                    {@const s = slotState(cell, actions, false)}
                    {@const champ = name(s.championId)}
                    <li class="slot" class:picking={s.picking} class:locked={s.locked}>
                        {#if champ}<div class="art" style="background-image:url('{splashUrl(champ)}')"></div>{/if}
                        <div class="slot-body">
                            <span class="pos">{#if s.picking}<Crown size={14} strokeWidth={2} aria-hidden="true" />Picking{:else}{champ ? "Locked" : ""}{/if}</span>
                            <span class="champ">{champ}</span>
                        </div>
                    </li>
                {:else}
                    <li class="slot empty"><div class="slot-body"><span class="champ faint">–</span></div></li>
                {/if}
            {/each}
        </ol>
    </div>
</div>

<style>
    .board { display: flex; flex-direction: column; gap: var(--sp-3); }

    /* top band */
    .band {
        display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: var(--sp-4);
        padding: var(--sp-2) var(--sp-3); background: var(--surface); border: 1px solid var(--border);
        border-radius: var(--radius);
    }
    .bans { display: flex; gap: 4px; }
    .bans.theirs { justify-content: flex-end; }
    .ban {
        width: 30px; height: 30px; display: inline-flex; align-items: center; justify-content: center;
        background: var(--surface-2); border: 1px solid var(--border); border-radius: var(--radius-sm);
        color: var(--text-faint); overflow: hidden;
    }
    .ban img { width: 100%; height: 100%; object-fit: cover; filter: grayscale(1) brightness(0.7); }
    .ban.active { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent-line); color: var(--accent); }

    .clock {
        position: relative; display: flex; flex-direction: column; align-items: center; min-width: 180px;
        padding-bottom: 6px;
    }
    .phase {
        font-family: var(--font-display); font-weight: 700; text-transform: uppercase;
        font-size: var(--fs-md); letter-spacing: 0.04em; color: var(--text-muted);
    }
    .time {
        display: inline-flex; align-items: center; gap: 6px; font-family: var(--font-display);
        font-weight: 700; font-size: var(--fs-h1); line-height: 1; font-variant-numeric: tabular-nums;
    }
    .clock.mine .time, .clock.mine .phase { color: var(--accent); }
    .turn { font-size: var(--fs-micro); text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); font-weight: 700; }
    .bar { position: absolute; left: 0; right: 0; bottom: 0; height: 2px; background: var(--border); }
    .bar::after {
        content: ""; position: absolute; left: 50%; top: 0; bottom: 0; width: var(--w);
        transform: translateX(-50%); background: var(--accent); transition: width 250ms linear;
    }

    /* the three columns */
    .cols { display: grid; grid-template-columns: minmax(240px, 300px) minmax(0, 1fr) minmax(200px, 260px); gap: var(--sp-4); align-items: start; }
    .centre { min-width: 0; display: flex; flex-direction: column; gap: var(--sp-3); }
    @media (max-width: 1100px) {
        .cols { grid-template-columns: 1fr 1fr; }
        .centre { grid-column: 1 / -1; order: -1; }
    }
    @media (max-width: 700px) {
        .cols { grid-template-columns: 1fr; }
    }

    .team { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
    .slot {
        position: relative; height: 76px; overflow: hidden; background: var(--surface);
        border: 1px solid var(--border); border-radius: var(--radius-sm);
    }
    .ally .slot { box-shadow: inset 3px 0 0 var(--team-ally); }
    .enemy .slot { box-shadow: inset -3px 0 0 var(--team-enemy); }
    .ally .slot.me { box-shadow: inset 3px 0 0 var(--team-you); border-color: var(--accent-line); }
    .slot.picking { border-color: var(--accent); }
    .slot.picking::after {
        content: ""; position: absolute; inset: 0; pointer-events: none;
        box-shadow: inset 0 0 0 1px var(--accent-glow); animation: pulse 1.4s var(--ease) infinite;
    }
    @keyframes pulse { 50% { opacity: 0.3; } }
    @media (prefers-reduced-motion: reduce) { .slot.picking::after { animation: none; } }

    /* splash behind a dark fade, from the outer edge */
    .art {
        position: absolute; inset: 0; background-size: cover; background-position: 70% 20%;
        -webkit-mask-image: linear-gradient(to right, transparent 15%, #000 85%);
        mask-image: linear-gradient(to right, transparent 15%, #000 85%);
        opacity: 0.85;
    }
    .enemy .art {
        background-position: 30% 20%;
        -webkit-mask-image: linear-gradient(to left, transparent 15%, #000 85%);
        mask-image: linear-gradient(to left, transparent 15%, #000 85%);
    }
    .slot.hovered .art { opacity: 0.35; filter: grayscale(0.6); }

    .slot-body {
        position: relative; height: 100%; display: flex; flex-direction: column; justify-content: center;
        gap: 2px; padding: 0 var(--sp-3) 0 calc(var(--sp-3) + 3px);
    }
    .enemy .slot-body { align-items: flex-end; text-align: right; padding: 0 calc(var(--sp-3) + 3px) 0 var(--sp-3); }
    .pos {
        display: inline-flex; align-items: center; gap: 5px; font-size: var(--fs-micro);
        text-transform: uppercase; letter-spacing: 0.08em; color: var(--text-muted); font-weight: 600;
    }
    .you {
        margin-left: 4px; padding: 0 5px; border-radius: var(--radius-sm); background: var(--accent-soft);
        color: var(--accent); letter-spacing: 0.06em;
    }
    .champ {
        font-family: var(--font-display); font-weight: 700; text-transform: uppercase;
        font-size: var(--fs-h2); line-height: 1.05; letter-spacing: 0.02em; min-height: 1em;
        white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%;
    }
    .slot.hovered .champ { color: var(--text-muted); }

    /* hover / likely: each splash on its side of a slash */
    .art.half { -webkit-mask-image: none; mask-image: none; }
    .art.left { clip-path: polygon(0 0, 62% 0, 50% 100%, 0 100%); opacity: 0.5; filter: grayscale(0.5); background-position: 40% 20%; }
    .art.right { clip-path: polygon(62% 0, 100% 0, 100% 100%, 50% 100%); opacity: 0.55; filter: grayscale(0.25); background-position: 80% 20%; }
    .shade { position: absolute; inset: 0; background: linear-gradient(to right, var(--surface) 0%, transparent 70%); opacity: 0.85; }
    .slash { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
    .slash line { stroke: var(--text-muted); stroke-width: 1.5; vector-effect: non-scaling-stroke; }
    .champ .sep { margin: 0 6px; color: var(--text-faint); font-weight: 400; }
    .champ .guess { color: var(--text-muted); font-style: italic; }
    .champ .none { color: var(--text-faint); }
    .who { display: flex; align-items: center; gap: var(--sp-2); font-size: var(--fs-sm); min-width: 0; }
    .pname { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 110px; }
    .rank { color: var(--text-muted); white-space: nowrap; }
    .pips { display: inline-flex; gap: 2px; }
    .pips .pip { width: 4px; height: 10px; }
    /* on top of the splash art: a dark pill so it reads on any picture */
    .state {
        position: absolute; right: var(--sp-2); top: var(--sp-2); font-size: var(--fs-micro);
        text-transform: uppercase; letter-spacing: 0.08em; font-weight: 600; color: var(--text);
        background: var(--surface-translucent); padding: 1px 6px; border-radius: var(--radius-sm);
    }
    .faint { color: var(--text-faint); }
    .slot.empty { background: var(--surface-2); border-style: dashed; box-shadow: none; }

    /* a teammate's pool for their role, beside their slot on hover */
    .slot-wrap { position: relative; list-style: none; outline: none; }
    .pool {
        position: absolute; left: calc(100% + 8px); top: 0; z-index: 20; width: 240px;
        display: none; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3);
        background: var(--surface-2); border: 1px solid var(--border); border-radius: var(--radius-sm);
        box-shadow: 0 10px 28px rgba(0, 0, 0, 0.5);
    }
    .slot-wrap:hover .pool, .slot-wrap:focus-visible .pool { display: flex; }
    .slot-wrap:focus-visible .slot { border-color: var(--accent-line); }
    .pool-head { font-size: var(--fs-micro); font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; color: var(--text-muted); }
    .pool ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
    .pool li { display: grid; grid-template-columns: 24px 1fr auto auto; align-items: center; gap: 8px; font-size: var(--fs-sm); }
    .pool li img { width: 24px; height: 24px; border-radius: 3px; }
    .pool li.taken { opacity: 0.4; }
    .pool li.taken .pool-name { text-decoration: line-through; }
    .pool-name { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .pool-games { font-weight: 700; font-variant-numeric: tabular-nums; }
    .pool-wr { font-size: var(--fs-micro); color: var(--text-faint); font-variant-numeric: tabular-nums; min-width: 44px; text-align: right; }
    .pool-wr.good { color: var(--win); }
    .pool-wr.bad { color: var(--danger); }
    .pool-more { font-size: var(--fs-micro); color: var(--text-faint); }
    @media (max-width: 700px) { .pool { left: 0; top: calc(100% + 6px); } }
</style>
