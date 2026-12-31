<script>
    // Skins: choose any champion from a dropdown to see and set its skins; the champions with a
    // skin set are listed above it.
    // `?champion=MissFortune` opens that champion (the champion pool links here).
    import { onDestroy, onMount } from "svelte"
    import { page } from "$app/stores"
    import { open } from "@tauri-apps/plugin-dialog"
    import { listChampions, wadSwapLeagueFolder, wadSwapNotPutBack } from "$lib/commands.js"
    import { IN_GAMES, notPutBackLine } from "$lib/skins/inGames.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { tileUrl, championKey } from "$lib/championArt.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import SkinPicker from "$lib/components/pool/SkinPicker.svelte"
    import { Shirt, Pencil, X, Search, ChevronDown, TriangleAlert } from "@lucide/svelte"

    const { settings, loaded, saveSetting } = useFeatureSettings("WadSwap")

    /** This many of League's files could not be put back. */
    let left = 0
    const look = () => wadSwapNotPutBack().then((n) => (left = n), () => {})
    look()
    const timer = setInterval(look, 3000)
    onDestroy(() => clearInterval(timer))

    let delay = 5000
    $: if ($loaded) delay = $settings.swapDelayMs ?? 5000
    $: gameDir = $settings.gameDir || ""
    /** The install in use: undefined while looking, null when none was found */
    /** @type {string | null | undefined} */
    let found = undefined
    $: if ($loaded) lookForLeague(gameDir)

    async function lookForLeague(/** @type {string} */ _setTo) {
        found = undefined
        try {
            found = await wadSwapLeagueFolder()
        } catch {
            found = null
        }
    }

    /** @type {[string, number][]} */
    let champions = []
    let query = ""
    let listOpen = false
    /** Which champions the dropdown lists: "all", "set" (a skin chosen) or "unset" */
    let filter = "all"
    const FILTERS = [["all", "All"], ["set", "Skin set"], ["unset", "No skin"]]
    let active = 0
    /** The champion whose skins are open: [name, id] */
    /** @type {[string, number] | null} */
    let open_ = null

    onMount(async () => {
        try {
            champions = (await listChampions()).slice().sort((a, b) => a[0].localeCompare(b[0]))
        } catch {
            champions = []
        }
        const want = $page.url.searchParams.get("champion")
        if (want) open_ = champions.find(([n]) => championKey(n).toLowerCase() === want.toLowerCase()) ?? null
    })

    $: choices = $settings.skinChoices || {}
    $: gearChoices = $settings.gearChoices || {}
    $: chosenOf = (/** @type {number} */ id) => Number(choices[id] ?? id * 1000)
    $: hasSkin = (/** @type {number} */ id) => chosenOf(id) % 1000 !== 0
    $: q = query.trim().toLowerCase()
    $: shown = champions.filter(
        ([n, id]) =>
            (!q || n.toLowerCase().includes(q)) &&
            (filter === "all" || (filter === "set") === hasSkin(id)),
    )
    // those with a skin chosen first, then the rest, each alphabetically
    $: ordered = [...shown.filter(([, id]) => hasSkin(id)), ...shown.filter(([, id]) => !hasSkin(id))]
    $: withSkin = champions.filter(([, id]) => hasSkin(id))
    $: if (active >= ordered.length) active = 0

    /** Narrows the open champion's skins by name */
    let skinQuery = ""

    function openChampion(/** @type {[string, number]} */ c) {
        if (open_?.[1] !== c[1]) skinQuery = ""
        open_ = c
        query = ""
        listOpen = false
    }

    function onKey(/** @type {KeyboardEvent} */ e) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault()
            listOpen = true
            const step = e.key === "ArrowDown" ? 1 : -1
            active = (active + step + ordered.length) % Math.max(ordered.length, 1)
            document.getElementById(`champ-opt-${active}`)?.scrollIntoView({ block: "nearest" })
        } else if (e.key === "Enter" && listOpen && ordered[active]) {
            e.preventDefault()
            openChampion(ordered[active])
            /** @type {HTMLElement} */ (e.target).blur()
        } else if (e.key === "Escape") {
            listOpen = false
        }
    }

    function setSkin(/** @type {number} */ championId, /** @type {number} */ skinId) {
        const next = { ...choices }
        if (skinId % 1000 === 0) delete next[championId]
        else next[championId] = skinId
        saveSetting("skinChoices", next)
    }

    function setGear(/** @type {number} */ championId, /** @type {number} */ gear) {
        // keyed by champion; skin ids (over 1000) are from before gears were per champion
        const next = Object.fromEntries(Object.entries(gearChoices).filter(([k]) => Number(k) < 1000))
        if (gear === 0) delete next[championId]
        else next[championId] = gear
        saveSetting("gearChoices", next)
    }

    async function choose(key, current) {
        const picked = await open({ directory: true, defaultPath: current || undefined })
        if (typeof picked === "string") saveSetting(key, picked)
    }
</script>

