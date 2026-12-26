<script>
    // The skin that goes in for this player's champion this game, on the Champion select page:
    // the one chosen on the Skins page, or one picked here for this game only. The League client
    // still shows its own skins; this is what the game will show.
    import { onDestroy } from "svelte"
    import { wadSwapGameSkin, wadSwapSetGameSkin, wadSwapSkins } from "$lib/commands.js"
    import { loadingUrl } from "$lib/championArt.js"
    import SkinPicker from "$lib/components/pool/SkinPicker.svelte"
    import { Shirt, RotateCcw, ChevronDown, ChevronUp } from "@lucide/svelte"

    /** @type {any} the `champ-select` board */
    export let board = null
    /** @type {Map<number, string>} champion id -> name */
    export let champions = new Map()

    $: mine = (board?.myTeam ?? []).find((/** @type {any} */ p) => p.cellId === board?.localPlayerCellId)
    // through the game too, to see what went in; it can only be changed in champ select
    $: championId = board?.active || board?.lockedIn ? Number(mine?.championId ?? 0) : 0
    $: champion = champions.get(championId) ?? ""

    /** @type {{ skinId: number, gear: number, overridden: boolean } | null} */
    let current = null
    /** @type {{ id: number, name: string, chromaOf: number | null, gears: string[] }[]} */
    let skins = []
    let namedFor = 0
    let picking = false
    let error = ""

    async function refresh(/** @type {number} */ id) {
        if (!id) return (current = null)
        try {
            current = await wadSwapGameSkin(id)
        } catch (e) {
            error = String(e)
        }
        if (id !== namedFor) {
            namedFor = id
            picking = false
            try {
                skins = await wadSwapSkins(id)
            } catch {
                skins = []
            }
        }
    }
    $: refresh(championId)
    // the Skins page may change the usual skin meanwhile
    const timer = setInterval(() => championId && refresh(championId), 3000)
    onDestroy(() => clearInterval(timer))

    async function set(/** @type {number | null} */ skinId, /** @type {number} */ gear) {
        error = ""
        try {
            await wadSwapSetGameSkin(championId, skinId, gear)
            await refresh(championId)
        } catch (e) {
            error = String(e)
        }
    }

    $: skin = skins.find((s) => s.id === current?.skinId)
    $: base = skin?.chromaOf ?? current?.skinId ?? 0
    $: gears = skin?.gears ?? []
    $: label = !current || current.skinId % 1000 === 0 ? "Default" : (skin?.name ?? `Skin ${current.skinId % 1000}`)
    $: gearName = gears.length ? (gears[current?.gear ?? 0] ?? gears[0]).replace(/([A-Za-z])(\d)/, "$1 $2") : ""
</script>

{#if championId && champion}
    <section class="game-skin" aria-label="Your skin this game">
        <div class="row">
            <img class="art" src={loadingUrl(champion, base % 1000)} alt="" />
            <div class="main">
                <span class="eyebrow">Skin this game</span>
                <span class="title truncate">{label}</span>
                <span class="meta">
                    {#if gearName}{gearName} · {/if}{current?.overridden ? "For this game only" : "Your Skins page choice"}
                </span>
            </div>
            {#if board?.active}
            <div class="actions">
                {#if current?.overridden}
                    <button class="btn btn-sm" on:click={() => set(null, 0)} title="Back to your Skins page choice">
                        <RotateCcw size={14} aria-hidden="true" />Usual
                    </button>
                {/if}
                <button class="btn btn-sm" aria-expanded={picking} on:click={() => (picking = !picking)}>
                    {#if picking}<ChevronUp size={14} aria-hidden="true" />{:else}<ChevronDown size={14} aria-hidden="true" />{/if}Change
                </button>
            </div>
            {/if}
        </div>
        {#if error}<span class="field-help warn">{error}</span>{/if}
        {#if picking && board?.active}
            <div class="picker">
                <SkinPicker {champion} {championId} chosen={current?.skinId ?? championId * 1000} gear={current?.gear ?? 0}
                            on:choose={(e) => set(e.detail, 0)}
                            on:gear={(e) => set(current?.skinId ?? championId * 1000, e.detail)} />
            </div>
        {/if}
        <span class="field-help"><Shirt size={12} aria-hidden="true" /> The client shows its own skins; the game shows this one.</span>
    </section>
{/if}

<style>
    .game-skin {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        padding: var(--sp-3);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        background: var(--surface);
        min-width: 0;
    }
    .row {
        display: flex;
        align-items: center;
        gap: var(--sp-3);
        min-width: 0;
    }
    .art {
        width: 44px;
        aspect-ratio: 308 / 560;
        object-fit: cover;
        object-position: center top;
        border-radius: var(--radius-sm, 4px);
        border: 1px solid var(--border);
    }
    .main {
        display: flex;
        flex-direction: column;
        min-width: 0;
        flex: 1;
    }
    .title {
        font-weight: 600;
    }
    .meta {
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }
    .actions {
        display: flex;
        gap: var(--sp-2);
    }
    .actions .btn {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-1);
    }
    .picker {
        max-height: 420px;
        overflow-y: auto;
        padding-top: var(--sp-2);
        border-top: 1px solid var(--border);
    }
    .field-help {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-1);
    }
    .warn {
        color: var(--warn);
    }
</style>
