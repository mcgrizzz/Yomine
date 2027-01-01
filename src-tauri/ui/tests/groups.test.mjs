import { expect, test } from 'vitest';
import { followMatches, homesOf, resolveGroup, withoutItems } from '$lib/groups';
import { buildLibrary } from '$lib/library';

const FOLDER = 'folder:/tv/films\n';
const path = (name) => `/tv/films/${name}.mkv`;

/** A folder of two films, `matches` being the TMDB id each is matched to. */
const films = (matches = {}, here = ['X', 'Y']) =>
	buildLibrary({
		works: Object.entries(matches).map(([name, tmdb_id]) => ({
			kind: 'movie',
			tmdb_id,
			title: name,
			original_title: name,
			notes: 0,
			episodes: [
				{
					season: null,
					episode: null,
					title: null,
					notes: 0,
					files: here.includes(name)
						? [{ path: path(name), video: path(name), mode: 'local', opened_at: 1 }]
						: []
				}
			]
		})),
		found: [],
		recents: [],
		folders: here.length
			? [
					{
						path: '/tv/films',
						videos: here.map((name) => ({
							path: path(name),
							show: null,
							episode: null,
							subtitles_beside: true
						}))
					}
				]
			: [],
		roots: ['/tv'],
		readCards: new Map(),
		titleLanguage: 'ja'
	});
const groupOf = (...items) => [{ id: '1', name: 'One', items, excluded: [] }];
const shown = (groups, library) => resolveGroup(groups[0], library).videos.map((v) => v.path);
const AFTER_RESTART = new Map();

test.each([
	['while open', homesOf(films()), { X: 1 }, ['movie:1']],
	['before a restart', AFTER_RESTART, { X: 1, Y: 2 }, ['movie:1', 'movie:2']]
])('files matched on TMDB %s stay in their group', (_, before, matches, joined) => {
	const library = films(matches);
	const groups = followMatches(groupOf(FOLDER), before, library);
	expect(groups[0].items).toEqual([FOLDER, ...joined]);
	expect(shown(groups, library).sort()).toEqual([path('X'), path('Y')]);
	expect(resolveGroup(groups[0], library).missing).toEqual([]);
});

test('taking out a matched film keeps an unavailable one from its folder, and stays out', () => {
	const away = films({ X: 1 }, ['X']);
	const without = withoutItems(groupOf(FOLDER, 'movie:1'), '1', ['movie:1'], away);
	expect(shown(without, away)).toEqual([]);

	const both = films({ X: 1, Y: 2 });
	expect(shown(followMatches(without, AFTER_RESTART, both), both)).toEqual([path('Y')]);
});

test('an unplugged drive leaves its items in the group', () => {
	const groups = groupOf('movie:1', FOLDER);
	const unplugged = films({ X: 1 }, []);
	expect(followMatches(groups, homesOf(films({ X: 1 })), unplugged)).toBe(groups);
	expect(resolveGroup(groups[0], unplugged).missing).toEqual(['movie:1', FOLDER]);
});
