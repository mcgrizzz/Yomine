import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { baseName, isSupportedPath, isVideoPath } from '$lib/paths';
import { activeView, overlay, reportError, showMessage } from './ui';
import { ensureToolsReady, languageToolsStatus } from './status';
import { refreshMinedState } from './mining';
import { epubChapterModalOpen } from './modals';

export const fileResult = writable<ipc.FileLoadResult | null>(null);
export const mediaMatch = writable<ipc.MediaMatch | null>(null);
export const matchProblem = writable<string | null>(null);
export const minedBefore = writable<(ipc.MinedBefore & { fingerprint: string }) | null>(null);

export const ankiFilterActive = derived(fileResult, ($f) => $f?.anki_filter_active ?? false);

export const recentFiles = writable<ipc.RecentFileEntry[]>([]);

export const localVideo = derived(fileResult, ($f) => $f?.local_video ?? null);

let opens = 0;

/** Shows what `load` reads in place of the open file, and mines in `mode` from then on: local files
 * are mined from their own video and asbplayer's from the browser. The open file stays until then,
 * and if it fails. Null when it didn't open, or something else was opened or closed since. */
export async function openFile(
	mode: ipc.MiningMode,
	{ failed, message }: { failed: string; message: string },
	load: (onProgress: (msg: ipc.LoadingMessage) => void) => Promise<ipc.FileLoadResult>
): Promise<ipc.FileLoadResult | null> {
	const run = ++opens;
	const isLatest = () => run === opens;
	overlay.set(message);
	try {
		const { mirrorMiningMode } = await import('./settings');
		const result = await load((msg) => isLatest() && overlay.set(msg.message));
		if (!isLatest()) return null;
		mirrorMiningMode(mode);
		fileResult.set(result);
		return result;
	} catch (err) {
		if (isLatest()) reportError(failed, err);
		return null;
	} finally {
		if (isLatest()) overlay.set(null);
	}
}

export async function closeFile(): Promise<void> {
	try {
		await ipc.closeFile();
		opens++;
		overlay.set(null);
		fileResult.set(null);
	} catch (err) {
		reportError('Couldn’t close the file', err);
	}
}

export async function switchSubtitleTrack(track: string): Promise<void> {
	const video = get(fileResult)?.local_video;
	if (!video) return;
	const messages = { failed: 'Couldn’t switch the subtitles', message: 'Loading subtitles…' };
	const opened = await openFile('local', messages, (onProgress) =>
		ipc.openVideo(video, track, onProgress)
	);
	if (opened) void refreshMinedState(true);
}

export async function pairVideo(unpair = false): Promise<void> {
	try {
		const path = unpair ? null : await ipc.openVideoDialog();
		if (!unpair && !path) return;
		const result = await ipc.pairVideo(path);
		if (result) fileResult.set(result);
	} catch (err) {
		reportError('Couldn’t pair the video', err);
	}
}

export const epubPicker = writable<{ path: string; book: ipc.EpubBook } | null>(null);

async function openEpubPicker(path: string): Promise<void> {
	try {
		overlay.set('Reading EPUB…');
		const book = await ipc.getEpubChapters(path);
		epubPicker.set({ path, book });
		epubChapterModalOpen.set(true);
	} catch (err) {
		console.error('[yomine] epub listing failed', err);
		reportError('Couldn’t open the EPUB', err);
	} finally {
		overlay.set(null);
	}
}

export async function openPaths(paths: string[]): Promise<void> {
	if (paths.length === 1 && isSupportedPath(paths[0])) return loadAndStore(paths[0]);
	const videos = paths.filter(isVideoPath);
	const folders = paths.filter((path) => !isSupportedPath(path));
	if (videos.length + folders.length > 0) {
		const { openTemporary } = await import('./library');
		if (await openTemporary(folders, videos)) return;
	}
	const file = paths.find(isSupportedPath);
	if (file) return loadAndStore(file);
	showMessage({
		kind: 'warning',
		title: 'No videos found',
		text: `There are no videos in ${paths.length === 1 ? baseName(paths[0]) : `these ${paths.length} items`}.`
	});
}

export function minedBeforeSummary({ notes, last_note }: ipc.MinedBefore): string {
	const date = new Date(last_note).toLocaleDateString(undefined, { dateStyle: 'medium' });
	return `${notes} cards already in Anki, the latest from ${date}`;
}

export async function loadAndStore(
	path: string,
	mode: ipc.MiningMode = 'local',
	epubChapters: number[] | null = null,
	epubLabel: string | null = null
): Promise<void> {
	if (!(await ensureToolsReady())) return;
	if (epubChapters === null && path.toLowerCase().endsWith('.epub')) return openEpubPicker(path);
	const messages = { failed: 'Couldn’t open the file', message: 'Processing file…' };
	const result = await openFile(mode, messages, (onProgress) =>
		isVideoPath(path)
			? ipc.openVideo(path, null, onProgress)
			: ipc.processFile(path, mode, onProgress, epubChapters, epubLabel)
	);
	if (!result) return;
	activeView.set('file');
	void import('./auto').then(({ minedWarning }) => {
		const found = minedWarning(result);
		minedBefore.set(found && { ...found, fingerprint: result.batch_source.fingerprint });
	});
	void refreshMinedState(true);
	const { refreshLibrary } = await import('./library');
	void refreshLibrary();
}

export async function openAndProcessFile(): Promise<void> {
	try {
		const paths = await ipc.openFileDialog();
		if (paths.length > 0) await openPaths(paths);
	} catch (err) {
		console.error('[yomine] open dialog failed', err);
		reportError('Couldn’t open the file', err);
	}
}

export async function openFolder(): Promise<void> {
	try {
		const path = await ipc.openFolderDialog();
		if (path) await openPaths([path]);
	} catch (err) {
		reportError('Couldn’t open the folder', err);
	}
}

export const openRecentFile = (entry: ipc.RecentFileEntry): Promise<void> =>
	loadAndStore(entry.file_path, entry.mode ?? 'local');

export async function reloadCurrentFile(): Promise<void> {
	if (!get(fileResult)) return;
	const run = opens;
	const isLatest = () => run === opens;
	try {
		overlay.set('Reprocessing file…');
		const result = await ipc.reloadCurrentFile((msg) => isLatest() && overlay.set(msg.message));
		if (!isLatest()) return;
		fileResult.set(result);
		void refreshMinedState(true);
	} catch (err) {
		if (isLatest()) throw err;
	} finally {
		if (isLatest()) overlay.set(null);
	}
}

export async function refreshTerms(): Promise<void> {
	if (get(languageToolsStatus) !== 'ready' || !get(fileResult)) return;
	try {
		overlay.set('Refreshing terms…');
		await ipc.refreshTerms();
	} catch (err) {
		reportError('Couldn’t refresh the terms', err);
	} finally {
		overlay.set(null);
	}
}

export async function openDataFolder(): Promise<void> {
	try {
		await ipc.openDataFolder();
	} catch (err) {
		reportError('Couldn’t open the data folder', err);
	}
}
