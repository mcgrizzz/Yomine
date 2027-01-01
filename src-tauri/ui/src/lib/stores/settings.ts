import { autoSkipKinds, showAutoSkipped, showPossibleKnownMatches } from './knowledgeView';

import { derived, get, writable, type Writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { lastError } from './ui';
import { type FreqFilterState, posEnabled } from './controls';
import { refreshMinedState } from './mining';

type Patch = Partial<ipc.SettingsData>;
type Change = (current: ipc.SettingsData) => Patch;

const shown = writable<ipc.SettingsData | null>(null);
let committed: ipc.SettingsData | null = null;
let unsaved: { change: Change }[] = [];

const show = () =>
	shown.set(committed && unsaved.reduce((s, { change }) => ({ ...s, ...change(s) }), committed));

/** The saved settings with the changes still being saved on top. `set` and `update` are for what
 * the backend has already saved, and don't save anything. */
export const settings: Writable<ipc.SettingsData | null> = {
	subscribe: shown.subscribe,
	set(value) {
		committed = value;
		show();
	},
	update(change) {
		settings.set(change(committed));
	}
};
export const defaultSettings = writable<ipc.SettingsData | null>(null);
settings.subscribe((s) => {
	showPossibleKnownMatches.set(s?.show_possible_known_matches ?? true);
	showAutoSkipped.set(s?.show_auto_skipped ?? false);
	autoSkipKinds.set(s?.auto_mine.skip);
});
export const setShowPossibleKnownMatches = (show: boolean) =>
	patchSettings({ show_possible_known_matches: show });
export const setShowAutoSkipped = (show: boolean) => patchSettings({ show_auto_skipped: show });

let saving: Promise<unknown> = Promise.resolve();

function inTurn<T>(save: () => Promise<T>): Promise<T> {
	const turn = saving.then(save);
	saving = turn.catch(() => {});
	return turn;
}

/** Saves in turn, so each change starts from what the last one left. */
async function saveChange(change: Change): Promise<void> {
	const entry = { change };
	unsaved.push(entry);
	show();
	try {
		await inTurn(async () => {
			if (!committed) throw new Error('Settings are still loading');
			const patch = change(committed);
			// The settings-changed event can bring this change in before the save returns.
			entry.change = () => patch;
			await ipc.saveSettings(patch);
			committed = { ...committed, ...patch };
		});
	} finally {
		unsaved = unsaved.filter((e) => e !== entry);
		show();
	}
}

async function patchSettings(patch: Patch | Change): Promise<boolean> {
	if (!get(settings)) return false;
	try {
		await saveChange(typeof patch === 'function' ? patch : () => patch);
		return true;
	} catch (err) {
		lastError.set({ title: 'Settings', message: 'Failed to save settings', detail: String(err) });
		return false;
	}
}

export const setDarkMode = (on: boolean) => patchSettings({ dark_mode: on });

export const setPreferredTheme = (slot: 'dark' | 'light', id: string) =>
	patchSettings(
		slot === 'dark' ? { theme_dark: id, dark_mode: true } : { theme_light: id, dark_mode: false }
	);

export const setThemeSlots = (slots: { theme_dark?: string; theme_light?: string }) =>
	patchSettings(slots);

export async function toggleSerifFont(): Promise<void> {
	await patchSettings((s) => ({ use_serif_font: !s.use_serif_font }));
}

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

const orNull = (cards: number | null) =>
	cards === null ? null : Math.max(1, Math.round(cards) || 1);

export const setAutoMine = (prefs: ipc.AutoMine) =>
	patchSettings({
		auto_mine: {
			stop: prefs.stop,
			limit: Math.min(50, Math.max(1, Math.round(prefs.limit) || 1)),
			min_score: Math.round(prefs.min_score) || 0,
			max_cards: orNull(prefs.max_cards),
			pos_points: { ...prefs.pos_points },
			jlpt_points: { ...prefs.jlpt_points },
			skip: { ...prefs.skip },
			warn_mined_cards: orNull(prefs.warn_mined_cards)
		}
	});

export const setPoolMine = (change: (pool: ipc.PoolMine) => ipc.PoolMine): Promise<boolean> =>
	patchSettings((s) => {
		const pool = change(s.pool);
		return {
			pool: {
				roots: [...pool.roots],
				excluded: [...pool.excluded],
				skip_mined_cards: orNull(pool.skip_mined_cards),
				max_cards: orNull(pool.max_cards),
				pick_mode: pool.pick_mode
			}
		};
	});

export const setLibraryGroups = (
	change: (groups: ipc.LibraryGroup[]) => ipc.LibraryGroup[]
): Promise<boolean> => patchSettings((s) => ({ library_groups: change(s.library_groups) }));

export const setTermOptions = (options: ipc.TermOptions) =>
	patchSettings({ term_options: { ...options } });

export const saveShowMatching = (key: string, matching: boolean) =>
	patchSettings({ tmdb_api_key: key.trim(), tmdb_matching: matching });

export const setAsbplayerPollSecs = (secs: number) =>
	patchSettings({ asbplayer_poll_secs: Math.max(1, Math.round(secs) || 1) });

export async function saveWebsocketPort(port: number): Promise<boolean> {
	try {
		await inTurn(async () => {
			await ipc.setWebsocketPort(port);
			settings.update((s) => s && { ...s, websocket_settings: { ...s.websocket_settings, port } });
		});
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
	const patch = {
		anki_model_mappings: mappings,
		anki_interval: interval,
		yomitan_url: yomitanUrl,
		anki_connection: { ...connection }
	};
	await saveChange(() => patch);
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
