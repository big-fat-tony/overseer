<script>
    // The skin to wear on one champion: its skins as loading-screen cards, chromas as swatches
    // under their skin. The choice is WAD Swap's: built from the game's own files when the
    // champion is locked in champion select.
    import { createEventDispatcher } from "svelte"
    import { wadSwapSkins, enableFeature } from "$lib/commands.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { features } from "$lib/stores/features.js"
    import { loadingUrl } from "$lib/championArt.js"
    import { Shirt, Info, Check } from "@lucide/svelte"

    /** The champion's name ("Miss Fortune") and id (21) */
    export let champion = ""
    export let championId = 0

    const dispatch = createEventDispatcher()
    const { settings, loaded, saveSetting } = useFeatureSettings("WadSwap")

    /** @type {{ id: number, name: string, chromaOf: number | null, colors: string[] }[]} */
    let skins = []
    let error = ""
    let loading = false
    let shownFor = 0

    $: if (championId && championId !== shownFor) load(championId)

    async function load(/** @type {number} */ id) {
        shownFor = id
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

    $: enabled = !!$features.find((f) => f.id === "WadSwap")?.enabled
    $: choices = $settings.skinChoices || {}
    /** The chosen skin id; championId * 1000 (skin 0) is the default */
    $: chosen = Number(choices[championId] ?? championId * 1000)

    // skins with their chromas under them; the default skin first
    $: bases = skins.filter((s) => s.chromaOf == null)
    $: chromasOf = skins.reduce((/** @type {Record<number, any[]>} */ m, s) => {
        if (s.chromaOf != null) (m[s.chromaOf] ||= []).push(s)
        return m
    }, {})
    $: cards = [
        { id: championId * 1000, name: "Default", chromaOf: null, colors: [] },
        ...bases.filter((s) => s.id % 1000 !== 0),
    ]
    /** The card the chosen skin is on: the skin itself, or the skin a chosen chroma recolours */
    $: chosenCard = skins.find((s) => s.id === chosen)?.chromaOf ?? chosen
    // the page shows the chosen skin's splash (a chroma has none of its own: its skin's)
    $: dispatch("chosen", chosenCard)

    function choose(/** @type {number} */ id) {
        const next = { ...choices }
        if (id % 1000 === 0) delete next[championId]
        else next[championId] = id
        saveSetting("skinChoices", next)
    }

    async function turnOn() {
        await enableFeature("WadSwap")
        await features.refresh()
    }

    const swatch = (/** @type {string[]} */ colors) =>
        colors.length > 1 ? `linear-gradient(135deg, ${colors[0]} 50%, ${colors[1]} 50%)` : colors[0] ?? "var(--surface-3)"
</script>

<div class="side">
    <span class="eyebrow">Skin</span>

    {#if $loaded && !enabled}
        <div class="notice warn">
            <Info size={16} strokeWidth={1.75} aria-hidden="true" />
            <span class="notice-text">Skins are off, so the skin you choose isn't put in.</span>
            <button class="btn btn-sm" on:click={turnOn}>Turn on</button>
        </div>
    {/if}

    {#if loading}
        <div class="skins">
            {#each Array(6) as _}<div class="skeleton card-skel"></div>{/each}
        </div>
    {:else if error}
        <div class="empty inline">
            <div class="empty-icon"><Shirt size={16} /></div>
            <span class="muted small">Couldn't list {champion}'s skins: {error}. They're read from League's game files, so League must be installed (if it is and still isn't found, set its folder under Advanced on the <a href="/features/WadSwap">Skins</a> page).</span>
        </div>
    {:else}
        <div class="skins" role="radiogroup" aria-label="{champion}'s skin">
            {#each cards as s (s.id)}
                {@const on = chosenCard === s.id}
                <div class="skin" class:on>
                    <button class="art" role="radio" aria-checked={on} title={s.name} on:click={() => choose(s.id)}
                            style="background-image: url({loadingUrl(champion, s.id % 1000)})">
                        {#if on}<span class="tick"><Check size={14} strokeWidth={2.5} aria-hidden="true" /></span>{/if}
                    </button>
                    <span class="name truncate" title={s.name}>{s.name}</span>
                    {#if chromasOf[s.id]?.length}
                        <div class="chromas" aria-label="{s.name} chromas">
                            {#each chromasOf[s.id] as c (c.id)}
                                <button class="chroma" class:on={chosen === c.id} role="radio" aria-checked={chosen === c.id}
                                        title={c.name} aria-label={c.name} style="background: {swatch(c.colors)}"
                                        on:click={() => choose(chosen === c.id ? s.id : c.id)}></button>
                            {/each}
                        </div>
                    {/if}
                </div>
            {/each}
        </div>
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
        cursor: pointer;
        transition: border-color var(--dur-fast) var(--ease), transform var(--dur-fast) var(--ease);
    }
    .art:hover {
        border-color: var(--border-strong);
    }
    .skin.on .art {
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
    .chromas {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
    }
    .chroma {
        width: 18px;
        height: 18px;
        padding: 0;
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-full);
        cursor: pointer;
    }
    .chroma.on {
        box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--accent);
    }
</style>
