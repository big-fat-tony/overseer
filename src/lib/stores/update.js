import { writable } from 'svelte/store'
import { invoke, Channel } from '@tauri-apps/api/core'

class UpdateService {
    check() {
        return invoke('check_update')
    }

    getChannel() {
        return invoke('get_update_channel')
    }

    setChannel(channel) {
        return invoke('set_update_channel', { channel })
    }

    install(onEvent) {
        const channel = new Channel()
        channel.onmessage = onEvent
        return invoke('install_update', { onEvent: channel })
    }
}

class UpdateState {
    constructor() {
        this.service = new UpdateService()
        this.info = writable(null)
        // the last look for an update did not get an answer (no network, say)
        this.failed = writable(false)
        this.installing = writable(false)
        /** @type {import('svelte/store').Writable<import('$lib/updateProgress.js').UpdateProgress>} */
        this.progress = writable(null)
        // why the last install failed
        this.problem = writable(null)
        // "stable" or "nightly": which builds the updater offers
        this.channel = writable(null)
    }

    async loadChannel() {
        this.channel.set(await this.service.getChannel())
    }

    async setChannel(channel) {
        await this.service.setChannel(channel)
        this.channel.set(channel)
        this.info.set(null)
        await this.check()
    }

    async check() {
        try {
            this.info.set(await this.service.check())
            this.failed.set(false)
        } catch (e) {
            // an update found before stays on offer
            console.warn('could not look for updates:', e)
            this.failed.set(true)
        }
    }

    async install() {
        this.problem.set(null)
        this.progress.set(null)
        this.installing.set(true)
        try {
            await this.service.install(p => this.progress.set(p))
        } catch (e) {
            console.warn('could not install the update:', e)
            this.problem.set(String(e))
            this.installing.set(false)
        }
    }
}

export const update = new UpdateState()
