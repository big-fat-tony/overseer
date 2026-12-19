<script>
    // The skin chosen for a champion, read-only: its art and name, and a link to change it on
    // the Skins page. Dispatches `skin` with the skin whose art to show (a chroma shows its
    // skin's), for the page's hero.
    import { createEventDispatcher } from "svelte"
    import { wadSwapSkins } from "$lib/commands.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { loadingUrl, championKey } from "$lib/championArt.js"
    import { ArrowRight } from "@lucide/svelte"

    export let champion = ""
    export let championId = 0

    const dispatch = createEventDispatcher()
    const { settings, loaded } = useFeatureSettings("WadSwap")

    /** @type {{ id: number, name: string, chromaOf: number | null }[]} */
    let skins = []
    let askedFor = 0

    $: chosen = Number(($settings.skinChoices || {})[championId] ?? championId * 1000)
    $: isDefault = chosen % 1000 === 0
    // names only when a skin is chosen; the default needs none
    $: if ($loaded && !isDefault && championId !== askedFor) names(championId)

    async function names(/** @type {number} */ id) {
        askedFor = id
        try {
            skins = await wadSwapSkins(id)
        } catch {
            skins = []
        }
    }

    $: skin = skins.find((s) => s.id === chosen)
    $: base = skin?.chromaOf ?? chosen
    // a chroma's name already carries its skin's: "Cosmic Queen Ashe (Obsidian)"
    $: label = isDefault ? "Default" : (skin?.name ?? `Skin ${chosen % 1000}`)
    $: dispatch("skin", base)
</script>

<div class="side">
    <span class="eyebrow">Skin</span>
    <a class="list-row skin" href="/features/WadSwap?champion={championKey(champion)}">
        <img class="art" src={loadingUrl(champion, base % 1000)} alt="" loading="lazy" />
        <div class="row-main">
            <span class="row-title truncate">{label}</span>
            <span class="row-meta">Change on the Skins page</span>
        </div>
        <ArrowRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
    </a>
</div>

<style>
    .side {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }
    .skin {
        color: inherit;
        text-decoration: none;
    }
    .art {
        width: 36px;
        aspect-ratio: 308 / 560;
        object-fit: cover;
        object-position: top;
        border-radius: var(--radius-sm);
    }
    .skin :global(.go) {
        color: var(--text-muted);
    }
</style>
