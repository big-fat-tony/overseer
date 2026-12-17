// How old the Riot API key is. A development key works for 24 hours, so the age gets more
// precise as that nears: whole hours at first, hours and minutes from 20 hours on.

export const KEY_LIFE_H = 24
const PRECISE_FROM_H = 20

/** "Wed 17 Dec, 01:27" in the user's locale. */
export function setAtText(savedAtS) {
    return new Date(savedAtS * 1000).toLocaleString(undefined, {
        weekday: "short",
        day: "numeric",
        month: "short",
        hour: "2-digit",
        minute: "2-digit",
    })
}

/** "just now", "12 min ago", "5 h ago", "23 h 12 min ago". */
export function ageText(savedAtS, nowMs = Date.now()) {
    const min = Math.max(0, Math.floor((nowMs - savedAtS * 1000) / 60000))
    if (min < 1) return "just now"
    if (min < 60) return `${min} min ago`
    const h = Math.floor(min / 60)
    const m = min % 60
    if (h < PRECISE_FROM_H || h >= KEY_LIFE_H) return `${h} h ago`
    return m ? `${h} h ${m} min ago` : `${h} h ago`
}

/** Minutes until the key stops working; negative once it has. */
export function minutesLeft(savedAtS, nowMs = Date.now()) {
    return Math.floor((savedAtS * 1000 + KEY_LIFE_H * 3600000 - nowMs) / 60000)
}

/** The whole line: "set Wed 17 Dec, 01:27 · 23 h 12 min ago · runs out in 48 min". */
export function keyStatus(savedAtS, nowMs = Date.now()) {
    const left = minutesLeft(savedAtS, nowMs)
    const parts = [`set ${setAtText(savedAtS)}`, ageText(savedAtS, nowMs)]
    if (left <= 0) parts.push("probably expired")
    else if (left < 60) parts.push(`runs out in ${left} min`)
    else if (left < (KEY_LIFE_H - PRECISE_FROM_H) * 60) parts.push(`runs out in ${Math.floor(left / 60)} h ${left % 60} min`)
    return parts.join(" · ")
}
