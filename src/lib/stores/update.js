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
        this.progress = writable(0)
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
        this.installing.set(true)
        this.progress.set(0)

        await this.service.install(ev => {
            if (ev.event === 'Started') this.progress.set(0)
            if (ev.event === 'Progress') this.progress.update(x => x + ev.data.chunkLength)
            if (ev.event === 'Finished') this.progress.set(1)
        })
    }
}

export const update = new UpdateState()
