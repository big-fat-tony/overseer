/** What the backend sends while it updates (src-tauri/src/application/update_progress.rs); null
 * before the first news of the download.
 * @typedef {{ state: "downloading", received: number, total: number | null, percent: number | null }
 *     | { state: "installing" } | null} UpdateProgress */

/** @param {number} bytes */
const mb = (bytes) => (bytes / 1e6).toFixed(1)

/** The words and the bar. No percent: a bar that only says it is busy.
 * @param {UpdateProgress} progress
 * @returns {{ title: string, detail: string, percent: number | null }} */
export function progressView(progress) {
    if (progress?.state === "installing") {
        return { title: "Installing update…", detail: "Overseer closes and opens again by itself.", percent: null }
    }
    const title = "Downloading update…"
    if (!progress) return { title, detail: "", percent: null }
    const { received, total, percent } = progress
    return { title, detail: total === null ? `${mb(received)} MB` : `${mb(received)} of ${mb(total)} MB`, percent }
}
