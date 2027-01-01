import { getSeasonEpisodes, type TmdbEpisode } from './ipc';

/** Specials last: TMDB numbers them season 0. */
export const seasonOrder = (season: number | null): number =>
	season === 0 ? Infinity : (season ?? -1);

export function seasonLabel(season: number | null): string {
	if (season === null) return 'Episodes';
	return season === 0 ? 'Specials' : `Season ${season}`;
}

const seasons = new Map<string, Promise<TmdbEpisode[] | null>>();

export function knownEpisodes(show: number, season: number): Promise<TmdbEpisode[] | null> {
	const key = `${show}:${season}`;
	let episodes = seasons.get(key);
	if (!episodes) {
		episodes = getSeasonEpisodes(show, season).catch(() => null);
		seasons.set(key, episodes);
	}
	return episodes;
}
