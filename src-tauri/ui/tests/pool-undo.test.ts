import { get } from 'svelte/store';
import { expect, test, vi } from 'vitest';
import * as ipc from '$lib/ipc';
import { lastBatch, undoLastBatch } from '$lib/stores/batches';
import { minePool, pickPool, poolEntries, poolPicks } from '$lib/stores/pool';
import { settings } from '$lib/stores/settings';

vi.mock('$lib/ipc', async (original) => {
	const real = await original<typeof ipc>();
	return Object.fromEntries(Object.keys(real).map((name) => [name, vi.fn(async () => null)]));
});

test('a word can be picked for the pool again once its batch is undone', async () => {
	vi.stubGlobal('requestAnimationFrame', (f: () => void) => setTimeout(f));
	const batch_source = { title: 'Ep 1', locator: '/ep1.mkv', fingerprint: 'ep1' };
	const file = {
		path: '/ep1.mkv',
		title: 'Ep 1',
		batch_source,
		mined_before: null,
		steps: [],
		sentences: [{ text: '猫だ', comprehension: 1, timestamp: null, segments: [] }],
		terms: [
			{
				lemma_form: '猫',
				lemma_reading: 'ねこ',
				surface_form: '猫',
				full_segment: '猫',
				part_of_speech: 'Noun',
				jlpt_level: null,
				frequencies: { HARMONIC: 500 },
				sentence_references: [[0, 0]]
			}
		]
	} as unknown as ipc.PoolFile;
	const video = { path: '/ep1.mkv', subtitles_beside: true } as ipc.PoolVideo;
	settings.set({
		mining_mode: 'local',
		auto_mine: { stop: 'count', limit: 5, pos_points: {}, jlpt_points: {}, skip: {} },
		pool: { roots: ['/'], excluded: [], skip_mined_cards: null, max_cards: null }
	} as unknown as ipc.SettingsData);
	poolEntries.set([{ folder: '/', video, status: 'read', file }]);

	const batch = (status: string) =>
		({
			id: '1',
			source: batch_source,
			finished_at: 1,
			items: [{ key: '猫 ねこ', lemma: '猫', sentence: '猫だ', outcome: { status, note_id: 7 } }]
		}) as unknown as ipc.BatchRecord;
	vi.mocked(ipc.getDefaultEntry).mockResolvedValue({ index: 0, matched: null } as ipc.DefaultEntry);
	vi.mocked(ipc.createBatch).mockResolvedValue(batch('unattempted'));
	vi.mocked(ipc.mineBatchItem).mockResolvedValue({
		batch: batch('created'),
		failure: null,
		steps: []
	} as unknown as ipc.BatchStep);
	vi.mocked(ipc.finishBatch).mockResolvedValue(batch('created'));
	vi.mocked(ipc.getMinedState).mockResolvedValue({ mined_terms: [], mined_sentences: [] });
	vi.mocked(ipc.getYomitanStatus).mockResolvedValue({ reachable: false, version: null });
	const picked = () => get(poolPicks)!.picks.map((p) => p.item.lemma);

	await pickPool();
	expect(picked()).toEqual(['猫']);
	await minePool(get(poolPicks)!.files, get(poolPicks)!.picks);
	expect(get(lastBatch)?.items[0].outcome.status).toBe('created');
	await pickPool();
	expect(picked()).toEqual([]);

	vi.mocked(ipc.undoBatch).mockResolvedValue({
		batch: batch('deleted'),
		deleted: 1,
		already_gone: 0,
		remaining: 0,
		reopened: true
	});
	await undoLastBatch();
	await pickPool();
	expect(picked()).toEqual(['猫']);
});
