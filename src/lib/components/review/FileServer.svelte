<script>
    // The user's own server for the viewer's files. Nothing at all while the decoder can use none.
    import { onDestroy, onMount } from "svelte"
    import { viewerFileServer, viewerSetFileServer } from "$lib/commands.js"
    import { addressFits, canSave, missingLine, serverLine, toSave } from "$lib/review/fileServer.js"
    import { Save } from "@lucide/svelte"

    /** @type {import("$lib/review/fileServer.js").FileServer} */
    let server = null
    let address = ""
    let password = ""
    let trouble = ""
    let busy = false
    // (another decoder may come while this page is open, and that one may know a server)
    const AGAIN = 5000, LATER = 30000
    /** @type {ReturnType<typeof setTimeout> | undefined} */
    let timer
    let gone = false
    let filled = false

    async function ask() {
        clearTimeout(timer)
        server = await viewerFileServer().catch(() => null)
        if (server && !filled) {
            address = server.address || server.known || ""
            filled = true
        }
        if (gone) return
        if (!server) timer = setTimeout(ask, LATER)
        else if (serverLine(server.state).busy) timer = setTimeout(ask, AGAIN)
    }
    onMount(ask)
    onDestroy(() => {
        gone = true
        clearTimeout(timer)
    })
    async function save() {
        const next = toSave(address, password)
        password = ""
        busy = true
        try {
            await viewerSetFileServer(next.address, next.password)
            trouble = ""
            await ask()
        } catch (e) {
            trouble = String(e)
        }
        busy = false
    }
    $: line = server && serverLine(server.state)
    $: same = address.trim() === server?.address
    $: fits = addressFits(address)
</script>

{#if server && line}
    <form class="server" on:submit|preventDefault={save}>
        <h3>File server</h3>
        <div class="cluster">
            <input class="input" type="text" placeholder="https://" aria-label="Address of the file server" spellcheck="false" autocomplete="off" bind:value={address} />
            <input class="input" type="password" placeholder={same && server.hasPassword ? "Password is saved" : "Password"} aria-label="Password of the file server" autocomplete="off" bind:value={password} />
            <button class="btn btn-sm" type="submit" disabled={busy || !canSave(address, password, server)}><Save size={14} aria-hidden="true" />Save</button>
        </div>
        <p class="muted small" role="status">{busy ? "Checking the password." : trouble || (fits ? line.text : "The address has to begin with https://")}</p>
        {#if !busy && server.missing.length}
            <p class="muted small">{missingLine(server.missing)}</p>
        {/if}
    </form>
{/if}

<style>
    .server {
        display: grid;
        gap: var(--sp-2);
    }
    .input {
        flex: 1 1 14rem;
        width: auto;
    }
    .small {
        font-size: var(--fs-sm);
        margin: 0;
    }
</style>
