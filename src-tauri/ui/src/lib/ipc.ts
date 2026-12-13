// Typed IPC layer: thin wrappers over Tauri `invoke` / `listen` / `Channel`,
// plus the wire types that cross the boundary (data-model.md). This is the only
// module that imports `@tauri-apps/api`; everything else talks to these helpers.

import { invoke, Channel } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';

// ---------------------------------------------------------------------------
// Wire types (mirror specs/001-tauri-port/data-model.md)
// ---------------------------------------------------------------------------

/** POS variant key (`POS::as_key()`), e.g. "Noun", "Verb". */
export type Pos = string;

export type JlptLevel = 'N5' | 'N4' | 'N3' | 'N2' | 'N1';

export interface AutoSkip {
	spelling_in_anki: boolean;
	speaker_name: boolean;
	grammar: boolean;
	kanji_fragment: boolean;
	english_loanword: boolean;
	made_in_japan_loanword: boolean;
	other_loanword: boolean;
}

export interface Term {
	possible_known_match?: string | null;
	/** Why auto mode passes over this term (`AutoSkip` in core/models.rs). */
	auto_skip?: AutoSkip;
	id: number;
	lemma_form: string;
	lemma_reading: string;
	surface_form: string;
	surface_reading: string;
	is_kana: boolean;
	part_of_speech: Pos;
	/** dictionary id → rank; includes the combined `"HARMONIC"` key. */
	frequencies: Record<string, number>;
	full_segment: string;
	full_segment_reading: string;
	/** (sentence_id, start_index) pairs. */
	sentence_references: [number, number][];
	comprehension: number;
	/** `null` when the lemma isn't in the JLPT corpus. */
	jlpt_level: JlptLevel | null;
	/** UniDic's 語彙素 for this occurrence, picked in context (かく in 恥をかく is 掻く). */
	lexeme?: string | null;
}

export interface SegmentDto {
	/** Pre-sliced surface text for this span. */
	surface: string;
	/** Reading in hiragana (furigana). */
	reading: string;
	pos: Pos;
	/** UTF-8 byte offsets into the sentence text (for the term-overlap test). */
	start: number;
	end: number;
	/** Covering term's Anki state for underline coloring (issue #94);
	 * `null` when no extracted term covers the segment. */
	knowledge: SegmentKnowledge | null;
}

/** Mirrors `SegmentKnowledge` (dto.rs): worst state over overlapping terms. */
export type SegmentKnowledge = 'unknown' | 'new' | 'young' | 'mature';

export interface TimeStampDto {
	start_secs: number;
	end_secs: number;
	start_label: string;
	end_label: string;
}

export interface SentenceDto {
	id: number;
	source_id: number;
	text: string;
	segments: SegmentDto[];
	timestamp: TimeStampDto | null;
	comprehension: number;
}

export type SourceFileType = 'SRT' | 'SSA' | 'TXT' | 'EPUB' | { Other: string };

export interface SourceFile {
	id: number;
	source: string | null;
	file_type: SourceFileType;
	title: string;
	creator: string | null;
	original_file: string;
	/** Selected part ids from the EPUB chapter picker; `null` = whole book. */
	epub_chapters: number[] | null;
	/** The picker's selection summary, rendered beside the title. */
	epub_label: string | null;
}

export interface FileLoadResult {
	source_file: SourceFile;
	terms: Term[];
	sentences: SentenceDto[];
	file_comprehension: number;
	/** Whether Anki filtering removed any terms — gates the per-sentence
	 * comprehension indicator (egui's `anki_filtered_terms.is_empty()` check). */
	anki_filter_active: boolean;
	/** Total terms before filtering, for the "shown / known / total" summary. */
	total_terms: number;
	/** Terms hidden by the ignore list — the known-count hover breakdown. */
	ignored_terms: number;
	batch_source: BatchSource;
	/** The video paired with this file, which local mining cuts media from. */
	local_video: string | null;
	/** When opened as a video: the subtitles it could load, and the id of the loaded one. */
	subtitle_tracks: SubtitleChoice[];
	subtitle_track: string | null;
	/** The file's cards in Anki, Yomine's and those found mined outside it. */
	mined_before: MinedBefore | null;
}

/** The live notes from a file (`anki::mined`). */
export interface MinedBefore {
	notes: number;
	/** The newest note's id, its creation time in ms. */
	last_note: number;
}

/** A subtitle file beside a video, or a track embedded in it (`media::subtitles`). */
export interface SubtitleChoice {
	id: string;
	label: string;
	language: string | null;
	lines: number;
	/** `null` for a track that can't be loaded, with the reason in `unusable`. */
	path: string | null;
	unusable: string | null;
}

/** A previously-opened file for the landing state (mirrors `RecentFileEntry`). */
export interface RecentFileEntry {
	file_path: string;
	title: string;
	/** e.g. the EPUB chapter selection last mined. */
	subtitle: string | null;
	creator: string | null;
	/** RFC3339 timestamp. */
	last_opened: string;
	file_size: number | null;
	term_count: number | null;
	/** The mining mode it was loaded in; `null` for a book, which either mode lists. */
	mode: MiningMode | null;
	/** The show or film its source is matched to. */
	media: Media | null;
}

export interface PosInfo {
	key: string;
	display_name: string;
}

// ---- Frequency analyzer -----------------------------------------

/** Per-file analysis progress streamed over a `Channel` while `start_analysis`
 * runs (data-model.md). `current_file` is 1-based; `eta_secs` is the smoothed
 * remaining-time estimate (`null` until the first byte lands). */
export interface AnalysisProgressDto {
	total_files: number;
	current_file: number;
	message: string;
	total_bytes: number;
	bytes_processed: number;
	eta_secs: number | null;
}

/** One row of the frequency-analysis preview (`term`/`reading` are the lemma +
 * its reading, `null` reading for pure kana; `frequency`/`count` are the corpus
 * count). */
export interface AnalysisPreviewEntry {
	term: string;
	reading: string | null;
	frequency: number;
	count: number;
}

/** The results preview returned by `start_analysis`: top `PREVIEW_LIMIT` entries
 * by frequency, plus the full unique-lemma `total` before the cap. */
export interface AnalysisPreview {
	entries: AnalysisPreviewEntry[];
	/** The lowest-frequency slice (last ≤PREVIEW_LIMIT of the same desc list),
	 * for the Top 250 / Bottom 250 radio. */
	bottom: AnalysisPreviewEntry[];
	total: number;
}

/** Export metadata + format flags (mirrors `tools::analysis::ExportOptions`).
 * Empty metadata strings map to `None` backend-side. */
