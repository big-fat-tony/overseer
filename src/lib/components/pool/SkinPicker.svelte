<script>
    // The skin to wear on one champion: its skins as loading-screen cards. Clicking a skin
    // chooses it and, when it has chromas or gears, opens them under its row. Picking one
    // dispatches `choose` (the skin id; champion * 1000 is the default) or `gear` (the gear's
    // index, for the champion: a skin's chromas have its gears): the owner saves it.
    import { createEventDispatcher } from "svelte"
    import { wadSwapSkins } from "$lib/commands.js"
    import { loadingUrl } from "$lib/championArt.js"
    import { Shirt, Check, Palette, Crosshair } from "@lucide/svelte"

    /** The champion's name ("Miss Fortune") and id (21) */
    export let champion = ""
    export let championId = 0
    /** The chosen skin id; championId * 1000 (the default) when none */
    export let chosen = 0
    /** The gear built into the chosen skin, when it has gears: an index in its gears */
    export let gear = 0
    /** Narrows the skins shown by name (a skin shows when it or one of its chromas matches) */
    export let query = ""

    const dispatch = createEventDispatcher()

    /** @type {{ id: number, name: string, chromaOf: number | null, colors: string[], image: string | null, gears: string[], tier: string | null, legacy: boolean }[]} */
    let skins = []
    let error = ""
    let loading = false
    let shownFor = 0
    /** The skin whose chromas are open */
    let opened = 0

    $: if (championId && championId !== shownFor) load(championId)

    async function load(/** @type {number} */ id) {
        shownFor = id
        opened = 0
        loading = true
        error = ""
        try {
            skins = await wadSwapSkins(id)
        } catch (e) {
            skins = []
            error = String(e)
        }
        loading = false
    }


    // skins with their chromas under them; the default skin first
    $: bases = skins.filter((s) => s.chromaOf == null)
    $: chromasOf = skins.reduce((/** @type {Record<number, any[]>} */ m, s) => {
        if (s.chromaOf != null) (m[s.chromaOf] ||= []).push(s)
        return m
    }, {})
    // the default first, then by tier (the rarest first), each tier in release order
    const RANK = ["Exalted", "Transcendent", "Ultimate", "Mythic", "Legendary", "Epic"]
    const rank = (/** @type {any} */ s) => {
        const r = RANK.indexOf(s.tier ?? "")
        return r < 0 ? RANK.length : r
    }
    $: q = query.trim().toLowerCase()
    $: matches = (/** @type {any} */ s) =>
        !q || s.name.toLowerCase().includes(q) || (chromasOf[s.id] ?? []).some((c) => c.name.toLowerCase().includes(q))
    $: cards = [
        { id: championId * 1000, name: "Default", chromaOf: null, colors: [], image: null, gears: [], tier: null, legacy: false },
        ...bases.filter((s) => s.id % 1000 !== 0).sort((a, b) => rank(a) - rank(b) || a.id - b.id),
    ].filter((s) => matches(s))
    /** The card the chosen skin is on: the skin itself, or the skin a chosen chroma recolours */
    $: chosenCard = skins.find((s) => s.id === chosen)?.chromaOf ?? chosen

    // a chosen chroma shows its skin's chromas open
    $: if (!opened && chosenCard !== chosen) opened = chosenCard

    const choose = (/** @type {number} */ id) => dispatch("choose", id)

    /** The skin (or chroma) whose gears the card's panel shows: the chosen one when it's on it */
    const gearSkin = (/** @type {number} */ card) =>
        skins.find((s) => s.id === (chosenCard === card ? chosen : card))
    const hasPanel = (/** @type {number} */ id) =>
        !!chromasOf[id]?.length || !!skins.find((s) => s.id === id)?.gears?.length

    /** "Gun2025" -> "Gun 2025" */
    const gearLabel = (/** @type {string} */ name) => name.replace(/([A-Za-z])(\d)/, "$1 $2").replace(/_/g, " ")

    function pickSkin(/** @type {number} */ id) {
        opened = hasPanel(id) ? id : 0
        // keep a chosen chroma of this skin when it's clicked again
        if (chosenCard !== id) choose(id)
    }

    /** "Cosmic Queen Ashe (Obsidian)" under Cosmic Queen Ashe -> "Obsidian" */
    function chromaLabel(/** @type {string} */ name, /** @type {string} */ skin) {
        const rest = name.startsWith(skin) ? name.slice(skin.length).trim() : name
        return rest.replace(/^\((.*)\)$/, "$1").trim() || name
    }

    // a skin's tier as a WoW item quality colour: standard uncommon green, Epic purple,
    // Legendary orange, Mythic and above artifact gold, Ultimate heirloom blue
    const QUALITY = /** @type {Record<string, string>} */ ({
        Standard: "#1eff00",
        Epic: "#a335ee",
        Legendary: "#ff8000",
        Mythic: "#e6cc80",
        Ultimate: "#00ccff",
        Transcendent: "#e6cc80",
        Exalted: "#e6cc80",
    })
    /** The card's tier for its ribbon: none for the default skin */
    const tierOf = (/** @type {any} */ s) => (s.id % 1000 === 0 ? null : (s.tier ?? "Standard"))

    const swatch = (/** @type {string[]} */ colors) =>
        colors.length > 1 ? `linear-gradient(135deg, ${colors[0]} 50%, ${colors[1]} 50%)` : colors[0] ?? "var(--surface-3)"
