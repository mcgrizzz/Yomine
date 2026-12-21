import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import type { Openable } from '$lib/shows';
import { lastError, overlay, showNotice } from './ui';
import { ensureToolsReady, languageToolsStatus } from './status';
import { refreshMinedState } from './mining';
import { epubChapterModalOpen } from './modals';

export const fileResult = writable<ipc.FileLoadResult | null>(null);
export const mediaMatch = writable<ipc.MediaMatch | null>(null);
export const matchProblem = writable<string | null>(null);

export const ankiFilterActive = derived(fileResult, ($f) => $f?.anki_filter_active ?? false);

export const recentFiles = writable<ipc.RecentFileEntry[]>([]);

export const localVideo = derived(fileResult, ($f) => $f?.local_video ?? null);

export async function switchMode(mode: ipc.MiningMode, restore = true): Promise<boolean> {
	const { mirrorMiningMode } = await import('./settings');
	try {
		fileResult.set(await ipc.switchMiningMode(mode, restore));
		mirrorMiningMode(mode);
		void refreshMinedState(true);
		return true;
	} catch (err) {
		lastError.set({ title: 'Mining mode', message: String(err), detail: null });
		return false;
	}
}

export async function useLocalMode(): Promise<boolean> {
	const { miningMode } = await import('./settings');
	if (get(miningMode) === 'local') return true;
	if (!(await switchMode('local', false))) return false;
	showNotice('Switched to Local: audio and screenshots come from the video');
	return true;
}

export async function switchSubtitleTrack(track: string): Promise<void> {
	const video = get(fileResult)?.local_video;
	if (!video) return;
	try {
		overlay.set('Loading subtitles…');
		fileResult.set(await ipc.openVideo(video, track, (msg) => overlay.set(msg.message)));
		void refreshMinedState(true);
	} catch (err) {
		lastError.set({ title: 'Failed to switch subtitles', message: String(err), detail: null });
	} finally {
		overlay.set(null);
	}
}

export async function pairVideo(unpair = false): Promise<void> {
	try {
		const path = unpair ? null : await ipc.openVideoDialog();
		if (!unpair && !path) return;
		const result = await ipc.pairVideo(path);
		if (result) fileResult.set(result);
	} catch (err) {
		lastError.set({ title: 'Pair video', message: String(err), detail: null });
	}
}

const SUPPORTED_EXTENSIONS = ['srt', 'ass', 'ssa', 'txt', 'epub'];
const VIDEO_EXTENSIONS = ['mkv', 'mp4', 'avi', 'webm', 'mov', 'm4v', 'ts'];
const extensionOf = (path: string) => path.split('.').pop()?.toLowerCase() ?? '';
export const isVideoPath = (path: string): boolean => VIDEO_EXTENSIONS.includes(extensionOf(path));
export const isSupportedPath = (path: string): boolean =>
	SUPPORTED_EXTENSIONS.includes(extensionOf(path)) || isVideoPath(path);

export const epubPicker = writable<{ path: string; book: ipc.EpubBook } | null>(null);

async function openEpubPicker(path: string): Promise<void> {
	try {
		overlay.set('Reading EPUB…');
		const book = await ipc.getEpubChapters(path);
		epubPicker.set({ path, book });
		epubChapterModalOpen.set(true);
	} catch (err) {
		console.error('[yomine] epub listing failed', err);
		lastError.set({ title: 'Failed to open EPUB', message: String(err), detail: null });
	} finally {
		overlay.set(null);
	}
}

interface VideoQueue {
	videos: ipc.QueuedVideo[];
	index: number;
	manual: boolean;
}

const videoQueue = writable<VideoQueue | null>(null);

export const currentQueue = derived([videoQueue, localVideo], ([$queue, $video]) =>
	$queue && $queue.videos[$queue.index].path === $video ? $queue : null
);

export async function openPaths(paths: string[]): Promise<void> {
	if (paths.length === 1 && isSupportedPath(paths[0])) return loadAndStore(paths[0]);
	let videos: ipc.QueuedVideo[];
	try {
		videos = await ipc.listVideos(paths);
	} catch (err) {
		lastError.set({ title: 'Failed to open', message: String(err), detail: null });
		return;
	}
	if (videos.length === 1) return loadAndStore(videos[0].path);
	if (videos.length > 1) return playQueue(videos, 0, false);
	const file = paths.find(isSupportedPath);
	if (file) return loadAndStore(file);
	showNotice('No videos found');
}

async function playQueue(videos: ipc.QueuedVideo[], from: number, manual: boolean): Promise<void> {
	const before = get(videoQueue);
	for (let index = from; index < videos.length; index++) {
		videoQueue.set({ videos, index, manual });
		if (await load(videos[index].path)) return;
		if (manual) break;
	}
	videoQueue.set(before);
}

export function goToQueued(index: number): Promise<void> {
	const queue = get(currentQueue);
	if (!queue || index < 0 || index >= queue.videos.length) return Promise.resolve();
	return playQueue(queue.videos, index, true);
}

export const closeQueue = (): void => videoQueue.set(null);

