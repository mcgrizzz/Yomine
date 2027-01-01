import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';
import * as ipc from '$lib/ipc';
import { autoCountdown, autoReview, setAutoMode } from '$lib/stores/auto';
import { closeFile, fileResult } from '$lib/stores/file';
import { yomitanReachable } from '$lib/stores/mining';
import { browserSeen, playerStatus } from '$lib/stores/player';
import { settings } from '$lib/stores/settings';
import { ankiStatus, languageToolsStatus } from '$lib/stores/status';

vi.mock('$lib/ipc', async (original) =>
	Object.fromEntries(
		Object.keys(await original<typeof ipc>()).map((name) => [name, vi.fn(async () => null)])
	)
);

const fileOf = (id: string) =>
	({
		source_file: { title: id, file_type: 'SRT', original_file: id },
		batch_source: { title: id, locator: id, fingerprint: id },
		asbplayer_media_id: id,
		asbplayer_subtitle_file: `${id}.srt`,
		sentences: [
			{ text: '犬だ', timestamp: { start_secs: 0, end_secs: 1 }, comprehension: 1, segments: [] }
		],
		terms: [
			{
				lemma_form: '犬',
				lemma_reading: 'いぬ',
				surface_form: '犬',
				full_segment: '犬',
				part_of_speech: 'Noun',
				jlpt_level: null,
				frequencies: { HARMONIC: 500 },
				sentence_references: [[0, 0]]
			}
		]
	}) as unknown as ipc.FileLoadResult;

/** What the browser plays, which `browserSeen` may not say yet. */
let playing = { tab: 'a', lines: 'a' };
const show = (tab: string, subtitles = `${tab}.srt`) => {
	playing = { tab, lines: subtitles === `${tab}.srt` ? tab : subtitles };
	browserSeen.set({
		active_media_id: tab,
		has_active_tab: true,
		active_title: tab,
		active_has_subtitles: true,
		active_subtitles: [subtitles],
		loaded_is_active: tab === 'a',
		loaded_from_asbplayer: true,
		loaded_has_subtitles: true
	});
};

beforeEach(async () => {
	vi.useFakeTimers();
	languageToolsStatus.set('ready');
	ankiStatus.set({ connected: true, fetching: false });
	yomitanReachable.set(true);
	playerStatus.update((p) => ({ ...p, ws_clients: 1 }));
	settings.set({
		mining_mode: 'asbplayer',
		auto_review: true,
		auto_mine: { stop: 'count', limit: 20, pos_points: {}, jlpt_points: {}, skip: {} }
	} as unknown as ipc.SettingsData);
	vi.mocked(ipc.getDefaultEntry).mockResolvedValue({ index: 0, matched: null } as ipc.DefaultEntry);
	vi.mocked(ipc.getYomitanStatus).mockResolvedValue({ reachable: true, version: null });
	vi.mocked(ipc.isMediaProcessed).mockResolvedValue(false);
	vi.mocked(ipc.isOpenVideoPlaying).mockImplementation(
		async () => playing.tab === 'a' && playing.lines === 'a'
	);
	vi.mocked(ipc.createBatch).mockReset().mockRejectedValue('not in this test');
	await setAutoMode('off');
	await closeFile();
	fileResult.set(fileOf('a'));
	show('a');
});

test('the open browser video is mined after its countdown, as that tab’s', async () => {
	await setAutoMode('mine', 'a');
	await vi.advanceTimersByTimeAsync(5000);
	expect(ipc.createBatch).toHaveBeenCalledOnce();
	const [source, , , video, mediaId] = vi.mocked(ipc.createBatch).mock.calls[0];
	expect([source.fingerprint, video, mediaId]).toEqual(['a', null, 'a']);
});

test.each([
	['another tab', () => show('b')],
	['other subtitles in the same tab', () => show('a', 'another.srt')]
])('%s stops the countdown', async (_, change) => {
	await setAutoMode('mine', 'a');
	await vi.advanceTimersByTimeAsync(1000);
	expect(get(autoCountdown)).toBe(2);
	change();
	await vi.advanceTimersByTimeAsync(1000);
	expect(get(autoCountdown)).toBeNull();
	await vi.advanceTimersByTimeAsync(5000);
	expect(ipc.createBatch).not.toHaveBeenCalled();
});

test.each([
	['another tab', { tab: 'b', lines: 'b' }],
	['other lines under the same name', { tab: 'a', lines: 'another release' }]
])('%s since the last look at the browser is noticed before the batch', async (_, now) => {
	await setAutoMode('mine', 'a');
	playing = now;
	await vi.advanceTimersByTimeAsync(5000);
	expect(ipc.createBatch).not.toHaveBeenCalled();
	expect(get(autoReview)?.fingerprint).toBe('a');
});