export interface ExportOptions {
	dict_name: string;
	dict_author: string;
	dict_url: string;
	dict_description: string;
	revision_prefix: string;
	export_yomitan: boolean;
	export_csv: boolean;
	pretty_json: boolean;
	exclude_hapax: boolean;
}

/** `ExportOptions::default()` — Yomitan on, everything else off/empty. */
export function defaultExportOptions(): ExportOptions {
	return {
		dict_name: 'custom_frequency',
		dict_author: '',
		dict_url: '',
		dict_description: '',
		revision_prefix: '',
		export_yomitan: true,
		export_csv: false,
		pretty_json: false,
		exclude_hapax: false
	};
}

export interface FieldMapping {
	term_field: string;
	reading_field: string;
	/** Sentence field for already-mined detection (issue #3); optional. */
	sentence_field?: string | null;
	/** Where local mining writes the sentence audio and screenshot. */
	sentence_audio_field?: string | null;
	picture_field?: string | null;
	/** Where local mining writes what a card was mined from: `null` until it's chosen, which
	 * uses a known note type's field, and `''` when the user chose none. */
	source_field?: string | null;
}

/** A note type with its fields (`core::settings::AnkiModelInfo`). `sample_note`
 * is `null` from `list_anki_models`; it is fetched lazily per model. */
export interface AnkiModelInfo {
	name: string;
	fields: string[];
	sample_note: Record<string, string> | null;
}

/** A model's sample note + the engine's field guesses. */
export interface SampleNote {
	sample_note: Record<string, string> | null;
	guessed_term: string | null;
	guessed_reading: string | null;
	guessed_sentence: string | null;
	guessed_sentence_audio: string | null;
	guessed_picture: string | null;
	guessed_source: string | null;
	/** A known note type ("Lapis") the guesses came from. */
	detected: string | null;
	fields_differ: boolean;
}

/** Where mined cards get their audio and screenshot: cut from the paired video, or
 * recorded by asbplayer. */
export type MiningMode = 'local' | 'asbplayer';

/** How local mining encodes media (`media::clip::MediaFormat`). */
export interface MediaFormat {
	audio: 'mp3' | 'opus';
	image: 'jpeg' | 'png';
	pad_start_ms: number;
	pad_end_ms: number;
	/** 0 means no limit. */
	max_width: number;
	max_height: number;
}

export interface FrequencyDictionarySetting {
	weight: number;
	enabled: boolean;
	hidden: boolean;
}

/** Mirrors `SentenceColoring` (core/settings.rs, serde lowercase). */
export type SentenceColoring = 'knowledge' | 'none';

/** Mirrors `UnderlineToggles` (core/settings.rs): per-state underline visibility. */
export type UnderlineToggles = Record<SegmentKnowledge, boolean>;

export interface AnkiConnectionSettings {
	host: string;
	port: number;
	api_key: string;
}

/** Auto mode's card limit and pick preferences. Points are keyed by POS key and JLPT level. */
export interface AutoMine {
	/** `count` stops after `limit` cards; `min_score` once no term left scores `min_score`. */
	stop: 'count' | 'min_score';
	limit: number;
	min_score: number;
	/** Null mines every term above `min_score`. */
	max_cards: number | null;
	pos_points: Record<string, number>;
	jlpt_points: Record<string, number>;
	/** Which `auto_skip` reasons make auto mode pass over a term; `spelling_in_anki` always does. */
	skip: Record<Exclude<keyof AutoSkip, 'spelling_in_anki'>, boolean>;
	/** Cards a video must already have in Anki to be asked or told about; null never. */
	warn_mined_cards: number | null;
}

/** Pool mining's folders and limits. */
export interface PoolMine {
	/** Folders whose videos, at any depth, make up the pool. */
	roots: string[];
	/** Folders under `roots` left out, with everything under them. */
	excluded: string[];
	/** Leaves out a video with this many cards in Anki or more; null keeps every one. */
	skip_mined_cards: number | null;
	/** Most cards from one pool, however many videos; null has no cap. */
	max_cards: number | null;
}

export interface SettingsData {
	anki_model_mappings: Record<string, FieldMapping>;
	anki_connection: AnkiConnectionSettings;
	anki_interval: number;
	websocket_settings: { port: number };
	frequency_weights: Record<string, FrequencyDictionarySetting>;
	pos_filters: Record<string, boolean>;
	show_possible_known_matches: boolean;
	/** JLPT chip key (N5..N1, 'none') → enabled; missing = enabled. */
	jlpt_filters: Record<string, boolean>;
	/** Absolute harmonic ranks; null = not narrowed (full range). */
	freq_filter_min: number | null;
	freq_filter_max: number | null;
	freq_include_unknown: boolean;
	use_serif_font: boolean;
	/** Which preferred theme slot is active (`theme_dark` vs `theme_light`). */
	dark_mode: boolean;
	theme_dark: string;
	theme_light: string;
	/** Follow mode (issue #105): auto-load NEW subtitled videos asbplayer binds. */
	asbplayer_follow_new_media: boolean;
	/** Follow mode (issue #105): switch to asbplayer's active subtitled tab. */
	asbplayer_follow_active_tab: boolean;
	/** Follow-mode poll cadence in seconds (≥1). */
	asbplayer_poll_secs: number;
	auto_mine: AutoMine;
	pool: PoolMine;
	/** Restores Review at startup; Mine comes back as Review. */
	auto_review: boolean;
	/** Whole-UI scale factor (1.0 = 100%), applied as CSS zoom on the root. */
	font_scale: number;
	/** Definition popover scale factor (issue #113), independent of font_scale. */
	definition_scale: number;
	/** yomitan-api base URL (one-click mining, issue #105). */
	yomitan_url: string;
	/** Path or command name of the mpv executable (issue #89). */
	mpv_path: string;
	/** How sentence segments are colored in the term table (issue #94). */
	sentence_coloring: SentenceColoring;
	/** Which underline states are shown in knowledge mode. */
	sentence_underlines: UnderlineToggles;
	/** JLPT level tags in the term table (issue #112); filtering is unaffected. */
	show_jlpt_tags: boolean;
	/** Term-table column order/visibility (issue #122); empty = built-in layout. */
	table_columns: { id: string; visible: boolean }[];
	/** Custom regex text filters (issue #92), applied in order. */
	text_filters: TextFilterSetting[];
	/** Preset id → enabled; missing = off. */
	text_filter_presets: Record<string, boolean>;
	mining_mode: MiningMode;
	media_format: MediaFormat;
	/** Empty finds ffmpeg on PATH or uses the downloaded copy. */
	ffmpeg_path: string;
	tmdb_api_key: string;
	/** Whether loaded files are matched by name on their own, which sends the names to TMDB. */
	tmdb_matching: boolean;
	term_options: TermOptions;
}

