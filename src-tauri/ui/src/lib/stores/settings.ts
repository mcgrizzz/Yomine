import { showPossibleKnownMatches } from './knowledgeView';
// The backend owns settings; this store is a local mirror synced on each save.

import { derived, get, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { lastError } from './ui';
import { type FreqFilterState, posEnabled } from './controls';
import { refreshMinedState } from './mining';

export const settings = writable<ipc.SettingsData | null>(null);
/** Every setting's default (`SettingsData::default()`), for Restore Default. */
export const defaultSettings = writable<ipc.SettingsData | null>(null);
settings.subscribe((s) => showPossibleKnownMatches.set(s?.show_possible_known_matches ?? true));
export const setShowPossibleKnownMatches = (show: boolean) =>
	patchSettings({ show_possible_known_matches: show });

/** Returns false when settings haven't hydrated yet, or when the save failed. */
async function patchSettings(patch: Partial<ipc.SettingsData>): Promise<boolean> {
	const s = get(settings);
	if (!s) return false;
	const updated = { ...s, ...patch };
	settings.set(updated);
	try {
		await ipc.saveSettings(updated);
		return true;
	} catch (err) {
		settings.set(s);
		lastError.set({ title: 'Settings', message: 'Failed to save settings', detail: String(err) });
		return false;
	}
}

export async function toggleDarkMode(): Promise<void> {
	const s = get(settings);
	if (!s) return;
	await patchSettings({ dark_mode: !s.dark_mode });
}

/** Assigns a theme to its preferred slot and switches to it. */
export const setPreferredTheme = (slot: 'dark' | 'light', id: string) =>
	patchSettings(
		slot === 'dark' ? { theme_dark: id, dark_mode: true } : { theme_light: id, dark_mode: false }
	);

/** Repoints the slots that named a renamed or deleted user theme. */
export const setThemeSlots = (slots: { theme_dark?: string; theme_light?: string }) =>
	patchSettings(slots);

export async function toggleSerifFont(): Promise<void> {
	const s = get(settings);
	if (!s) return;
	await patchSettings({ use_serif_font: !s.use_serif_font });
}

/** One write so a mid-sequence failure can't leave appearance half-applied. */
export async function saveAppearance(
	fontScale: number,
	definitionScale: number,
	coloring: ipc.SentenceColoring,
	underlines: ipc.UnderlineToggles
): Promise<boolean> {
	return patchSettings({
		font_scale: Math.min(1.5, Math.max(0.75, fontScale)),
		definition_scale: Math.min(1.5, Math.max(0.5, definitionScale)),
		sentence_coloring: coloring,
		sentence_underlines: { ...underlines }
	});
}

export const setMpvPath = (path: string) => patchSettings({ mpv_path: path });

export const miningMode = derived(settings, ($s) => $s?.mining_mode ?? 'asbplayer');
/** After the backend switched modes, which saved the setting itself. */
export const mirrorMiningMode = (mode: ipc.MiningMode) =>
	settings.update((s) => s && { ...s, mining_mode: mode });
export const setAutoReview = (on: boolean) =>
	get(settings)?.auto_review === on ? Promise.resolve(true) : patchSettings({ auto_review: on });

export const setTableColumns = (columns: { id: string; visible: boolean }[]) =>
	patchSettings({ table_columns: columns.map((c) => ({ ...c })) });

export const setAsbplayerFollowNewMedia = (on: boolean) =>
	patchSettings({ asbplayer_follow_new_media: on });
export const setAsbplayerFollowActiveTab = (on: boolean) =>
	patchSettings({ asbplayer_follow_active_tab: on });

export const setAutoMine = (prefs: ipc.AutoMine) =>
	patchSettings({
		auto_mine: {
			stop: prefs.stop,
			limit: Math.min(50, Math.max(1, Math.round(prefs.limit) || 1)),
			min_score: Math.round(prefs.min_score) || 0,
			max_cards: prefs.max_cards === null ? null : Math.max(1, Math.round(prefs.max_cards) || 1),
			pos_points: { ...prefs.pos_points },
			jlpt_points: { ...prefs.jlpt_points },
			skip: { ...prefs.skip },
			warn_mined_cards:
				prefs.warn_mined_cards === null
					? null
					: Math.max(1, Math.round(prefs.warn_mined_cards) || 1)
		}
	});

export const setPoolMine = (pool: ipc.PoolMine) =>
	patchSettings({
		pool: {
			roots: [...pool.roots],
			excluded: [...pool.excluded],
			skip_mined_cards:
				pool.skip_mined_cards === null ? null : Math.max(1, Math.round(pool.skip_mined_cards) || 1),
			max_cards: pool.max_cards === null ? null : Math.max(1, Math.round(pool.max_cards) || 1)
		}
	});

export const setTermOptions = (options: ipc.TermOptions) =>
	patchSettings({ term_options: { ...options } });

export const saveShowMatching = (key: string, matching: boolean) =>
	patchSettings({ tmdb_api_key: key.trim(), tmdb_matching: matching });

export const setAsbplayerPollSecs = (secs: number) =>
	patchSettings({ asbplayer_poll_secs: Math.max(1, Math.round(secs) || 1) });

/** Persists the port AND restarts a running server on it. */
export async function saveWebsocketPort(port: number): Promise<boolean> {
	try {
		await ipc.setWebsocketPort(port);
		const s = get(settings);
		if (s) settings.set({ ...s, websocket_settings: { ...s.websocket_settings, port } });
		return true;
	} catch (err) {
		lastError.set({
			title: 'WebSocket Server',
			message: 'Failed to apply the new port',
			detail: String(err)
		});
		return false;
	}
}

export async function saveAnkiSettings(
	mappings: Record<string, ipc.FieldMapping>,
	interval: number,
	yomitanUrl: string,
	connection: ipc.AnkiConnectionSettings
): Promise<void> {
	const current = get(settings);
	if (!current) throw new Error('Settings are still loading');
	const patch = {
		anki_model_mappings: mappings,
		anki_interval: interval,
		yomitan_url: yomitanUrl,
		anki_connection: { ...connection }
	};
	await ipc.saveSettings({ ...current, ...patch });
	settings.update((s) => (s ? { ...s, ...patch } : s));
	void refreshMinedState(true);
}

export const saveLocalMedia = (format: ipc.MediaFormat, ffmpegPath: string) =>
	patchSettings({ media_format: { ...format }, ffmpeg_path: ffmpegPath });

export const saveJlptFilters = (filters: Record<string, boolean>) =>
	patchSettings({ jlpt_filters: { ...filters } });

export const saveFreqFilter = (f: FreqFilterState) =>
	patchSettings({
		freq_filter_min: f.min > f.lo ? Math.round(f.min) : null,
		freq_filter_max: f.max < f.hi ? Math.round(f.max) : null,
		freq_include_unknown: f.includeUnknown
	});

export const saveTextFilters = (
	presets: Record<string, boolean>,
	filters: ipc.TextFilterSetting[]
) =>
	patchSettings({
		text_filter_presets: { ...presets },
		text_filters: filters.map((f) => ({ ...f }))
	});

/** Saving both persists the defaults and applies them to the live table. */
export async function savePosFilters(filters: Record<string, boolean>): Promise<boolean> {
	try {
		if (!(await patchSettings({ pos_filters: { ...filters } }))) return false;
		posEnabled.set({ ...filters });
		return true;
	} catch (err) {
		lastError.set({
			title: 'POS Filters',
			message: 'Failed to save settings',
			detail: String(err)
		});
		return false;
	}
}
