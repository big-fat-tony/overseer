<script>
    import { onMount } from "svelte"
    import { goto } from "$app/navigation"
    import { dndzone } from "svelte-dnd-action"
    import { saveItemBuild, deleteItemBuild } from "$lib/commands.js"
    import { loadItemCatalog, itemIconUrl } from "$lib/items/catalog.js"
    import ChampionPicker from "$lib/components/ChampionPicker.svelte"
    import RolePicker from "$lib/components/RolePicker.svelte"
    import SpellPair from "$lib/components/items/SpellPair.svelte"
    import PageHead from "$lib/components/PageHead.svelte"
    import {
        Backpack, ArrowLeft, Plus, X, ChevronUp, ChevronDown, ChevronRight, Search, Save, Trash2,
        Info, CircleX, LoaderCircle,
    } from "@lucide/svelte"

    export let mode = "new"
    export let existingBuild = null

    let id = existingBuild?.id ?? null
    let name = existingBuild?.name ?? ""
    let selectedChampions = existingBuild?.champions ?? []
    let role = existingBuild?.role ?? null

    // dndzone needs a unique `id` per entry, and the same item may appear twice, so wrap each one.
    let nextKey = 0
    const key = () => `k${nextKey++}`
    const wrap = (itemId) => ({ id: key(), itemId })

    // Skill order: max order of Q/W/E plus optional picks for levels 1-3.
    const ABILITIES = ["Q", "W", "E"]
    let skillsOn = (existingBuild?.skill_order?.max?.length ?? 0) > 0
    let maxOrder = skillsOn ? [...existingBuild.skill_order.max] : [...ABILITIES]
    let startLevels = [0, 1, 2].map(i => existingBuild?.skill_order?.start?.[i] ?? "")

    // Picking an ability that is already in another slot swaps the two.
    function setMax(index, ability) {
        const next = [...maxOrder]
        const other = next.indexOf(ability)
        if (other !== -1) next[other] = next[index]
        next[index] = ability
        maxOrder = next
    }

    // Summoner spells: a default pair, swapped by the first rule whose champions are on the enemy team.
    let spellsOn = !!existingBuild?.summoner_spells
    let defaultSpells = existingBuild?.summoner_spells?.default ?? [21, 4]
    let spellRules = (existingBuild?.summoner_spells?.rules ?? []).map(r => ({ key: key(), minCount: 1, with: [], ...r }))

    function addRule() {
        spellRules = [...spellRules, { key: key(), spells: [1, 4], vs: [], minCount: 1, with: [], note: "" }]
    }

    function removeRule(ruleKey) {
        spellRules = spellRules.filter(r => r.key !== ruleKey)
    }

    function moveRule(index, delta) {
        const target = index + delta
        if (target < 0 || target >= spellRules.length) return
        const next = [...spellRules]
        ;[next[index], next[target]] = [next[target], next[index]]
        spellRules = next
    }

    $: skillTitle = `Skills: max ${maxOrder.join(" > ")}` +
        (startLevels.some(Boolean) ? ` · start ${startLevels.filter(Boolean).join(" ")}` : "")

    let blocks = (existingBuild?.blocks ?? [
        { title: "Core build (in order)", items: [] },
        { title: "Options to finish with", items: [] }
    ]).map(b => ({ key: key(), title: b.title, items: b.items.map(wrap) }))

    let activeKey = blocks[0]?.key ?? null

    let catalog = null
    let loadError = null
    let query = ""

    onMount(async () => {
        try {
            catalog = await loadItemCatalog()
        } catch (e) {
            loadError = String(e)
        }
    })

    $: results = catalog
        ? catalog.items.filter(i => i.name.toLowerCase().includes(query.trim().toLowerCase()))
        : []

    $: canSave =
        name.trim().length > 0 &&
        selectedChampions.length > 0 &&
        blocks.some(b => b.items.length > 0)

    // Take the catalog as an argument so the template re-renders once it has loaded.
    const itemName = (cat, itemId) => cat?.byId.get(itemId)?.name ?? `Item ${itemId}`
    const itemGold = (cat, itemId) => cat?.byId.get(itemId)?.gold

    function addItem(itemId) {
        if (!activeKey) addBlock()
        blocks = blocks.map(b => b.key === activeKey ? { ...b, items: [...b.items, wrap(itemId)] } : b)
    }

    function removeItem(blockKey, entryId) {
        blocks = blocks.map(b => b.key === blockKey ? { ...b, items: b.items.filter(i => i.id !== entryId) } : b)
    }

    function addBlock() {
        const block = { key: key(), title: "New group", items: [] }
        blocks = [...blocks, block]
        activeKey = block.key
    }

    function removeBlock(blockKey) {
        blocks = blocks.filter(b => b.key !== blockKey)
        if (activeKey === blockKey) activeKey = blocks[0]?.key ?? null
    }

    function moveBlock(index, delta) {
        const target = index + delta
        if (target < 0 || target >= blocks.length) return
        const next = [...blocks]
        ;[next[index], next[target]] = [next[target], next[index]]
        blocks = next
    }

    function onDrag(blockKey, e) {
        blocks = blocks.map(b => b.key === blockKey ? { ...b, items: e.detail.items } : b)
    }

    async function save() {
        await saveItemBuild({
            id: id ?? crypto.randomUUID(),
            name: name.trim(),
            champions: selectedChampions,
            role,
            blocks: blocks.map(b => ({ title: b.title.trim() || "Items", items: b.items.map(i => i.itemId) })),
            skill_order: skillsOn ? { max: maxOrder, start: startLevels.filter(Boolean) } : null,
            summoner_spells: spellsOn
                ? {
                    default: defaultSpells,
                    rules: spellRules
                        .filter(r => r.vs.length > 0 || r.with.length > 0)
                        .map(({ spells, vs, minCount, with: allies, note }) => ({
                            spells,
                            vs,
                            minCount: Math.max(1, Number(minCount) || 1),
                            with: allies,
                            note: note.trim(),
                        }))
                }
                : null
        })
        goto("/features/ItemSets")
    }

    async function remove() {
        await deleteItemBuild(id)
        goto("/features/ItemSets")
    }
