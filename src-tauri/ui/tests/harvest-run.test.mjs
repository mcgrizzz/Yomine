import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';
import { bucketOf } from '$lib/batch';
import * as ipc from '$lib/ipc';
import { rowsOf } from '$lib/library';
import * as app from '$lib/stores';

vi.mock('$lib/ipc', async (original) =>
	Object.fromEntries(Object.keys(await original()).map((name) => [name, vi.fn(async () => null)]))
);
vi.stubGlobal('requestAnimationFrame', (run) => setTimeout(run));

const made = (note_id) => ({
	status: 'created',
	note_id,
	audio: 'added',
	picture: 'added',
	error: null
});
const readVideo = (path, words) => ({
	path,
	title: path,
	batch_source: { title: path, locator: path, fingerprint: path },
	mined_before: null,
	sentences: words.map((w) => ({
		text: `${w}だ`,
		text_with_readings: null,
		timestamp: null,
		comprehension: 1,
		segments: []
	})),
	terms: words.map((w, i) => ({
		lemma_form: w,
		lemma_reading: w,
		surface_form: w,
		full_segment: w,
		part_of_speech: 'Noun',
		jlpt_level: null,
		frequencies: { HARMONIC: 500 + i },
		sentence_references: [[i, 0]]
	}))
});

let files;
let profile;
let saved;
let onMine;
const mined = () => vi.mocked(ipc.mineBatchItem).mock.calls.length;
const batchProfiles = () => vi.mocked(ipc.createBatch).mock.calls.map((call) => call[5]);
const withOutcome = (index, outcome) => ({
	...saved,
	items: saved.items.map((item, i) => (i === index ? { ...item, outcome } : item))
});

beforeEach(() => {
	files = { '/a/1': readVideo('/a/1', ['犬', '猫']), '/b/1': readVideo('/b/1', ['鳥']) };
	profile = 'main';
	saved = null;
	onMine = (index) => made(index + 1);
	const answers = {
		getAnkiProfile: () => profile,
		getBatch: () => saved,
		getDefaultEntry: () => ({ index: 0, matched: null }),
		getLibraryWorks: () => [],
		getRecentFiles: () => [],
		getMinedState: () => ({ mined_terms: [], mined_sentences: [], collection: 'main' }),
		getYomitanStatus: () => ({ reachable: true, version: null }),
		finishBatch: () => (saved = { ...saved, finished_at: 1 }),
		analyzePool: (paths, onEvent) => {
			for (const path of paths) onEvent({ kind: 'read', ...files[path] });
		},
		createBatch: (source, items, auto, video, mediaId, collection) => {
			if (collection !== profile) throw `Anki has ${profile} open`;
			return (saved = { id: source.fingerprint, source, items, collection, finished_at: null });
		},
		mineBatchItem: (_, index) => {
			saved = withOutcome(index, onMine(index));
			return { batch: saved, failure: null };
		}
	};
	for (const [name, answer] of Object.entries(answers))
		vi.mocked(ipc[name])
			.mockReset()
			.mockImplementation(async (...args) => answer(...args));

	app.discardHarvest();
	app.minedThisSession.clear();
	app.sessionMinedSentences.set(new Set());
	app.minedSentences.set(new Set());
	app.lastBatch.set(null);
	app.batchSaveError.set(null);
	app.languageToolsStatus.set('ready');
	app.ankiStatus.set({ connected: true, fetching: false });
	app.yomitanReachable.set(true);
	app.settings.set({
		mining_mode: 'local',
		auto_mine: { stop: 'count', limit: 20, pos_points: {}, jlpt_points: {}, skip: {} },
		pool: { roots: [], excluded: [], skip_mined_cards: 1, max_cards: null, pick_mode: 'pool' }
	});
});

const harvest = (...paths) => app.startHarvest(paths.map(listing), false);
const listing = (path) => ({
	path,
	label: path,
	show: path,
	showTitle: path,
	subtitles: 'beside',
	cards: 0
});
const words = (picks) => picks.map((p) => p.item.lemma).sort();
const picked = () => words(get(app.poolPicks).picks);
const untouched = () => words(get(app.poolUntouched));

test('stopping while videos are read never mines, even when mining was to come next', async () => {
	let release;
	vi.mocked(ipc.analyzePool).mockImplementation(async (_, onEvent) => {
		onEvent({ kind: 'read', ...files['/a/1'] });
		await new Promise((resolve) => (release = resolve));
	});
	const started = app.startHarvest(['/a/1', '/b/1'].map(listing), true);
	await vi.waitFor(() => expect(release).toBeDefined());
	app.reviewReadSoFar();
	release();
	await started;
	expect(get(app.harvestStage)).toBe('review');
	expect(ipc.createBatch).not.toHaveBeenCalled();
});

test.each([
	['cannot be read', () => Promise.reject('disk')],
	['is gone', async () => null],
	['is another one', async () => ({ ...saved, id: 'another', items: [] })]
])('a write cut off stays unconfirmed when its batch %s', async (_, getBatch) => {
	vi.mocked(ipc.getBatch).mockImplementation(getBatch);
	onMine = () => {
		throw 'connection reset';
	};
	await harvest('/a/1');
	await app.mineHarvest();
	expect(get(app.poolFeed).map((c) => bucketOf(c.item.outcome, false))).toEqual(['unconfirmed']);
	const [{ item }] = get(app.poolFeed);
	expect(untouched()).toEqual(['犬', '猫'].filter((w) => w !== item.lemma));
	app.discardHarvest();
	await harvest('/a/1');
	expect(picked()).not.toContain(item.lemma);
});