/** Mining options that change which terms the engine produces (`TermOptions` in core/settings.rs). */
export interface TermOptions {
	/** A noun + する is the verb (勉強する), not the noun (勉強). */
	suru_as_verb: boolean;
	/** A noun keeps a prefix or suffix JMdict doesn't list it with (騎士達, not 騎士). */
	keep_affixed_nouns: boolean;
	/** Build expressions that conjugate like a verb or adjective (気が引ける, ほうがいい). */
	verb_phrases: boolean;
	/** Build other expressions (これから, 目の前). */
	other_phrases: boolean;
	/** A potential verb JMdict lists is its own term (読める, not 読む). */
	potential_forms: boolean;
	/** A causative verb JMdict lists is its own term (驚かせる, not 驚く). */
	causative_forms: boolean;
	/** A passive verb JMdict lists is its own term (思われる, not 思う). */
	passive_forms: boolean;
}

export interface TextFilterSetting {
	pattern: string;
	replacement: string;
	enabled: boolean;
}

/** Mirrors `UserTheme` (core/settings.rs); colors keyed by `TOKENS` (lib/themes.ts). */
export interface UserTheme {
	name: string;
	dark: boolean;
	colors: Record<string, string>;
}

export interface FilterPreset {
	id: string;
	label: string;
	description: string;
}

/** Aggregated setup readiness for the checklist/banner (`get_setup_status`).
 * Each field mirrors a `check_*` in egui's `setup_checklist_modal.rs`. */
export interface SetupStatus {
	tools_loaded: boolean;
	anki_connected: boolean;
	has_field_mapping: boolean;
	has_frequency_dict: boolean;
	/** Loaded dictionary count: ≥1 → item 2 (default) complete, >1 → item 6 (additional). */
	frequency_dict_count: number;
	/** asbplayer connected, or ffmpeg found in local mode. */
	media_ready: boolean;
	/** yomitan-api reachable (optional item — enables one-click mining). */
	yomitan_connected: boolean;
}

export interface BandStats {
	coverage: number;
	comprehension: number;
	total: number;
}

export interface KnowledgeSummary {
	jlpt: { level: string; stats: BandStats }[];
	frequency: { label: string; stats: BandStats }[];
	/** Rank up to which auto mode gives full frequency points; only ever grows. */
	horizon?: number | null;
}

// ---- Event payloads (contracts/events.md) ----

export interface LoadingMessage {
	message: string | null;
}

/** Serde-tagged: `"loading"` | `"ready"` | `{ error: string }`. */
export type LanguageToolsStatus = 'loading' | 'ready' | { error: string };

export interface AnkiStatus {
	connected: boolean;
	fetching: boolean;
}

export interface PlayerStatus {
	mpv_connected: boolean;
	ws_clients: number;
	/** The mining mode the player manager is running. */
	mode: MiningMode;
	/** WebSocket server state — drives the asbplayer dot's sub-states. */
	server_state: 'running' | 'starting' | 'error' | 'stopped';
	/** Error message when `server_state === 'error'`, else null. */
	server_error: string | null;
	/** Start-seconds the player acknowledged seeking to this session —
	 * timestamp buttons matching an entry show egui's 👁 confirmed state. */
	confirmed_timestamps: number[];
}

export interface ErrorPayload {
	title: string;
	message: string;
	detail: string | null;
}

/** `export-complete` payload. */
export interface ExportCompletePayload {
	ok: boolean;
	message: string;
}

// ---------------------------------------------------------------------------
// Commands (only those registered in the backend invoke_handler)
// ---------------------------------------------------------------------------

/** Load tokenizer + freq dicts + ignore list; streams progress over `onProgress`. */
export async function loadLanguageTools(onProgress: (msg: LoadingMessage) => void): Promise<void> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	await invoke('load_language_tools', { progress: channel });
}

export function getPosCatalog(): Promise<PosInfo[]> {
	return invoke('get_pos_catalog');
}

export function getSettings(): Promise<SettingsData> {
	return invoke('get_settings');
}

export function getDefaultSettings(): Promise<SettingsData> {
	return invoke('get_default_settings');
}

export function saveSettings(settings: SettingsData): Promise<void> {
	return invoke('save_settings', { settings });
}

export interface Profile {
	slug: string;
	display_name: string;
	active: boolean;
}

export interface ProfileList {
	profiles: Profile[];
}

export function listProfiles(): Promise<ProfileList> {
	return invoke('list_profiles');
}

/** Creates the profile and makes it active. */
export function createProfile(name: string): Promise<{ requires_relaunch: boolean }> {
	return invoke('create_profile', { name });
}

/** Copies the source profile's state, then makes the copy active. */
export function copyProfile(slug: string, name: string): Promise<{ requires_relaunch: boolean }> {
	return invoke('copy_profile', { slug, name });
}

export function switchProfile(slug: string): Promise<{ requires_relaunch: boolean }> {
	return invoke('switch_profile', { slug });
}

export function renameProfile(slug: string, name: string): Promise<void> {
	return invoke('rename_profile', { slug, name });
}

export function deleteProfile(slug: string): Promise<{ requires_relaunch: boolean }> {
	return invoke('delete_profile', { slug });
}

/** The theme library lives outside `settings.json`; the active slots stay in it. */
export function getUserThemes(): Promise<UserTheme[]> {
	return invoke('get_user_themes');
}

export function saveUserThemes(themes: UserTheme[]): Promise<void> {
	return invoke('save_user_themes', { themes });
}

/** Native open dialog; resolves to the chosen paths, empty if cancelled. */
export function openFileDialog(): Promise<string[]> {
	return invoke('open_file_dialog');
}

export function openFolderDialog(): Promise<string | null> {
	return invoke('open_folder_dialog');
}

/** A queued video, with the show and episode (`S01E05`) its file name gives, if any. */
export interface QueuedVideo {
	path: string;
	show: string | null;
	episode: string | null;
}

/** The videos among `paths`, folders expanded to their top-level videos, in play order. */
export function listVideos(paths: string[]): Promise<QueuedVideo[]> {
	return invoke('list_videos', { paths });
}

export interface PoolVideo extends QueuedVideo {
	/** A Japanese or untagged subtitle file sits beside it. Without one, reading it looks for
	 * an embedded track. */
	subtitles_beside: boolean;
	/** Without a subtitle file beside it: whether it holds a Japanese or untagged text track,
	 * once probed; null when that couldn't be checked. */
	subtitles_inside?: boolean | null;
}

