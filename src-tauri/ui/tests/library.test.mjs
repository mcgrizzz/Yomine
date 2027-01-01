import { expect, test } from 'vitest';
import { buildLibrary, rowsOf } from '$lib/library';

const build = (sources) =>
	buildLibrary({
		works: [],
		found: [],
		recents: [],
		folders: [],
		roots: ['/tv'],
		readCards: new Map(),
		titleLanguage: 'ja',
		...sources
	});
const scanned = (path, show, episode) => ({ path, show, episode, subtitles_beside: true });
const pathsOf = (item) => rowsOf(item).map((r) => r.video.path);

test('a folder of several shows lists every file once, under its own show', () => {
	const at = (name) => `/tv/mixed/${name}.mkv`;
	const folders = [
		{
			path: '/tv/mixed',
			videos: [
				scanned(at('Frieren S01E01'), 'Frieren', 'S01E01'),
				scanned(at('Frieren S01E01 v2'), 'Frieren', 'S01E01'),
				scanned(at('Bocchi S01E01'), 'Bocchi', 'S01E01'),
				scanned(at('clip'), null, null)
			]
		}
	];
	const opened = { path: at('Frieren S01E01'), video: null, mode: 'local', opened_at: 1 };
	const frieren = {
		kind: 'tv',
		tmdb_id: 1,
		title: 'Frieren',
		original_title: 'フリーレン',
		notes: 3,
		episodes: [{ season: 1, episode: 1, title: null, notes: 3, files: [opened] }]
	};
	const grouped = (sources) =>
		Object.fromEntries(build(sources).items.map((i) => [i.title, pathsOf(i).sort()]));
	const own = [at('Frieren S01E01 v2'), at('Frieren S01E01')].sort();
	const others = { Bocchi: [at('Bocchi S01E01')], mixed: [at('clip')] };
	expect(grouped({ folders })).toEqual({ Frieren: own, ...others });
	expect(grouped({ folders, works: [frieren] })).toEqual({ フリーレン: own, ...others });
});

test('an opened file is under Other files only when it has no match and no folder', () => {
	const entry = (file_path, media = null) => ({
		file_path,
		fingerprint: file_path,
		title: '',
		mode: 'local',
		last_opened: '2026-01-01T00:00:00Z',
		media
	});
	const inFolder = entry('/tv/A/A - 1.srt');
	const alone = entry('/else/b.srt');
	const matched = entry('/else/c.mkv', { work: { kind: 'tv', tmdb_id: 1 } });
	const library = build({
		folders: [{ path: '/tv/A', videos: [scanned('/tv/A/A - 1.mkv', 'A', 'Episode 1')] }],
		recents: [inFolder, alone, matched]
	});
	expect(library.others).toEqual([alone]);
	expect(library.unmatched).toEqual([inFolder, alone]);
	expect(rowsOf(library.items[0]).map((r) => r.unmatched)).toEqual([inFolder]);
});