export function queueMovesOn(skipped = false): boolean {
	const queue = get(currentQueue);
	return !!queue && !(skipped && queue.manual) && queue.index + 1 < queue.videos.length;
}

export async function advanceQueue(fingerprint: string, skipped = false): Promise<void> {
	const queue = get(currentQueue);
	if (!queue || (skipped && queue.manual)) return;
	if (get(fileResult)?.batch_source.fingerprint !== fingerprint) return;
	if (queue.index + 1 < queue.videos.length) return playQueue(queue.videos, queue.index + 1, false);
	showNotice(`Finished the queue of ${queue.videos.length} videos`);
}

export async function loadAndStore(
	path: string,
	epubChapters: number[] | null = null,
	epubLabel: string | null = null
): Promise<void> {
	closeQueue();
	await load(path, epubChapters, epubLabel);
}

export function minedBeforeSummary({ notes, last_note }: ipc.MinedBefore): string {
	const date = new Date(last_note).toLocaleDateString(undefined, { dateStyle: 'medium' });
	return `${notes} cards already in Anki, the latest from ${date}`;
}

async function load(
	path: string,
	epubChapters: number[] | null = null,
	epubLabel: string | null = null
): Promise<boolean> {
	if (!(await ensureToolsReady())) return false;
	if (epubChapters === null && path.toLowerCase().endsWith('.epub')) {
		await openEpubPicker(path);
		return false;
	}
	if (isVideoPath(path) && !(await useLocalMode())) return false;
	try {
		overlay.set('Processing file…');
		const result = isVideoPath(path)
			? await ipc.openVideo(path, null, (msg) => overlay.set(msg.message))
			: await ipc.processFile(path, (msg) => overlay.set(msg.message), epubChapters, epubLabel);
		fileResult.set(result);
		void import('./auto').then((auto) => {
			const minedBefore = auto.minedWarning(result);
			if (minedBefore && get(auto.autoMode) === 'off')
				showNotice(`Mined before: ${minedBeforeSummary(minedBefore)}`);
			if (result.local_video) auto.onLocalVideo();
		});
		void refreshMinedState(true);
		recentFiles.set(await ipc.getRecentFiles());
		return true;
	} catch (err) {
		console.error('[yomine] process failed', err);
		lastError.set({ title: 'Failed to open file', message: String(err), detail: null });
		return false;
	} finally {
		overlay.set(null);
	}
}

export async function openAndProcessFile(): Promise<void> {
	try {
		const paths = await ipc.openFileDialog();
		if (paths.length > 0) await openPaths(paths);
	} catch (err) {
		console.error('[yomine] open dialog failed', err);
		lastError.set({ title: 'Failed to open file', message: String(err), detail: null });
	}
}

export async function openFolder(): Promise<void> {
	try {
		const path = await ipc.openFolderDialog();
		if (path) await openPaths([path]);
	} catch (err) {
		lastError.set({ title: 'Failed to open folder', message: String(err), detail: null });
	}
}

export async function openRecentFile(entry: ipc.RecentFileEntry): Promise<void> {
	if (isVideoPath(entry.file_path)) return openFound(entry.file_path);
	if (entry.mode) {
		const { miningMode } = await import('./settings');
		if (get(miningMode) !== entry.mode && !(await switchMode(entry.mode, false))) return;
	}
	return loadAndStore(entry.file_path);
}

export async function openFound(path: string): Promise<void> {
	const { miningMode } = await import('./settings');
	if (get(miningMode) !== 'local' && !(await switchMode('local', false))) return;
	if (!isVideoPath(path)) return loadAndStore(path);
	const folder = path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')));
	let videos: ipc.QueuedVideo[];
	try {
		videos = await ipc.listVideos([folder]);
	} catch {
		return loadAndStore(path);
	}
	const index = videos.findIndex((v) => v.path === path);
	if (index < 0 || videos.length === 1) return loadAndStore(path);
	return playQueue(videos, index, true);
}

export async function openEpisode(episode: Openable): Promise<void> {
	const entry = episode.files?.[0];
	if (entry && isVideoPath(entry.file_path)) return openFound(entry.file_path);
	if (episode.found?.subtitles) return openFound(episode.found.path);
	if (entry) return openRecentFile(entry);
}

export async function reloadCurrentFile(): Promise<void> {
	if (!get(fileResult)) return;
	try {
		overlay.set('Reprocessing file…');
		const result = await ipc.reloadCurrentFile((msg) => overlay.set(msg.message));
		fileResult.set(result);
		void refreshMinedState(true);
	} finally {
		overlay.set(null);
	}
}

export async function refreshTerms(): Promise<void> {
	if (get(languageToolsStatus) !== 'ready' || !get(fileResult)) return;
	try {
		overlay.set('Refreshing terms…');
		await ipc.refreshTerms();
	} catch (err) {
		lastError.set({
			title: 'Refresh Error',
			message: 'Unable to refresh terms',
			detail: String(err)
		});
	} finally {
		overlay.set(null);
	}
}

export async function openDataFolder(): Promise<void> {
	try {
		await ipc.openDataFolder();
	} catch (err) {
		lastError.set({ title: 'Failed to open data folder', message: String(err), detail: null });
	}
}