export type ScanEvent =
	| ({ kind: 'folder' } & PoolFolder)
	| { kind: 'listed' }
	| { kind: 'probed'; path: string; inside: boolean | null };

export interface PoolFolder {
	path: string;
	videos: PoolVideo[];
}

/** Runs `command` with `channel` as `name`, resolving on its last message, `done`: a large
 * message can arrive after the command returns. */
function streamed<T>(
	command: string,
	args: Record<string, unknown>,
	name: string,
	onMessage: (message: T) => void
): Promise<void> {
	return new Promise((resolve, reject) => {
		const channel = new Channel<T | { kind: 'done' }>();
		channel.onmessage = (m) =>
			(m as { kind?: string }).kind === 'done' ? resolve() : onMessage(m as T);
		invoke(command, { ...args, [name]: channel }).catch(reject);
	});
}

/** The folders under each of `roots` that hold videos, each sent once read, then the probes of
 * the videos without a subtitle file beside them; resolves once the last is probed. */
export function scanPoolFolders(
	roots: string[],
	excluded: string[],
	onEvent: (event: ScanEvent) => void
): Promise<void> {
	return streamed('scan_pool_folders', { roots, excluded }, 'folders', onEvent);
}

/** A video read for the pool: what opening it would show, without opening it. */
export interface PoolFile {
	path: string;
	title: string;
	batch_source: BatchSource;
	terms: Term[];
	sentences: SentenceDto[];
	mined_before: MinedBefore | null;
	steps: Steps;
}

/** Each step's name and how long it took in ms, in the order they ran. */
export type Steps = [string, number][];

export type PoolEvent =
	| ({ kind: 'read' } & PoolFile)
	| { kind: 'failed'; path: string; message: string; no_subtitles: boolean };

/** Reads each video the way opening it would, without opening it; resolves once all are
 * read or `stopPoolAnalysis` is called. */
export function analyzePool(paths: string[], onFile: (event: PoolEvent) => void): Promise<void> {
	return streamed('analyze_pool', { paths }, 'files', onFile);
}

export function stopPoolAnalysis(): Promise<void> {
	return invoke('stop_pool_analysis');
}

export function savePoolTimings(started: number, report: unknown): Promise<void> {
	return invoke('save_pool_timings', { started, report });
}

/** One selectable chapter slice; `id` is what `processFile` takes back, `seen` = mined before. */
export interface EpubPart {
	id: number;
	char_count: number;
	seen: boolean;
}

/** One ToC chapter; oversized chapters carry more than one part. */
export interface EpubChapter {
	title: string;
	char_count: number;
	parts: EpubPart[];
}

export interface EpubBook {
	title: string;
	chapters: EpubChapter[];
}

/** Book title + chapters for the EPUB chapter-picker modal. */
export function getEpubChapters(path: string): Promise<EpubBook> {
	return invoke('get_epub_chapters', { path });
}

/** Video picker for the MPV launcher (issue #89). */
export function openVideoDialog(): Promise<string | null> {
	return invoke('open_video_dialog');
}

/** Pairs a video with the loaded file (`null` unpairs); returns the updated result. */
export function pairVideo(path: string | null): Promise<FileLoadResult | null> {
	return invoke('pair_video', { path });
}

/** Executable picker for the "Locate mpv…" flow (issue #89). */
export function openExecutableDialog(): Promise<string | null> {
	return invoke('open_executable_dialog');
}

/** Parse + segment + filter a file; streams progress; returns the minable terms.
 * `epubChapters` = selected part ids for EPUBs (`null` = whole book);
 * `epubLabel` = the picker's human-readable selection summary. */
/** Loads a video's subtitles with the video paired; `track` picks one by id. */
export async function openVideo(
	path: string,
	track: string | null,
	onProgress: (msg: LoadingMessage) => void
): Promise<FileLoadResult> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('open_video', { path, track, progress: channel });
}

export async function processFile(
	path: string,
	onProgress: (msg: LoadingMessage) => void,
	epubChapters: number[] | null = null,
	epubLabel: string | null = null
): Promise<FileLoadResult> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('process_file', { path, epubChapters, epubLabel, progress: channel });
}

/** The currently loaded file, or `null` if none. */
export function getTerms(): Promise<FileLoadResult | null> {
	return invoke('get_terms');
}

/** Reapply ignore + live Anki filters (egui's 🔄 / F5 / Cmd+R). The updated
 * file arrives via the `terms-refreshed` event; no-op when nothing is loaded. */
export function refreshTerms(): Promise<void> {
	return invoke('refresh_terms');
}

export async function reloadCurrentFile(
	onProgress: (msg: LoadingMessage) => void
): Promise<FileLoadResult> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('reload_current_file', { progress: channel });
}

export function getTextFilterPresets(): Promise<FilterPreset[]> {
	return invoke('get_text_filter_presets');
}

export function testTextFilters(
	presets: Record<string, boolean>,
	filters: TextFilterSetting[],
	sample: string
): Promise<string> {
	return invoke('test_text_filters', { presets, filters, sample });
}

/** Recently-opened files (existing paths only), most-recent first. */
export function getRecentFiles(): Promise<RecentFileEntry[]> {
	return invoke('get_recent_files');
}

/** The file loaded afterwards: the one kept for `mode` when `restore`, else none. */
export function switchMiningMode(
	mode: MiningMode,
	restore: boolean
): Promise<FileLoadResult | null> {
	return invoke('switch_mining_mode', { mode, restore });
}

/** The ignore list's lemma forms, newest first. */
export function getIgnoreList(): Promise<string[]> {
	return invoke('get_ignore_list');
}

/** Add a lemma to the ignore list (persists). Does not re-filter — the term stays
 * greyed-in-place until the next refresh. */
export function addToIgnoreList(lemma: string): Promise<void> {
	return invoke('add_to_ignore_list', { lemma });
}

/** Remove a lemma from the ignore list (persists). Does not re-filter; the term just
 * stops being greyed. */
export function removeFromIgnoreList(lemma: string): Promise<void> {
	return invoke('remove_from_ignore_list', { lemma });
}

/** The persisted ignore-file shape (a `.txt` of terms + an enabled toggle). */
export interface IgnoreFile {
	path: string;
	enabled: boolean;
}

/** A file pill in the modal: the persisted shape plus display-only metadata. */
export interface IgnoreFileView extends IgnoreFile {
	exists: boolean;
	term_count: number;
}

/** Full ignore-list state that hydrates the modal. */
export interface IgnoreListView {
	terms: string[];
	files: IgnoreFileView[];
}

/** Manual terms + file pills (with `exists`/`term_count`) for the modal. */
export function getIgnoreListFull(): Promise<IgnoreListView> {
	return invoke('get_ignore_list_full');
}