test('a write cut off takes its outcome from the batch with its own id', async () => {
	onMine = (index) => {
		saved = withOutcome(index, made(7));
		throw 'connection reset';
	};
	await harvest('/b/1');
	await app.mineHarvest();
	expect(get(app.poolFeed).map((c) => c.item.outcome.note_id)).toEqual([7]);
	expect(ipc.markMediaProcessed).toHaveBeenCalledWith('/b/1', 'main');
});

test('a harvest stops when Anki switches profile, and its rest stays in the first', async () => {
	await harvest('/a/1', '/b/1');
	onMine = (index) => {
		profile = 'other';
		return made(index + 1);
	};
	await app.mineHarvest();
	expect(mined()).toBe(2);
	expect(get(app.messages).at(-1).text).toMatch('other');
	expect(untouched()).toEqual(['鳥']);

	app.reviewUntouched();
	await app.mineHarvest();
	expect(mined()).toBe(2);
	profile = 'main';
	app.reviewUntouched();
	await app.mineHarvest();
	expect(mined()).toBe(3);
	expect(new Set(batchProfiles())).toEqual(new Set(['main']));
});

test.each(['reading', 'picking'])(
	'a harvest discarded while %s leaves nothing in the next',
	async (at) => {
		const release = [];
		vi.mocked(ipc.analyzePool).mockImplementation(async (paths, onEvent) => {
			await new Promise((resolve) => release.push(resolve));
			for (const path of paths) onEvent({ kind: 'read', ...files[path] });
		});
		const first = app.startHarvest([listing('/a/1')], true);
		await vi.waitFor(() => expect(release).toHaveLength(1));
		if (at === 'picking') {
			release[0]();
			await new Promise((started) => app.poolPicking.subscribe((on) => on && started()));
		}
		app.discardHarvest();
		const second = harvest('/a/1', '/b/1');
		await vi.waitFor(() => expect(release).toHaveLength(2));
		release[0]();
		await first;
		expect(get(app.harvestStage)).toBe('read');
		expect(get(app.poolPicks)).toBe(null);
		expect(get(app.poolEntries).map((e) => e.status)).toEqual(['waiting', 'waiting']);
		release[1]();
		await second;
		expect(picked()).toEqual(['犬', '猫', '鳥']);
		expect(ipc.createBatch).not.toHaveBeenCalled();
	}
);

test('reading what failed again keeps what was unticked', async () => {
	vi.mocked(ipc.analyzePool).mockImplementationOnce(async (_, onEvent) => {
		onEvent({ kind: 'read', ...files['/a/1'] });
		onEvent({ kind: 'failed', path: '/b/1', message: 'disk', no_subtitles: false });
	});
	await harvest('/a/1', '/b/1');
	const dog = get(app.poolPicks).picks.find((p) => p.item.lemma === '犬');
	app.tickPicks([dog.item.key], false);
	await app.retryUnread();
	expect(words(get(app.poolChosen))).toEqual(['猫', '鳥']);
});

test('undoing a harvest takes its gone cards off every count, and only those', async () => {
	vi.mocked(ipc.scanPoolFolders).mockImplementation(async (_, __, onEvent) => {
		const videos = ['/a/1', '/b/1'].map((path) => ({
			path,
			show: null,
			episode: null,
			subtitles_beside: true
		}));
		onEvent({ kind: 'folder', path: '/', videos });
		onEvent({ kind: 'listed' });
	});
	await app.openTemporary(['/'], []);
	const cards = () =>
		get(app.library)
			.items.flatMap(rowsOf)
			.map((row) => row.cards);
	app.batchHistory.set([]);
	await harvest('/a/1', '/b/1');
	await app.mineHarvest();
	expect(cards()).toEqual([2, 1]);

	const session = get(app.batchHistory);
	expect(session).toHaveLength(2);
	const undone = (item) =>
		item.lemma === '猫' ? item : { ...item, outcome: { ...item.outcome, status: 'deleted' } };
	vi.mocked(ipc.undoBatches).mockResolvedValue({
		batches: session.map((batch) => ({ ...batch, items: batch.items.map(undone) })),
		deleted: 2,
		already_gone: 0,
		remaining: 1,
		reopened: []
	});
	await app.undoBatches(session);
	expect(cards()).toEqual([1, 0]);
	await app.setPoolMine((pool) => ({ ...pool, skip_mined_cards: null }));
	await harvest('/a/1', '/b/1');
	expect(picked()).toEqual(['犬', '鳥']);
});

test('a retry makes the failed cards of any batch, never one Anki may already have', async () => {
	const source = files['/a/1'].batch_source;
	const outcomes = [{ status: 'failed', error: {} }, { status: 'attempting' }];
	const items = outcomes.map((outcome, i) => ({ key: `${i}`, lemma: `${i}`, outcome }));
	saved = { id: 'old', source, video: '/a/1', collection: 'main', items, finished_at: 1 };
	await app.retryItems(saved, [1]);
	await app.retryBatches([saved]);
	expect(vi.mocked(ipc.mineBatchItem).mock.calls.map(([id, index]) => [id, index])).toEqual([
		['old', 0]
	]);
});

test('a sentence mined with its readings in is not mined again from any video', async () => {
	files['/b/1'] = readVideo('/b/1', ['犬', '鳥']);
	files['/b/1'].sentences[0].text_with_readings = '犬（いぬ）だ';
	app.minedSentences.set(new Set(['犬（いぬ）だ']));
	await harvest('/a/1', '/b/1');
	expect(picked()).toEqual(['猫', '鳥']);
});
