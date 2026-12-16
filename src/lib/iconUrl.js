export const iconUrl = (path) => {
    if (!path) return "";

    // Local shard assets (or any path starting with '/')
    if (path.startsWith("/")) {
        return path;
    }

    // Remote runes from Riot's Data Dragon CDN
    return `https://ddragon.leagueoflegends.com/cdn/img/${path}`;
};