/** Native `.txt` open dialog; returns a staged file pill, or `null` if cancelled. */
export function importIgnoreFile(): Promise<IgnoreFileView | null> {
	return invoke('import_ignore_file');
}

/** Re-read a file's `exists`/`term_count` for display (preserve the staged `enabled`). */
export function refreshIgnoreFile(path: string): Promise<IgnoreFileView> {
	return invoke('refresh_ignore_file', { path });
}

/** Persist staged terms + files and re-filter; returns the updated file, or `null` if none loaded. */
export function saveIgnoreList(
	terms: string[],
	files: IgnoreFile[]
): Promise<FileLoadResult | null> {
	return invoke('save_ignore_list', { terms, files });
}

/** The built-in default ignored terms (for "Restore Default"). */
export function getDefaultIgnoredTerms(): Promise<string[]> {
	return invoke('get_default_ignored_terms');
}

/** Native `.txt` save dialog; writes the staged terms, returns the path or `null`. */
export function exportIgnoreList(terms: string[]): Promise<string | null> {
	return invoke('export_ignore_list', { terms });
}

/** Open the app data directory in the OS file explorer (File → Open Data Folder). */
export function openDataFolder(): Promise<void> {
	return invoke('open_data_folder');
}

/** Open (or focus) the floating Themes window. */
export function openThemesWindow(): Promise<void> {
	return invoke('open_themes_window');
}

/** Save-dialog + write a theme JSON export; false = user cancelled. */
export function exportThemeFile(name: string, json: string): Promise<boolean> {
	return invoke('export_theme_file', { name, json });
}

/** Open-dialog + read a theme JSON file; null = user cancelled. */
export function importThemeFile(): Promise<string | null> {
	return invoke('import_theme_file');
}

/** Seek the connected player (mpv or asbplayer) to a sentence timestamp. */
export function seekTimestamp(seconds: number, label: string): Promise<void> {
	return invoke('seek_timestamp', { seconds, label });
}

/** `not_found` = the mpv executable is missing; drives "Locate mpv…" (issue #89). */
export type MpvLaunchOutcome = 'launched' | 'not_found';

/** Launch mpv on the IPC endpoint the app polls; detection connects within ~1s. */
export function launchMpv(
	videoPath: string,
	subtitlePath: string | null = null
): Promise<MpvLaunchOutcome> {
	return invoke('launch_mpv', { videoPath, subtitlePath });
}

/** One subtitle track loaded for a bound media (issue #105). */
export interface SubtitleTrack {
	track_number: number;
	file_name: string;
}

/** Media asbplayer is currently tracking (`get-bound-media`, issue #105). */
export interface BoundMedia {
	id: string;
	/** 'streaming' | 'local'. */
	media_type: string;
	title: string | null;
	favicon_url: string | null;
	/** Empty when no subtitles are loaded for the media. */
	loaded_subtitles: SubtitleTrack[];
	/** Whether the media's tab is the active tab of its window. */
	active: boolean;
}

/** The media asbplayer is tracking, for the "Load from asbplayer" picker
 * (issue #105). Rejects when asbplayer isn't connected or the extension
 * predates `get-bound-media` (v1.20+). */
export function getAsbplayerMedia(): Promise<BoundMedia[]> {
	return invoke('get_asbplayer_media');
}

/** Fetch a media's subtitles from asbplayer and run them through the same
 * pipeline as a file (issue #105). `trackNumbers = null` loads all tracks;
 * `subtitleFileName` names the saved .srt, `title` is only the fallback. */
export async function loadAsbplayerMedia(
	mediaId: string,
	trackNumbers: number[] | null,
	title: string,
	subtitleFileName: string | null,
	onProgress: (msg: LoadingMessage) => void
): Promise<FileLoadResult> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('load_asbplayer_media', {
		mediaId,
		trackNumbers,
		title,
		subtitleFileName,
		progress: channel
	});
}

/** Already-mined state (issue #3); sentences are `normalizeSentence` keys. */
export interface MinedState {
	mined_terms: string[];
	mined_sentences: string[];
}

export interface YomitanStatus {
	reachable: boolean;
	version: string | null;
}

/** Open Anki's browser on recent adds with the mined note's card selected. */
export function openInAnki(noteId: number): Promise<void> {
	return invoke('open_in_anki', { noteId });
}

/** Open Anki's browser on several notes (`guiBrowse nid:a,b,c`). */
export function openNotesInAnki(noteIds: number[]): Promise<void> {
	return invoke('open_notes_in_anki', { noteIds });
}

export interface BatchSource {
	title: string;
	locator: string;
	fingerprint: string;
}

export interface BatchFailure {
	stage: string;
	scope: 'item' | 'shared' | 'unknown' | 'stop';
	message: string;
	fallback: 'without_dictionary_media' | null;
	kind: 'media_unverified' | 'media_fields_unset' | 'transient' | 'part_only' | null;
	/** With `media_fields_unset`: the note type that needs media fields. */
	note_type?: string;
}

export type BatchPart = 'not_requested' | 'skipped' | 'pending' | 'done' | 'failed';

export type BatchOutcome =
	| { status: 'unattempted' | 'attempting' | 'duplicate' }
	| { status: 'failed'; error: BatchFailure }
	| {
			status: 'created';
			note_id: number;
			audio: BatchPart;
			picture: BatchPart;
			error: BatchFailure | null;
	  }
	| { status: 'deleted'; note_id: number };

export interface BatchItem {
	key: string;
	lemma: string;
	surface: string;
	sentence: string;
	timestamp: TimeStampDto | null;
	entry_index: number | null;
	format_name: string | null;
	scan_text: string | null;
	adhoc: boolean;
	mine_media: boolean;
	outcome: BatchOutcome;
}

export interface BatchRecord {
	id: string;
	started_at: number;
	finished_at: number | null;
	/** Time spent mining across its runs, excluding pauses; null for older batches. */
	run_ms: number | null;
	source: BatchSource;
	items: BatchItem[];
	auto: boolean;
}

export interface BatchStep {
	batch: BatchRecord;
	failure: BatchFailure | null;
	/** A screenshot in Anki's media folder (asbplayer). */
	preview_file: string | null;
	/** A `data:` URI of the screenshot just cut (local). */
	preview_image: string | null;
	steps: Steps;
}

export interface BatchUndoResult {
	batch: BatchRecord;
	deleted: number;
	already_gone: number;
	remaining: number;
	/** Auto mode can mine the source again. */
	reopened: boolean;
}

export interface MineOptions {
	record: boolean;
	require_dictionary_media: boolean;
}

