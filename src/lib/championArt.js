// Data Dragon's key for a champion ("Miss Fortune" -> "MissFortune"), for its art.
const SPECIAL = {
    "Wukong": "MonkeyKing",
    "Nunu & Willump": "Nunu",
    "Renata Glasc": "Renata",
    "Kai'Sa": "Kaisa",
    "Vel'Koz": "Velkoz",
    "Cho'Gath": "Chogath",
    "Kha'Zix": "Khazix",
    "LeBlanc": "Leblanc",
    "Bel'Veth": "Belveth",
    "Dr. Mundo": "DrMundo",
    "Kog'Maw": "KogMaw",
    "Rek'Sai": "RekSai",
    "K'Sante": "KSante",
}

export function championKey(name) {
    if (!name) return ""
    return SPECIAL[name] ?? name.replace(/[^A-Za-z0-9]/g, "")
}

/** The champion's square tile (default skin), for chips, lists and pickers. No patch version needed. */
export function tileUrl(name) {
    const key = championKey(name)
    return key ? `https://ddragon.leagueoflegends.com/cdn/img/champion/tiles/${key}_0.jpg` : ""
}

/** The champion's default skin splash: wide, for card backgrounds. */
export function splashUrl(name) {
    const key = championKey(name)
    return key ? `https://ddragon.leagueoflegends.com/cdn/img/champion/splash/${key}_0.jpg` : ""
}

/** A skin's loading-screen art (portrait), by skin number (skin id % 1000; 0 is the default). */
export function loadingUrl(name, num = 0) {
    const key = championKey(name)
    return key ? `https://ddragon.leagueoflegends.com/cdn/img/champion/loading/${key}_${num}.jpg` : ""
}

/** A skin's splash art, by skin number. */
export function skinSplashUrl(name, num = 0) {
    const key = championKey(name)
    return key ? `https://ddragon.leagueoflegends.com/cdn/img/champion/splash/${key}_${num}.jpg` : ""
}
