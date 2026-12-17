<script>
    import { onMount } from "svelte"
    import { goto } from "$app/navigation"
    import { dndzone } from "svelte-dnd-action"
    import { saveItemBuild, deleteItemBuild } from "$lib/commands.js"
    import { loadItemCatalog, itemIconUrl } from "$lib/items/catalog.js"
    import ChampionPicker from "$lib/components/ChampionPicker.svelte"
    import RolePicker from "$lib/components/RolePicker.svelte"
    import SpellPair from "$lib/components/items/SpellPair.svelte"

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

<main class="item-build">
    <section class="skills">
        <label class="toggle">
            <input type="checkbox" bind:checked={skillsOn} />
            <span>Skill order</span>
        </label>

        {#if skillsOn}
            <div class="skill-rows">
                <div class="skill-row">
                    <span class="label">Max</span>
                    {#each maxOrder as ability, i}
                        {#if i > 0}<span class="sep">&gt;</span>{/if}
                        <select value={ability} on:change={(e) => setMax(i, e.currentTarget.value)}>
                            {#each ABILITIES as a}<option value={a}>{a}</option>{/each}
                        </select>
                    {/each}
                </div>

                <div class="skill-row">
                    <span class="label">Levels 1–3</span>
                    {#each startLevels as _, i}
                        <select bind:value={startLevels[i]} title={`Level ${i + 1}`}>
                            <option value="">–</option>
                            {#each ABILITIES as a}<option value={a}>{a}</option>{/each}
                        </select>
                    {/each}
                </div>
            </div>

            <p class="hint">Shown in the shop as: <strong>{skillTitle}</strong> (on a free Stealth Ward, since the client hides empty groups).</p>
        {/if}
    </section>

    <section class="skills spells">
        <label class="toggle">
            <input type="checkbox" bind:checked={spellsOn} />
            <span>Summoner spells</span>
        </label>

        {#if spellsOn}
            <div class="skill-row">
                <span class="label">Default</span>
                <SpellPair bind:value={defaultSpells} version={catalog?.version} />
            </div>

            {#each spellRules as rule, index (rule.key)}
                <div class="rule">
                    <header>
                        <span class="label">Instead take</span>
                        <SpellPair bind:value={rule.spells} version={catalog?.version} />
                        <input class="title" bind:value={rule.note} placeholder="Note, e.g. vs high CC" />
                        <button type="button" title="Check this rule earlier" disabled={index === 0} on:click={() => moveRule(index, -1)}>▲</button>
                        <button type="button" title="Check this rule later" disabled={index === spellRules.length - 1} on:click={() => moveRule(index, 1)}>▼</button>
                        <button type="button" title="Remove rule" on:click={() => removeRule(rule.key)}>✕</button>
                    </header>
                    <span class="label">
                        when the enemy team has at least
                        <input class="count" type="number" min="1" max="5" bind:value={rule.minCount} aria-label="How many" />
                        of:
                    </span>
                    <ChampionPicker bind:selectedChampions={rule.vs} placeholder="Add enemies... (empty: any team)" />
                    <span class="label">and our team has any of (empty: no condition):</span>
                    <ChampionPicker bind:selectedChampions={rule.with} placeholder="Add allies, e.g. Braum for Ghost..." />
                </div>
            {/each}

            <button type="button" class="add-block" on:click={addRule}>+ Add rule</button>

            <p class="hint">
                Set in champ select and changed as champions lock in. Rules are checked top to bottom; the first match wins.
                Use a count for team-wide threats: Cleanse against 2+ hard CC, Exhaust against 2+ divers.
                The spell already on your D or F key stays there, and a change you make by hand isn't undone.
            </p>
        {/if}
    </section>

    <section class="blocks">
        {#each blocks as block, index (block.key)}
            <div
                    class="block"
                    class:active={block.key === activeKey}
                    on:click={() => (activeKey = block.key)}
                    on:keydown={(e) => e.key === "Enter" && (activeKey = block.key)}
                    role="button"
                    tabindex="0"
            >
                <header>
                    <input class="title" bind:value={block.title} placeholder="Group name" on:click|stopPropagation />
                    <button type="button" title="Move up" disabled={index === 0} on:click|stopPropagation={() => moveBlock(index, -1)}>▲</button>
                    <button type="button" title="Move down" disabled={index === blocks.length - 1} on:click|stopPropagation={() => moveBlock(index, 1)}>▼</button>
                    <button type="button" title="Remove group" on:click|stopPropagation={() => removeBlock(block.key)}>✕</button>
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
                                    on:click|stopPropagation={() => removeItem(block.key, entry.id)}
                            >✕</button>
                            {#if catalog}
                                <img src={itemIconUrl(catalog.version, entry.itemId)} alt={itemName(catalog, entry.itemId)} />
                            {/if}
                            <figcaption>{itemGold(catalog, entry.itemId) ?? ""}</figcaption>
                        </figure>
                    {/each}
                </div>

                {#if block.items.length === 0}
                    <p class="hint">{block.key === activeKey ? "Pick items below to add them here." : "Empty: click to select, then pick items."}</p>
                {/if}
            </div>
        {/each}

        <button type="button" class="add-block" on:click={addBlock}>+ Add group</button>
    </section>

    <section class="picker">
        <h2>Add items</h2>
        {#if loadError}
            <p class="error">Could not load the item list: {loadError}</p>
        {:else if !catalog}
            <p class="hint">Loading items…</p>
        {:else}
            <input class="search" type="search" placeholder="Search items" bind:value={query} />
            <div class="results">
                {#each results as item (item.id)}
                    <button type="button" class="result" title={`${item.name} (${item.gold}g)`} on:click={() => addItem(item.id)}>
                        <img src={itemIconUrl(catalog.version, item.id)} alt={item.name} loading="lazy" />
                    </button>
                {/each}
            </div>
            <p class="hint">Patch {catalog.version}. Items are added to the highlighted group. Drag items to reorder or move them between groups.</p>
        {/if}
    </section>

    <section class="save-panel">
        <h2>{mode === "new" ? "Save Item Build" : "Edit Item Build"}</h2>

        <input class="build-name" type="text" placeholder="Build name" bind:value={name} />

        <ChampionPicker bind:selectedChampions={selectedChampions} />

        <RolePicker bind:role={role} allowAny />

        <button class="save-button" on:click={save} disabled={!canSave}>
            {mode === "new" ? "Save" : "Save Changes"}
        </button>

        {#if mode === "edit"}
            <button class="delete-button" on:click={remove}>Delete</button>
        {/if}
    </section>
</main>

<style>
    .item-build {
        padding: 2rem;
        display: grid;
        gap: 2rem;
    }

    .blocks {
        display: grid;
        gap: 1rem;
    }

    .skills {
        display: grid;
        gap: 0.8rem;
        padding: 1rem;
        background: rgba(255, 255, 255, 0.03);
        border: 1px solid var(--border);
        border-radius: var(--radius);
    }

    .toggle {
        display: flex;
        align-items: center;
        gap: 0.5rem;
        font-weight: 600;
        cursor: pointer;
    }

    .skill-rows {
        display: grid;
        gap: 0.6rem;
    }

    .skill-row {
        display: flex;
        align-items: center;
        gap: 0.5rem;
    }

    .skill-row .label {
        width: 6.5rem;
        color: var(--text-muted);
        font-size: 0.9rem;
    }

    .skill-row select {
        padding: 6px 10px;
        border-radius: 6px;
        border: 1px solid var(--border-strong);
        background: var(--surface);
        color: var(--text);
        font-weight: 600;
    }

    .sep {
        color: var(--text-muted);
    }

    .rule {
        display: grid;
        gap: 0.5rem;
        padding: 0.8rem;
        border: 1px solid var(--border);
        border-radius: var(--radius);
    }

    .rule header {
        flex-wrap: wrap;
        margin-bottom: 0;
    }

    .rule .count {
        width: 3.2em;
        margin: 0 0.3em;
        padding: 2px 4px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
    }

    .rule .label,
    .spells .label {
        color: var(--text-muted);
        font-size: 0.9rem;
    }

    .block {
        background: rgba(255, 255, 255, 0.03);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        padding: 0.8rem 1rem 1rem;
        cursor: pointer;
    }

    .block.active {
        border-color: var(--accent);
        box-shadow: 0 0 0 1px var(--accent) inset;
    }

    header {
        display: flex;
        gap: 0.4rem;
        align-items: center;
        margin-bottom: 0.8rem;
    }

    header button {
        background: none;
        border: none;
        color: var(--text-muted);
        cursor: pointer;
        padding: 4px 6px;
    }

    header button:disabled {
        opacity: 0.3;
        cursor: default;
    }

    .title {
        flex: 1;
        background: transparent;
        border: 1px solid transparent;
        border-radius: 6px;
        color: var(--text);
        font-weight: 600;
        padding: 4px 6px;
    }

    .title:hover,
    .title:focus {
        border-color: var(--border-strong);
        outline: none;
    }

    .items {
        display: flex;
        flex-wrap: wrap;
        gap: 0.8rem;
        min-height: 56px;
    }

    .item {
        margin: 0;
        position: relative;
        display: grid;
        justify-items: center;
        gap: 2px;
    }

    .item img {
        width: 44px;
        height: 44px;
        border: 1px solid var(--border-strong);
        border-radius: 4px;
    }

    figcaption {
        font-size: 0.75rem;
        color: var(--text-muted);
    }

    .item .remove {
        position: absolute;
        top: -6px;
        right: -6px;
        width: 18px;
        height: 18px;
        border-radius: 50%;
        border: none;
        background: #2a0f12;
        color: #ff6b6b;
        font-size: 10px;
        cursor: pointer;
        display: none;
    }

    .item:hover .remove {
        display: block;
    }

    .hint {
        color: var(--text-muted);
        font-size: 0.85rem;
        margin: 0.4rem 0 0;
    }

    .error {
        color: #ff6b6b;
    }

    .add-block {
        justify-self: start;
        padding: 8px 14px;
        border-radius: 8px;
        border: 1px dashed var(--border-strong);
        background: none;
        color: var(--text-muted);
        cursor: pointer;
    }

    .picker {
        display: grid;
        gap: 0.8rem;
    }

    .picker h2,
    .save-panel h2 {
        margin: 0;
    }

    .search,
    .build-name {
        padding: 12px 14px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--surface);
        color: var(--text);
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
        border-radius: 4px;
        background: none;
        cursor: pointer;
        width: 44px;
        height: 44px;
    }

    .result:hover {
        border-color: var(--accent);
    }

    .result img {
        width: 100%;
        height: 100%;
        display: block;
    }

    .save-panel {
        display: grid;
        gap: 1.2rem;
        padding: 1.4rem;
        background: rgba(255, 255, 255, 0.03);
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 12px;
    }

    .save-button {
        padding: 12px;
        border-radius: var(--radius);
        border: none;
        background: var(--accent);
        color: var(--surface);
        cursor: pointer;
        font-weight: bold;
    }

    .save-button:disabled {
        opacity: 0.4;
        cursor: default;
    }

    .delete-button {
        padding: 12px;
        border-radius: var(--radius);
        border: 1px solid rgba(255, 0, 0, 0.4);
        background: rgba(255, 0, 0, 0.1);
        color: #ff6b6b;
        cursor: pointer;
        font-weight: bold;
    }
</style>