/** The entry mining picks when none was chosen, as an index into the scan of `scanText`.
 * `index` is `null` when no entry matches the whole term; `matched` is then the longest start
 * an entry matched. */
export interface DefaultEntry {
	index: number | null;
	matched: string | null;
}

/** `lexeme` is for a term of a file that isn't open; the open file's row gives its own. */
export function getDefaultEntry(
	key: string,
	lemma: string,
	scanText: string | null,
	lexeme: string | null = null
): Promise<DefaultEntry> {
	return invoke('get_default_entry', { key, lemma, scanText, lexeme });
}

/** Cuts these lines' media in the background, for review frames and a batch's record step. */
export function prepareMedia(cues: TimeStampDto[]): Promise<void> {
	return invoke('prepare_media', { cues });
}

/** Cuts the media of a pool's picks ahead, each video's in order, while the pool mines them. */
export function prefetchPoolMedia(videos: [string, TimeStampDto[]][]): Promise<void> {
	return invoke('prefetch_pool_media', { videos });
}

export function stopPoolMedia(): Promise<void> {
	return invoke('stop_pool_media');
}

/** A `data:` URI; null without a paired video or in asbplayer mode. */
export function getLineMedia(cue: TimeStampDto, kind: 'frame' | 'audio'): Promise<string | null> {
	return invoke('get_line_media', { cue, kind });
}

export function setBatchRunning(running: boolean): Promise<void> {
	return invoke('set_batch_running', { running });
}

export function setAutoMode(on: boolean): Promise<void> {
	return invoke('set_auto_mode', { on });
}

export function isMediaProcessed(fingerprint: string): Promise<boolean> {
	return invoke('is_media_processed', { fingerprint });
}

export function markMediaProcessed(fingerprint: string): Promise<void> {
	return invoke('mark_media_processed', { fingerprint });
}

export function getLastBatch(): Promise<BatchRecord | null> {
	return invoke('get_last_batch');
}

export function listBatches(): Promise<BatchRecord[]> {
	return invoke('list_batches');
}

export function createBatch(
	source: BatchSource,
	items: BatchItem[],
	auto: boolean
): Promise<BatchRecord> {
	return invoke('create_batch', { source, items, auto });
}

export function finishBatch(batchId: string, runMs: number): Promise<BatchRecord> {
	return invoke('finish_batch', { batchId, runMs });
}

export function undoBatch(batchId: string): Promise<BatchUndoResult> {
	return invoke('undo_batch', { batchId });
}

export function getMediaPreview(filename: string): Promise<string | null> {
	return invoke('get_media_preview', { filename });
}

/** A show or film on TMDB, and the episode (`catalog::Match`). */
export interface Media {
	work: { kind: 'tv' | 'movie'; tmdb_id: number; title: string; original_title: string };
	season: number | null;
	episode: number | null;
	episode_title: string | null;
}

/** A source's show or film. */
export interface MediaMatch extends Media {
	fingerprint: string;
	/** Linked by its file name, another file with the same episode's text, or the user;
	 * `suggested` is an uncertain match waiting for the user. */
	matched_by: 'name' | 'content' | 'user' | 'suggested';
}

/** A TMDB search result (`catalog::tmdb::Candidate`). */
export interface MediaCandidate {
	id: number;
	title: string;
	original_title: string;
	original_language: string;
	/** `YYYY-MM-DD`, or empty when TMDB has no date. */
	release_date: string;
	genres: string[];
}

/** A TMDB entry the user named (`catalog::Reference`). */
export interface MediaReference {
	kind: 'tv' | 'movie';
	tmdb_id: number;
	season: number | null;
	episode: number | null;
}

export function getMediaMatch(fingerprint: string): Promise<MediaMatch | null> {
	return invoke('get_media_match', { fingerprint });
}

/** The matched sources among these, by fingerprint. */
export function getMediaMatches(fingerprints: string[]): Promise<Record<string, Media>> {
	return invoke('get_media_matches', { fingerprints });
}

/** A TMDB episode (`catalog::tmdb::Episode`). */
export interface TmdbEpisode {
	number: number;
	name: string;
}

/** The season's aired episodes, numbered as matches are shown; `null` without a TMDB key. */
export function getSeasonEpisodes(show: number, season: number): Promise<TmdbEpisode[] | null> {
	return invoke('get_season_episodes', { show, season });
}

/** An episode file in the folder of an opened one (`media_match::FoundEpisode`). */
export interface FoundEpisode extends Media {
	path: string;
	/** Whether it has Japanese or untagged subtitles to mine; `null` while that's checked. */
	subtitles: boolean | null;
	/** Whether its subtitles show it was mined before outside Yomine. */
	mined_before: boolean;
}

/** The episodes in the folders of these opened files, as `[path, show]`, of the shows each
 * folder's opened files are matched to. What a file is stays known until it changes, and
 * `rescan` looks at every file again. Each is sent as soon as it's matched, then again once
 * its subtitles are checked. Nothing found is added to the history. */
export function findEpisodes(
	opened: [string, number][],
	rescan: boolean,
	onFound: (episode: FoundEpisode) => void
): Promise<void> {
	const found = new Channel<FoundEpisode>();
	found.onmessage = onFound;
	return invoke('find_episodes', { opened, rescan, found });
}

/** An episode the active collection has notes from (`media_match::MinedEpisode`). */
export interface MinedEpisode {
	show: number;
	season: number | null;
	episode: number;
}

export function getMinedEpisodes(): Promise<MinedEpisode[]> {
	return invoke('get_mined_episodes');
}

export interface MediaSearch {
	/** The searched kind, or the kind a pasted link names. */
	kind: 'tv' | 'movie';
	results: MediaCandidate[];
	/** The season and episode of a pasted episode link. */
	season: number | null;
	episode: number | null;
}

export function hasBuiltinTmdbKey(): Promise<boolean> {
	return invoke('has_builtin_tmdb_key');
}

/** Searches TMDB by title, or finds the entry a pasted TMDB link or ID names. */
export function searchMedia(text: string, kind: 'tv' | 'movie'): Promise<MediaSearch> {
	return invoke('search_media', { text, kind });
}

/** Links the source to the entry, and its title's other files with it. */
export function setMediaMatch(fingerprint: string, reference: MediaReference): Promise<MediaMatch> {
	return invoke('set_media_match', { fingerprint, reference });
}

/** Marks the source, and its title's other files, as not a show or film. */
export function clearMediaMatch(fingerprint: string): Promise<void> {
	return invoke('clear_media_match', { fingerprint });
}

/** Moves every file matched to the work onto the entry, or with `null` marks them all as not a
 * show or film. */