<div class="page">
    <PageHead icon={Shirt} title="Skins" />

    {#if !IN_GAMES}
        <div class="notice warn">
            <TriangleAlert size={16} aria-hidden="true" />
            <span>Changing skins in real games is switched off for now: League's protection has reported the changed files and warns of an account ban.</span>
        </div>
    {/if}
    {#if left}
        <div class="notice error" role="alert"><TriangleAlert size={16} aria-hidden="true" /><span>{notPutBackLine(left)}</span></div>
    {/if}

    {#if $loaded}
        {#if IN_GAMES}
        <section class="section">
            <div class="section-head">
                <h3>Champions</h3>
                <span class="muted small">Made from the game's own files ahead of time, once per patch, and put in when you lock that champion.</span>
            </div>

            <div class="find">
            <div class="combo">
                <div class="input-wrap">
                    <Search size={16} aria-hidden="true" />
                    <input class="input" type="text" placeholder="Choose a champion" aria-label="Choose a champion"
                           role="combobox" aria-expanded={listOpen} aria-controls="champ-list"
                           aria-activedescendant={listOpen && ordered[active] ? `champ-opt-${active}` : undefined}
                           bind:value={query}
                           on:input={() => { listOpen = true; active = 0 }}
                           on:focus={() => (listOpen = true)}
                           on:click={() => (listOpen = true)}
                           on:blur={() => (listOpen = false)}
                           on:keydown={onKey} />
                    <ChevronDown size={16} aria-hidden="true" class="chev" />
                </div>
                {#if listOpen}
                    <ul class="dropdown" id="champ-list" role="listbox" aria-label="Champions">
                        {#each ordered as c, i (c[1])}
                            {@const [name, id] = c}
                            <li id="champ-opt-{i}" role="option" aria-selected={i === active} class="option" class:active={i === active}
                                on:mousedown|preventDefault={() => openChampion(c)} on:mousemove={() => (active = i)}>
                                <img src={tileUrl(name)} alt="" loading="lazy" />
                                <span class="truncate">{name}</span>
                                {#if hasSkin(id)}<Shirt size={14} strokeWidth={1.75} aria-label="Skin chosen" class="mark" />{/if}
                            </li>
                        {:else}
                            <li class="none muted small">{!champions.length ? "Loading champions…" : q ? `No champion matches "${query}".` : filter === "set" ? "No champion has a skin set yet." : "Every champion has a skin set."}</li>
                        {/each}
                    </ul>
                {/if}
            </div>
            <div class="segmented" role="group" aria-label="Show champions">
                {#each FILTERS as [key, label]}
                    <button aria-pressed={filter === key}
                            on:click={() => { filter = key; active = 0 }}>{label}</button>
                {/each}
            </div>
            </div>

            {#if withSkin.length}
                <div class="set-list" aria-label="Champions with a skin set">
                    {#each withSkin as c (c[1])}
                        {@const [name, id] = c}
                        <button class="chip set-chip" class:on={open_?.[1] === id} aria-pressed={open_?.[1] === id}
                                on:click={() => openChampion(c)}>
                            <img src={tileUrl(name)} alt="" />{name}
                        </button>
                    {/each}
                </div>
            {/if}

            {#if open_}
                {@const [name, id] = open_}
                <div class="picker">
                    <div class="picker-head">
                        <img class="tile" src={tileUrl(name)} alt="" />
                        <span class="picker-title">{name}</span>
                        <div class="input-wrap skin-search">
                            <Search size={16} aria-hidden="true" />
                            <input class="input" type="search" placeholder="Search {name}'s skins"
                                   aria-label="Search {name}'s skins" bind:value={skinQuery} />
                        </div>
                    </div>
                    <SkinPicker champion={name} championId={id} query={skinQuery} chosen={chosenOf(id)} gear={Number(gearChoices[id] ?? 0)}
                                on:choose={(e) => setSkin(id, e.detail)}
                                on:gear={(e) => setGear(id, e.detail)} />
                </div>
            {:else}
                <div class="empty inline">
                    <div class="empty-icon"><Shirt size={16} /></div>
                    <span class="muted small">Choose a champion to see their skins. Any champion works, in your pool or not.</span>
                </div>
            {/if}
        </section>

        <section class="section">
            <div class="section-head"><h3>Other players</h3></div>
            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={$settings.othersDefault ?? true}
                           on:change={(e) => saveSetting("othersDefault", e.currentTarget.checked)} />
                    <span>Show every other champion in its default skin</span>
                </label>
                <span class="field-help">For clarity: allies and enemies look as they do without skins, so their abilities read the way you know them. A few old skins can't be changed and show as they are. In blind pick the enemies are only known as the game starts, so on a slow disk they may keep their skins.</span>
            </div>
        </section>

        <section class="section">
            <div class="section-head"><h3>Map</h3></div>
            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={$settings.normalMap ?? false}
                           on:change={(e) => saveSetting("normalMap", e.currentTarget.checked)} />
                    <span>Normal Summoner's Rift (no winter map)</span>
                </label>
                <span class="field-help">The usual Summoner's Rift while an event runs: no snow on the ground, and lane minions, turrets, inhibitors, the nexus and jungle monsters in their usual look. Event props, effects and the event train are hidden. Works with or without a skin chosen. The first game after a patch takes longer, while the map's files are copied once.</span>
            </div>
        </section>

        {/if}

        <details class="advanced" open={!IN_GAMES}>
            <summary>{IN_GAMES ? "Advanced" : "League folder"}</summary>
            <div class="field">
                <span class="field-label">League folder</span>
                <div class="field-row">
                    <input class="input path" readonly value={found ?? gameDir}
                           placeholder={found === undefined ? "Looking…" : "Not found"}
                           title={found ?? gameDir} aria-label="League folder" />
                    <button class="btn" on:click={() => choose("gameDir", gameDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if gameDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("gameDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                {#if found === null}
                    <span class="field-help warn"><TriangleAlert size={14} aria-hidden="true" />League wasn't found{gameDir ? " in the folder set" : ""}. Set the folder League is installed in.</span>
                {:else}
                    <span class="field-help">{gameDir ? "Set by hand." : "Found by itself"} from Riot's launcher, the usual install places or a search for the app. Set it only if your League install isn't found.</span>
                {/if}
            </div>
            {#if IN_GAMES}<div class="field slider">
                <label for="swap-delay">Swap back after loading</label>
                <input id="swap-delay" type="range" min="0" max="30000" step="500"
                       bind:value={delay} on:change={() => saveSetting("swapDelayMs", delay)} />
                <span class="value num">{(delay / 1000).toFixed(1)} s</span>
                <span class="field-help">How long after the loading screen ends the game's own files go back on disk.</span>
            </div>{/if}
        </details>
    {/if}
</div>

<style>
    .field-row {
        flex-wrap: nowrap;
        align-items: center;
    }
    .path {
        flex: 1;
        min-width: 0;
    }
    .warn {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-1);
        color: var(--warn);
    }
    .advanced {
        margin-top: var(--sp-6);
        color: var(--text-muted);
    }
    .advanced summary {
        cursor: pointer;
        font-size: var(--fs-sm);
        margin-bottom: var(--sp-4);
    }
    .advanced[open] {
        display: flex;
        flex-direction: column;
        gap: var(--sp-5);
    }
    .small {
        font-size: var(--fs-sm);
    }
    .picker {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
        padding: var(--sp-4);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        background: var(--surface);
    }
    .picker-head {
        display: flex;
        align-items: center;
        gap: var(--sp-3);
    }
    .skin-search {
        margin-left: auto;
        width: min(260px, 45%);
    }
    .picker-title {
        font-family: var(--font-display);
        font-weight: 700;
        font-size: var(--fs-h2);
        text-transform: uppercase;
    }
    .tile {
        width: 32px;
        height: 32px;
        border-radius: var(--radius-sm);
    }
    .find {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--sp-3);
    }
    .combo {
        position: relative;
        flex: 0 1 360px;
    }
    .combo :global(.chev) {
        position: absolute;
        right: var(--sp-3);
        top: 50%;
        transform: translateY(-50%);
        color: var(--text-muted);
        pointer-events: none;
    }
    .dropdown {
        position: absolute;
        top: calc(100% + var(--sp-1));
        left: 0;
        right: 0;
        list-style: none;
        margin: 0;
        padding: var(--sp-1);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius);
        max-height: 320px;
        overflow-y: auto;
        box-shadow: var(--shadow);
        z-index: 30;
    }
    .option {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        height: 34px;
        padding: 0 var(--sp-2);
        border-radius: var(--radius-sm);
        color: var(--text);
        font-weight: 500;
        cursor: pointer;
    }
    .option.active {
        background: var(--accent-soft);
        color: var(--accent-hover);
    }
    .option img {
        width: 24px;
        height: 24px;
        border-radius: 2px;
    }
    .option :global(.mark) {
        margin-left: auto;
        flex-shrink: 0;
        color: var(--accent);
    }
    .none {
        padding: var(--sp-2);
    }
    .set-list {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-2);
    }
    .set-chip {
        cursor: pointer;
        font: inherit;
        font-size: var(--fs-sm);
    }
    .set-chip img {
        width: 18px;
        height: 18px;
        border-radius: 2px;
    }
    .set-chip.on {
        border-color: var(--accent-line);
        background: var(--accent-soft);
    }
    .slider {
        display: grid;
        grid-template-columns: 1fr auto;
        gap: 6px var(--sp-3);
        align-items: center;
        max-width: 420px;
    }
    .slider label, .slider .field-help {
        grid-column: 1 / -1;
    }
    .slider input {
        width: 100%;
        margin: 0;
    }
    .value {
        min-width: 8ch;
        text-align: right;
        font-weight: 600;
        font-size: var(--fs-base);
    }
</style>
