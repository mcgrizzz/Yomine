import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { activeView, lastError } from './ui';
import { ensureToolsReady } from './status';
import { fileResult, openFile } from './file';
import { refreshMinedState } from './mining';
import { openBrowserPanel } from './modals';

export const playerStatus = writable<ipc.PlayerStatus>({
	mpv_connected: false,
	ws_clients: 0,
	mode: 'asbplayer',
	server_state: 'stopped',
	server_error: null,
	confirmed_timestamps: []
});

export const playerConnected = derived(
	playerStatus,
	($p) => $p.mpv_connected || ($p.mode === 'asbplayer' && $p.ws_clients > 0)
);

/** The browser as the backend last saw it, which can be from before the open file was opened. */
export const browserSeen = writable<ipc.AsbplayerContext>({
	active_media_id: null,
	has_active_tab: false,
	active_title: null,
	active_has_subtitles: false,
	active_subtitles: [],
	loaded_is_active: false,
	loaded_from_asbplayer: false,
	loaded_has_subtitles: false
});

/** `browserSeen`, with what it says of the open file held to the video that file came from. */
export const asbContext = derived([browserSeen, fileResult], ([$seen, $file]) => {
	const loaded = $file?.asbplayer_media_id ?? null;
	const isActive = loaded !== null && $seen.active_media_id === loaded;
	return {
		...$seen,
		loaded_is_active: isActive && $seen.active_has_subtitles,
		loaded_from_asbplayer: loaded !== null,
		loaded_has_subtitles: loaded !== null && $seen.loaded_has_subtitles
	};
});

/** asbplayer records from the visible tab, so a video bound to a background tab isn't
 * recorded: its cards get no audio or screenshot. */
export const backgroundTab = derived(
	[asbContext, playerStatus],
	([$c, $p]) => $p.mode === 'asbplayer' && $c.loaded_from_asbplayer && !$c.loaded_is_active
);

export async function seekTimestamp(seconds: number, label: string): Promise<void> {
	try {
		await ipc.seekTimestamp(seconds, label);
	} catch (err) {
		lastError.set({ title: 'Failed to seek', message: String(err), detail: null });
	}
}

export const mpvLocatePrompt = writable<{ video: string; subtitles: string | null } | null>(null);

async function tryLaunchMpv(video: string, subtitles: string | null = null): Promise<boolean> {
	try {
		const outcome = await ipc.launchMpv(video, subtitles);
		mpvLocatePrompt.set(outcome === 'not_found' ? { video, subtitles } : null);
		return outcome === 'launched';
	} catch (err) {
		lastError.set({ title: 'MPV', message: 'Failed to launch mpv', detail: String(err) });
		return false;
	}
}

export async function launchMpvVideo(): Promise<boolean> {
	const file = get(fileResult);
	if (!file?.local_video) return false;
	const timed = file.source_file.file_type === 'SRT' || file.source_file.file_type === 'SSA';
	return tryLaunchMpv(file.local_video, timed ? file.source_file.original_file : null);
}

export async function locateMpvAndRetry(): Promise<boolean> {
	const exe = await ipc.openExecutableDialog();
	if (!exe) return false;
	const { setMpvPath } = await import('./settings');
	await setMpvPath(exe);
	const pending = get(mpvLocatePrompt);
	if (!pending) return false;
	return tryLaunchMpv(pending.video, pending.subtitles);
}

export async function loadBrowserVideo(
	media: ipc.BoundMedia,
	trackNumbers: number[] | null = null
): Promise<boolean> {
	if (!(await ensureToolsReady())) return false;
	const tracks = media.loaded_subtitles;
	const track = tracks.find((t) => trackNumbers?.includes(t.track_number)) ?? tracks[0];
	const messages = {
		failed: 'Failed to load from asbplayer',
		message: 'Fetching subtitles from asbplayer…'
	};
	const result = await openFile('asbplayer', messages, (onProgress) =>
		ipc.loadAsbplayerMedia(
			media.id,
			trackNumbers,
			media.title ?? 'asbplayer video',
			track?.file_name ?? null,
			onProgress
		)
	);
	if (!result) return false;
	// The backend looks at the browser again only on its next poll.
	browserSeen.update((c) => ({
		...c,
		...(media.active && {
			active_media_id: media.id,
			has_active_tab: true,
			active_title: media.title,
			active_has_subtitles: true,
			active_subtitles: tracks.map((t) => t.file_name)
		}),
		loaded_is_active: media.active,
		loaded_from_asbplayer: true,
		loaded_has_subtitles: true
	}));
	void refreshMinedState(true);
	return true;
}

export async function loadFromAsbplayer(
	media: ipc.BoundMedia,
	trackNumbers: number[] | null
): Promise<boolean> {
	const loaded = await loadBrowserVideo(media, trackNumbers);
	if (loaded) activeView.set('file');
	return loaded;
}

export const isPlaying = (media: ipc.BoundMedia): boolean =>
	media.active && media.loaded_subtitles.length > 0;

export async function openActiveTab(): Promise<boolean> {
	const { active_media_id, loaded_from_asbplayer, loaded_is_active } = get(asbContext);
	if (get(fileResult) && loaded_from_asbplayer && loaded_is_active) {
		activeView.set('file');
		return true;
	}
	const playing = (await ipc.getAsbplayerMedia().catch(() => [])).filter(isPlaying);
	const shown = playing.find((m) => m.id === active_media_id);
	const only = shown ?? (playing.length === 1 ? playing[0] : null);
	if (only) return loadFromAsbplayer(only, null);
	openBrowserPanel();
	return false;
}