export function rematchWork(
	kind: 'tv' | 'movie',
	tmdbId: number,
	to: MediaReference | null
): Promise<void> {
	return invoke('rematch_work', { kind, tmdbId, to });
}

export function getMediaDetails(
	kind: 'tv' | 'movie',
	tmdbId: number
): Promise<MediaCandidate | null> {
	return invoke('get_media_details', { kind, tmdbId });
}

/** Why the source has no match, when it was loaded this session. */
export function getUnmatchedReason(fingerprint: string): Promise<string | null> {
	return invoke('get_unmatched_reason', { fingerprint });
}

export function mineBatchItem(
	batchId: string,
	itemIndex: number,
	mediaTarget: string | null,
	options: MineOptions,
	onProgress: (msg: LoadingMessage) => void
): Promise<BatchStep> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('mine_batch_item', { batchId, itemIndex, mediaTarget, options, progress: channel });
}

/** Best-effort: an offline AnkiConnect still returns cached sentences. */
export function getMinedState(): Promise<MinedState> {
	return invoke('get_mined_state');
}

export function syncAnki(): Promise<void> {
	return invoke('sync_anki');
}

/** Reachability probe; `url` tests a staged value (omitted = saved setting). */
export function getYomitanStatus(url?: string): Promise<YomitanStatus> {
	return invoke('get_yomitan_status', { url: url ?? null });
}

export interface CardFormat {
	name: string;
	deck: string;
	model: string;
}

/** The user's Yomitan term card formats, in Yomitan's order (first = default). */
export function getCardFormats(): Promise<CardFormat[]> {
	return invoke('get_card_formats');
}

/** One Yomitan dictionary entry for the definition popover (issue #113).
 * The `*_html` fields are Yomitan-rendered markers; sanitize before {@html}. */
export interface DefinitionEntry {
	/** Position in Yomitan's entry list (pre-filter) — a batch item's entry_index. */
	index: number;
	expression: string;
	reading: string;
	/** `anki::mined::entry_key` of this entry. */
	key: string;
	/** This exact (expression, reading) is already in the vocab cache. */
	known: boolean;
	/** The expression as `<ruby>` markup for the header. */
	furigana_html: string;
	/** `<ul><li>Dict: rank</li>…</ul>`, restyled into chips. */
	frequencies_html: string;
	glossary_html: string;
}

/** Rendered definitions for a term; empty = Yomitan has no entry. */
export function renderDefinition(term: string): Promise<DefinitionEntry[]> {
	return invoke('render_definition', { term });
}

/** Persist the WebSocket server port and restart a running server on it. */
export function setWebsocketPort(port: number): Promise<void> {
	return invoke('set_websocket_port', { port });
}

/** Snapshot of the player status. The `player-status` event only fires on *change*,
 * so a freshly-loaded webview must pull the resting state once (hydrate). */
export function getPlayerStatus(): Promise<PlayerStatus> {
	return invoke('get_player_status');
}

/** Snapshot of Anki connectivity (same hydrate rationale as getPlayerStatus). */
export function getAnkiStatus(): Promise<AnkiStatus> {
	return invoke('get_anki_status');
}

/** `null` until the background task has produced one. One-shot hydrate so a
 * (re)loaded webview isn't blank — the event only fires on change. */
export function getKnowledgeSummary(): Promise<KnowledgeSummary | null> {
	return invoke('get_knowledge_summary');
}

export interface ConnectionError {
	message: string;
	detail: string;
}

export type AnkiBackend = { kind: 'anki_connect' } | { kind: 'tsunagi'; version: string };

/** Yomine features Tsunagi doesn't allow the app, as named in Tsunagi's settings. */
export interface MissingPermissions {
	app: string;
	role: string;
	features: { feature: string; needs: string }[];
}

export interface ConnectionReport {
	backend: AnkiBackend;
	missing: MissingPermissions | null;
}

export function testAnkiConnection(connection: AnkiConnectionSettings): Promise<ConnectionReport> {
	return invoke('test_anki_connection', { connection });
}

/** All note types, using the supplied connection. */
export function listAnkiModels(connection: AnkiConnectionSettings): Promise<AnkiModelInfo[]> {
	return invoke('list_anki_models', { connection });
}

export function getAnkiSampleNote(
	modelName: string,
	fields: string[],
	connection: AnkiConnectionSettings,
	yomitanUrl: string
): Promise<SampleNote> {
	return invoke('get_anki_sample_note', { modelName, fields, connection, yomitanUrl });
}

export interface FfmpegStatus {
	/** The ffmpeg local mining would run, if any. */
	path: string | null;
	/** Whether Yomine can download a build for this system. */
	downloadable: boolean;
}

export function getFfmpegStatus(configured: string): Promise<FfmpegStatus> {
	return invoke('get_ffmpeg_status', { configured });
}

/** Resolves to the installed ffmpeg's path. */
export function installFfmpeg(onProgress: (msg: LoadingMessage) => void): Promise<string> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('install_ffmpeg', { progress: channel });
}

/** One row of the frequency-dictionary list (`DictionaryStateDto`). */
export interface DictionaryState {
	name: string;
	weight: number;
	enabled: boolean;
}

/** The live per-dictionary weight/enabled set, sorted by name.
 * Empty until the language tools are loaded. */
export function listDictionaries(): Promise<DictionaryState[]> {
	return invoke('list_dictionaries');
}

/** Update one dictionary's weight/enabled/hidden: persists `settings.frequency_weights`,
 * applies to the live manager, rebakes the stored terms' HARMONIC, and emits
 * `dictionaries-changed`. */
export function setDictionaryState(
	name: string,
	weight: number,
	enabled: boolean,
	hidden: boolean
): Promise<void> {
	return invoke('set_dictionary_state', { name, weight, enabled, hidden });
}

/** One row of the dictionary manager's "Recommended" section (issue #100). */
export interface RecommendedDictionary {
	name: string;
	title: string;
	description: string;
	installed_revision: string | null;
	latest_revision: string | null;
	/** Backend-derived: 'installed' = present but latest revision unknown. */
	status: 'not-installed' | 'installed' | 'up-to-date' | 'update-available';
}

/** The recommended catalog with install/update state resolved. Fetches
 * the repo manifest + live update indexes, so it needs network for update
 * badges — offline it falls back to the baked manifest. */
export function getRecommendedDictionaries(): Promise<RecommendedDictionary[]> {
	return invoke('get_recommended_dictionaries');
}

/** Install or update a recommended dictionary by title; replaces existing
 * artifacts of the same title, reloads + re-bakes, emits `dictionaries-changed`.
 * Progress streams over `onProgress`. */
export async function installRecommendedDictionary(
	title: string,
	onProgress: (msg: LoadingMessage) => void
): Promise<void> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('install_recommended_dictionary', { title, progress: channel });
}