</script>

<div class="side">


    {#if loading}
        <div class="skins">
            {#each Array(6) as _}<div class="skeleton card-skel"></div>{/each}
        </div>
    {:else if error}
        <div class="empty inline">
            <div class="empty-icon"><Shirt size={16} /></div>
            <span class="muted small">Couldn't list {champion}'s skins: {error}. They're read from League's game files, so League must be installed (if it is and still isn't found, set its folder under Advanced below).</span>
        </div>
    {:else}
        <div class="skins" role="radiogroup" aria-label="{champion}'s skin">
            {#each cards as s (s.id)}
                {@const on = chosenCard === s.id}
                {@const chromas = chromasOf[s.id] ?? []}
                {@const q = tierOf(s) ? QUALITY[tierOf(s) ?? ""] ?? QUALITY.Standard : null}
                <div class="skin" class:on class:q={!!q} style={q ? `--q: ${q}` : undefined}>
                    <button class="art" class:open={opened === s.id} role="radio" aria-checked={on} title={s.name}
                            on:click={() => pickSkin(s.id)}
                            style="background-image: url({loadingUrl(champion, s.id % 1000)})">
                        {#if on}<span class="tick"><Check size={14} strokeWidth={2.5} aria-hidden="true" /></span>{/if}
                        {#if tierOf(s)}
                            {@const tier = tierOf(s)}
                            <span class="ribbon"
                                  title="{tier}{s.legacy ? ' · Legacy' : ''}"><span class="sr-only">{tier}{s.legacy ? ", Legacy" : ""}</span></span>
                        {/if}
                        {#if chromas.length}
                            <span class="has-chromas" title="{chromas.length} chromas">
                                <Palette size={12} aria-hidden="true" />{chromas.length}
                            </span>
                        {/if}
                    </button>
                    <span class="name truncate" title={s.name}>{s.name}</span>
                </div>
                {#if opened === s.id && (chromas.length || gearSkin(s.id)?.gears?.length)}
                    {@const gs = gearSkin(s.id)}
                    <div class="chromas">
                        {#if gs?.gears?.length}
                            <span class="eyebrow">Gear</span>
                            <div class="segmented gears" role="group" aria-label="{gs.name} gear">
                                {#each gs.gears as g, i}
                                    <button aria-pressed={gear === i}
                                            on:click={() => {
                                                if (chosenCard !== s.id) choose(s.id)
                                                dispatch("gear", i)
                                            }}>
                                        <Crosshair size={14} aria-hidden="true" />{gearLabel(g)}
                                    </button>
                                {/each}
                            </div>
                            <span class="field-help">Built into the skin before the game. The game's own gear choice comes from the server, which sees the default skin.</span>
                        {/if}
                        {#if chromas.length}
                        <span class="eyebrow">{s.name} chromas</span>
                        <div class="chroma-row">
                            <button class="chroma" class:on={chosen === s.id} role="radio" aria-checked={chosen === s.id}
                                    on:click={() => choose(s.id)}>
                                <span class="chroma-art base" style="background-image: url({loadingUrl(champion, s.id % 1000)})"></span>
                                <span class="chroma-name">Base</span>
                            </button>
                            {#each chromas as c (c.id)}
                                <button class="chroma" class:on={chosen === c.id} role="radio" aria-checked={chosen === c.id}
                                        title={c.name} on:click={() => choose(c.id)}>
                                    <span class="chroma-art" style="background-color: {c.colors[0] ?? 'var(--surface-3)'}; {c.image ? `background-image: url(${c.image})` : `background-image: ${swatch(c.colors)}`}">
                                        {#if chosen === c.id}<span class="tick"><Check size={12} strokeWidth={2.5} aria-hidden="true" /></span>{/if}
                                    </span>
                                    <span class="chroma-name truncate">{chromaLabel(c.name, s.name)}</span>
                                </button>
                            {/each}
                        </div>
                        {/if}
                    </div>
                {/if}
            {/each}
        </div>
        {#if !cards.length}
            <span class="muted small">No skin of {champion}'s matches "{query.trim()}".</span>
        {/if}
    {/if}
</div>

<style>
    .small {
        font-size: var(--fs-sm);
    }
    .side {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }
    .skins {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
        grid-auto-flow: row dense;
        gap: var(--sp-4) var(--sp-3);
    }
    .card-skel {
        aspect-ratio: 308 / 560;
        border-radius: var(--radius);
    }
    .skin {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }
    .art {
        position: relative;
        aspect-ratio: 308 / 560;
        width: 100%;
        padding: 0;
        border: 1px solid var(--border);
        border-radius: var(--radius);
        background: var(--surface) center top / cover no-repeat;
        overflow: hidden;
        cursor: pointer;
        transition: border-color var(--dur-fast) var(--ease), transform var(--dur-fast) var(--ease);
    }
    .art:hover {
        border-color: var(--border-strong);
    }
    .skin.on .art,
    .skin.q.on .art {
        border-color: var(--accent);
        box-shadow: 0 0 0 1px var(--accent);
    }
    .art:focus-visible,
    .chroma:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
    }
    .tick {
        position: absolute;
        top: var(--sp-2);
        right: var(--sp-2);
        display: grid;
        place-items: center;
        width: 22px;
        height: 22px;
        border-radius: var(--radius-full);
        background: var(--accent);
        color: var(--bg);
    }
    .name {
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }
    .skin.on .name {
        color: var(--text);
        font-weight: 600;
    }
    .has-chromas {
        position: absolute;
        left: var(--sp-2);
        bottom: var(--sp-2);
        display: inline-flex;
        align-items: center;
        gap: 3px;
        padding: 2px 6px;
        border-radius: var(--radius-full);
        background: color-mix(in srgb, var(--bg) 80%, transparent);
        color: var(--text);
        font-size: var(--fs-micro);
        font-weight: 600;
    }
    /* the skin's tier, as a WoW item's quality: a small band of its colour across the card's
       bottom-right corner, and its name faintly in it */
    .ribbon {
        position: absolute;
        right: -14px;
        bottom: 7px;
        width: 48px;
        height: 5px;
        transform: rotate(-45deg);
        background: var(--q);
        opacity: 0.9;
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.5);
    }
    .skin.q .name {
        color: color-mix(in srgb, var(--q) 40%, var(--text-muted));
    }
    .art.open {
        border-color: var(--accent);
    }
    /* the open skin's chromas take a whole row under it; later cards fill the gap */
    .chromas {
        grid-column: 1 / -1;
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        padding: var(--sp-3);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        background: var(--surface);
    }
    .gears {
        align-self: flex-start;
    }
    .gears button {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-1);
    }
    .chroma-row {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-3);
    }
    .chroma {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--sp-1);
        width: 76px;
        padding: 0;
        border: none;
        background: none;
        cursor: pointer;
        color: var(--text-muted);
    }
    .chroma-art {
        position: relative;
        width: 64px;
        height: 64px;
        border: 1px solid var(--border-strong);
        border-radius: var(--radius);
        background: center / cover no-repeat;
        transition: border-color var(--dur-fast) var(--ease);
    }
    .chroma-art.base {
        background-position: center top;
    }
    .chroma:hover .chroma-art {
        border-color: var(--text-muted);
    }
    .chroma.on .chroma-art {
        border-color: var(--accent);
        box-shadow: 0 0 0 1px var(--accent);
    }
    .chroma.on {
        color: var(--text);
        font-weight: 600;
    }
    .chroma .tick {
        top: 4px;
        right: 4px;
        width: 18px;
        height: 18px;
    }
    .chroma-name {
        max-width: 100%;
        font-size: var(--fs-sm);
    }
</style>