</script>

<div class="page">
    <PageHead
            icon={Backpack}
            title={mode === "new" ? "New build" : name || "Edit build"}
            sub="Items, skill order and summoner spells for the champions you pick."
    >
        <a slot="actions" class="btn btn-ghost" href="/features/ItemSets">
            <ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />Back
        </a>
    </PageHead>

    <section class="section">
        <div class="section-head">
            <label class="check">
                <input type="checkbox" bind:checked={skillsOn} />
                <span class="eyebrow tick">Skill order</span>
            </label>
        </div>

        {#if skillsOn}
            <div class="skill-rows">
                <div class="skill-row">
                    <span class="label">Max</span>
                    {#each maxOrder as ability, i}
                        {#if i > 0}<ChevronRight size={14} strokeWidth={2} aria-label="then" class="sep" />{/if}
                        <select class="input pick" value={ability} on:change={(e) => setMax(i, e.currentTarget.value)}>
                            {#each ABILITIES as a}<option value={a}>{a}</option>{/each}
                        </select>
                    {/each}
                </div>

                <div class="skill-row">
                    <span class="label">Levels 1–3</span>
                    {#each startLevels as _, i}
                        <select class="input pick" bind:value={startLevels[i]} title={`Level ${i + 1}`}>
                            <option value="">–</option>
                            {#each ABILITIES as a}<option value={a}>{a}</option>{/each}
                        </select>
                    {/each}
                </div>
            </div>

            <p class="hint">
                <Info size={14} strokeWidth={2} aria-hidden="true" />
                <span>Shown in the shop as: <strong>{skillTitle}</strong> (on a free Stealth Ward, since the client hides empty groups).</span>
            </p>
        {/if}
    </section>

    <section class="section spells">
        <div class="section-head">
            <label class="check">
                <input type="checkbox" bind:checked={spellsOn} />
                <span class="eyebrow tick">Summoner spells</span>
            </label>
        </div>

        {#if spellsOn}
            <div class="skill-row">
                <span class="label">Default</span>
                <SpellPair bind:value={defaultSpells} version={catalog?.version} />
            </div>

            {#each spellRules as rule, index (rule.key)}
                <div class="card compact rule">
                    <header>
                        <span class="label">Instead take</span>
                        <SpellPair bind:value={rule.spells} version={catalog?.version} />
                        <input class="title" bind:value={rule.note} placeholder="Note, e.g. vs high CC" />
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Check this rule earlier" aria-label="Check this rule earlier"
                                disabled={index === 0} on:click={() => moveRule(index, -1)}><ChevronUp size={14} strokeWidth={2} aria-hidden="true" /></button>
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Check this rule later" aria-label="Check this rule later"
                                disabled={index === spellRules.length - 1} on:click={() => moveRule(index, 1)}><ChevronDown size={14} strokeWidth={2} aria-hidden="true" /></button>
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Remove rule" aria-label="Remove rule"
                                on:click={() => removeRule(rule.key)}><X size={14} strokeWidth={2} aria-hidden="true" /></button>
                    </header>
                    <span class="label">
                        when the enemy team has at least
                        <input class="input input-sm count" type="number" min="1" max="5" bind:value={rule.minCount} aria-label="How many" />
                        of:
                    </span>
                    <ChampionPicker bind:selectedChampions={rule.vs} placeholder="Add enemies... (empty: any team)" />
                    <span class="label">and our team has any of (empty: no condition):</span>
                    <ChampionPicker bind:selectedChampions={rule.with} placeholder="Add allies, e.g. Braum for Ghost..." />
                </div>
            {/each}

            <button type="button" class="btn btn-sm add" on:click={addRule}>
                <Plus size={14} strokeWidth={2} aria-hidden="true" />Add rule
            </button>

            <p class="hint">
                <Info size={14} strokeWidth={2} aria-hidden="true" />
                <span>
                    Set in champ select and changed as champions lock in. Rules are checked top to bottom; the first match wins.
                    Use a count for team-wide threats: Cleanse against 2+ hard CC, Exhaust against 2+ divers.
                    The spell already on your D or F key stays there, and a change you make by hand isn't undone.
                </span>
            </p>
        {/if}
    </section>

    <section class="section">
        <div class="section-head"><h3>Item groups</h3></div>

        <div class="blocks">
            {#each blocks as block, index (block.key)}
                <div
                        class="card compact block"
                        class:active={block.key === activeKey}
                        on:click={() => (activeKey = block.key)}
                        on:keydown={(e) => e.key === "Enter" && (activeKey = block.key)}
                        role="button"
                        tabindex="0"
                >
                    <header>
                        <input class="title" bind:value={block.title} placeholder="Group name" on:click|stopPropagation />
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Move up" aria-label="Move up"
                                disabled={index === 0} on:click|stopPropagation={() => moveBlock(index, -1)}><ChevronUp size={14} strokeWidth={2} aria-hidden="true" /></button>
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Move down" aria-label="Move down"
                                disabled={index === blocks.length - 1} on:click|stopPropagation={() => moveBlock(index, 1)}><ChevronDown size={14} strokeWidth={2} aria-hidden="true" /></button>
                        <button type="button" class="btn btn-ghost btn-icon btn-sm" title="Remove group" aria-label="Remove group"
                                on:click|stopPropagation={() => removeBlock(block.key)}><X size={14} strokeWidth={2} aria-hidden="true" /></button>
                    </header>

                    <div
                            class="items"
                            use:dndzone={{ items: block.items, type: "items", flipDurationMs: 150 }}
                            on:consider={(e) => onDrag(block.key, e)}
                            on:finalize={(e) => onDrag(block.key, e)}
                    >
                        {#each block.items as entry (entry.id)}
                            <figure class="item" title={itemName(catalog, entry.itemId)}>
                                <button
                                        type="button"
                                        class="remove"
                                        title="Remove"
                                        aria-label={`Remove ${itemName(catalog, entry.itemId)}`}
                                        on:click|stopPropagation={() => removeItem(block.key, entry.id)}
                                ><X size={12} strokeWidth={2.25} aria-hidden="true" /></button>
                                {#if catalog}
                                    <img src={itemIconUrl(catalog.version, entry.itemId)} alt={itemName(catalog, entry.itemId)} />
                                {/if}
                                <figcaption>{itemGold(catalog, entry.itemId) ?? ""}</figcaption>
                            </figure>
                        {/each}
                    </div>

                    {#if block.items.length === 0}
                        <p class="field-help">{block.key === activeKey ? "Pick items below to add them here." : "Empty: click to select, then pick items."}</p>
                    {/if}
                </div>
            {/each}
        </div>

        <button type="button" class="btn btn-sm add" on:click={addBlock}>
            <Plus size={14} strokeWidth={2} aria-hidden="true" />Add group
        </button>
    </section>

    <section class="section picker">
        <div class="section-head"><h3>Add items</h3></div>
        {#if loadError}
            <div class="notice error" role="alert">
                <CircleX size={16} strokeWidth={1.75} aria-hidden="true" />
                <span>Could not load the item list: {loadError}</span>
            </div>
        {:else if !catalog}
            <p class="loading muted"><LoaderCircle size={16} strokeWidth={1.75} class="spin" aria-hidden="true" />Loading items…</p>
        {:else}
            <div class="input-wrap search">
                <Search size={16} strokeWidth={1.75} aria-hidden="true" />
                <input class="input" type="search" placeholder="Search items" bind:value={query} />
            </div>
            <div class="results inset">
                {#each results as item (item.id)}
                    <button type="button" class="result" title={`${item.name} (${item.gold}g)`} on:click={() => addItem(item.id)}>
                        <img src={itemIconUrl(catalog.version, item.id)} alt={item.name} loading="lazy" />
                    </button>
                {/each}
            </div>
            <p class="hint">
                <Info size={14} strokeWidth={2} aria-hidden="true" />
                <span>Patch {catalog.version}. Items are added to the highlighted group. Drag items to reorder or move them between groups.</span>
            </p>
        {/if}
    </section>

    <section class="section save-panel">
        <div class="section-head"><h3>{mode === "new" ? "Save Item Build" : "Edit Item Build"}</h3></div>

        <div class="field">
            <label for="item-build-name">Name</label>
            <input id="item-build-name" class="input" type="text" placeholder="Build name" bind:value={name} />
        </div>

        <div class="field">
            <span class="field-label">Champions</span>
            <ChampionPicker bind:selectedChampions={selectedChampions} />
        </div>

        <div class="field">
            <span class="field-label">Role</span>
            <RolePicker bind:role={role} allowAny />
        </div>

        <div class="cluster">
            <button class="btn btn-primary" on:click={save} disabled={!canSave}>
                <Save size={16} strokeWidth={1.75} aria-hidden="true" />{mode === "new" ? "Save" : "Save Changes"}
            </button>

            {#if mode === "edit"}
                <button class="btn btn-danger" on:click={remove}>
                    <Trash2 size={16} strokeWidth={1.75} aria-hidden="true" />Delete
                </button>
            {/if}
        </div>
    </section>
</div>

<style>
    .section-head .check .eyebrow {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
    }

    .skill-rows {
        display: grid;
        gap: var(--sp-2);
    }

    .skill-row {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        flex-wrap: wrap;
    }

    .label {
        color: var(--text-muted);
        font-size: var(--fs-sm);
        font-weight: 600;
    }

    .skill-row > .label {
        width: 104px;
    }

    .pick {
        width: 64px;
    }

    .skill-row :global(.sep) {
        color: var(--text-muted);
    }

    .rule {
        gap: var(--sp-2);
        max-width: 860px;
    }

    .rule .count {
        display: inline-block;
        width: 56px;
        margin: 0 var(--sp-1);
    }

    .blocks {
        display: grid;
        gap: var(--sp-3);
    }

    .block {
        cursor: pointer;
        transition: border-color var(--dur-fast) var(--ease);
    }

    .block:hover {
        border-color: var(--border-strong);
    }

    .block.active {
        border-color: var(--accent-line);
        box-shadow: inset 3px 0 0 var(--accent);
    }

    .block:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
    }

    header {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-1) var(--sp-2);
        align-items: center;
    }

    .title {
        flex: 1;
        min-width: 160px;
        height: var(--h-sm);
        background: transparent;
        border: 1px solid transparent;
        border-radius: var(--radius-sm);
        color: var(--text);
        font-weight: 600;
        padding: 0 var(--sp-2);
    }

    .title:hover {
        border-color: var(--border-strong);
    }

    .title:focus-visible {
        background: var(--surface-2);
    }

    .items {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-3);
        min-height: 56px;
    }

    .item {
        margin: 0;
        position: relative;
        display: grid;
        justify-items: center;
        gap: 2px;
        cursor: grab;
    }

    .item img {
        width: 44px;
        height: 44px;
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
    }

    figcaption {
        font-size: var(--fs-micro);
        color: var(--text-muted);
        font-variant-numeric: tabular-nums;
    }

    .item .remove {
        position: absolute;
        top: -6px;
        right: -6px;
        width: 18px;
        height: 18px;
        padding: 0;
        border-radius: var(--radius-sm);
        border: 1px solid var(--border-strong);
        background: var(--surface-3);
        color: var(--text-muted);
        display: none;
        place-items: center;
    }

    .item .remove:hover {
        background: var(--danger-fill);
        border-color: var(--danger-fill);
        color: var(--text);
    }

    .item:hover .remove,
    .item .remove:focus-visible {
        display: grid;
    }

    .field-help {
        margin: 0;
    }

    .hint {
        margin: 0;
    }

    .add {
        align-self: flex-start;
    }

    .loading {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        margin: 0;
    }

    .search {
        max-width: 360px;
    }

    .results {
        display: grid;
        grid-template-columns: repeat(auto-fill, 44px);
        gap: 6px;
        max-height: 240px;
        overflow-y: auto;
    }

    .result {
        padding: 0;
        border: 1px solid var(--border);
        border-radius: var(--radius-sm);
        background: transparent;
        width: 44px;
        height: 44px;
        overflow: hidden;
    }

    .result:hover {
        border-color: var(--accent);
        background: transparent;
    }

    .result img {
        width: 100%;
        height: 100%;
        display: block;
    }

    .save-panel {
        max-width: 720px;
        gap: var(--sp-4);
    }
</style>