/** Remove an installed dictionary (any, not just recommended): deletes its files
 * + persisted weight, reloads, emits `dictionaries-changed`. */
export async function removeDictionary(
	title: string,
	onProgress: (msg: LoadingMessage) => void
): Promise<void> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('remove_dictionary', { title, progress: channel });
}

/** Zip import via native multi-`.zip` picker. Resolves with the number of newly
 * copied archives — 0 means cancelled or nothing new, i.e. no reload happened. */
export async function loadFrequencyDictionaries(
	onProgress: (msg: LoadingMessage) => void
): Promise<number> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('load_frequency_dictionaries', { progress: channel });
}

/** Aggregated setup readiness. Probes Anki + player live, so it's a
 * command (not an event) — pull on hydrate and after relevant state changes. */
export function getSetupStatus(): Promise<SetupStatus> {
	return invoke('get_setup_status');
}

export interface UpdateInfo {
	current: string;
	/** Latest release tag, e.g. "v0.6.1". */
	latest: string;
	url: string;
}

/** `null` = up to date. Checks the newest (non-prerelease) GitHub release. */
export function checkForUpdate(): Promise<UpdateInfo | null> {
	return invoke('check_for_update');
}

/** Expand a picked folder to the supported subtitle/text files under it
 * (recurses subdirectories) — used to build the selection tree. */
export function findAnalysisFiles(dir: string): Promise<string[]> {
	return invoke('find_analysis_files', { dir });
}

/** Tokenize the corpus + count lemma frequencies; streams `AnalysisProgressDto`
 * over `onProgress` and resolves with the top-`PREVIEW_LIMIT` preview. Rejects
 * with "...cancelled..." on user cancel, or an error message otherwise. */
export async function startAnalysis(
	paths: string[],
	balanceCorpus: boolean,
	onProgress: (p: AnalysisProgressDto) => void
): Promise<AnalysisPreview> {
	const channel = new Channel<AnalysisProgressDto>();
	channel.onmessage = onProgress;
	return invoke('start_analysis', { paths, balanceCorpus, progress: channel });
}

/** Request cancellation of a running `start_analysis`. */
export function cancelAnalysis(): Promise<void> {
	return invoke('cancel_analysis');
}

/** Export the last analysis into `output_dir` per the `options` flags; resolves
 * with a success message. */
export function exportAnalysis(output_dir: string, options: ExportOptions): Promise<string> {
	return invoke('export_analysis', { outputDir: output_dir, options });
}

export interface DragDropHandlers {
	/** A drag entered the window; `paths` are the files being dragged. */
	onEnter?: (paths: string[]) => void;
	/** Files were dropped on the window. */
	onDrop?: (paths: string[]) => void;
	/** The drag left the window without dropping. */
	onLeave?: () => void;
}

/** Native OS drag-drop onto the window (the `over` event is ignored). */
export function onDragDrop(handlers: DragDropHandlers): Promise<UnlistenFn> {
	return getCurrentWebview().onDragDropEvent((event) => {
		const p = event.payload;
		if (p.type === 'enter') handlers.onEnter?.(p.paths);
		else if (p.type === 'drop') handlers.onDrop?.(p.paths);
		else if (p.type === 'leave') handlers.onLeave?.();
	});
}

// ---------------------------------------------------------------------------
// Event subscriptions (ambient state pushed by the backend)
// ---------------------------------------------------------------------------

export const onLanguageToolsStatus = (cb: (s: LanguageToolsStatus) => void) =>
	listenTo('language-tools-status', cb);
export const onAnkiStatus = (cb: (s: AnkiStatus) => void) => listenTo('anki-status', cb);
export const onYomitanStatus = (cb: (s: YomitanStatus) => void) => listenTo('yomitan-status', cb);
export const onPlayerStatus = (cb: (s: PlayerStatus) => void) => listenTo('player-status', cb);
export const onTermsRefreshed = (cb: (r: FileLoadResult) => void) =>
	listenTo('terms-refreshed', cb);
export const onMinedState = (cb: (s: MinedState) => void) => listenTo('mined-state', cb);
export const onKnowledgeSummary = (cb: (s: KnowledgeSummary) => void) =>
	listenTo('knowledge-summary', cb);
export const onDictionariesChanged = (cb: () => void) =>
	listenTo<null>('dictionaries-changed', () => cb());
/** Follow mode auto-loaded a new asbplayer video (issue #105); payload = the
 * freshly loaded file. */
export const onAsbplayerMediaLoaded = (cb: (r: FileLoadResult) => void) =>
	listenTo('asbplayer-media-loaded', cb);
/** A source was matched after it loaded. */
export const onMediaMatched = (cb: (m: MediaMatch) => void) => listenTo('media-matched', cb);
export const onThemesClosed = (cb: () => void) => listenTo('themes-closed', cb);
export const onMediaUnmatched = (cb: (u: { fingerprint: string; reason: string }) => void) =>
	listenTo('media-unmatched', cb);
/** Files loaded before matching existed were matched at startup. */
export const onPastMediaMatched = (cb: () => void) => listenTo('past-media-matched', cb);

/** asbplayer target awareness — a bound media id is mined/seeked directly;
 * without one, commands fall through to asbplayer's active tab. */
export interface AsbplayerContext {
	has_active_tab: boolean;
	active_title: string | null;
	active_has_subtitles: boolean;
	loaded_is_active: boolean;
	loaded_from_asbplayer: boolean;
	/** Whether asbplayer has subtitles loaded on the bound media — without
	 * them enrichment is impossible. */
	loaded_has_subtitles: boolean;
}
export const onAsbplayerContext = (cb: (c: AsbplayerContext) => void) =>
	listenTo('asbplayer-context', cb);
export const onError = (cb: (e: ErrorPayload) => void) => listenTo('error', cb);

// The analyzer commands already resolve with their result; the modal must NOT
// also wire these events or it double-handles the same outcome.
export const onAnalysisComplete = (cb: (p: AnalysisPreview) => void) =>
	listenTo('analysis-complete', cb);
export const onAnalysisCancelled = (cb: () => void) =>
	listenTo<null>('analysis-cancelled', () => cb());
export const onExportComplete = (cb: (p: ExportCompletePayload) => void) =>
	listenTo('export-complete', cb);

function listenTo<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
	return listen<T>(event, (e) => cb(e.payload));
}

/** Apply one complete dictionary-settings batch and refresh the loaded file. */
export function setDictionaryStates(
	updates: Record<string, FrequencyDictionarySetting>
): Promise<void> {
	return invoke('set_dictionary_states', { updates });
}
