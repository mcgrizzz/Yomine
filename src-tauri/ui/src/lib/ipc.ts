import { invoke, Channel } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';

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
	/** (sentence_id, start) pairs; start is a UTF-8 byte offset into the sentence. */
	sentence_references: [number, number][];
	comprehension: number;
	/** `null` when the lemma isn't in the JLPT corpus. */
	jlpt_level: JlptLevel | null;
	/** UniDic's 語彙素 for this occurrence, picked in context (かく in 恥をかく is 掻く). */
	lexeme?: string | null;
}

export interface SegmentDto {
	surface: string;
	reading: string;
	pos: Pos;
	/** UTF-8 byte offsets into the sentence text (for the term-overlap test). */
	start: number;
	end: number;
	reading_given: boolean;
	/** Covering term's Anki state for underline coloring;
	 * `null` when no extracted term covers the segment. */
	knowledge: SegmentKnowledge | null;
}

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
	text_with_readings: string | null;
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
	epub_label: string | null;
}

export interface FileLoadResult {
	source_file: SourceFile;
	terms: Term[];
	sentences: SentenceDto[];
	file_comprehension: number;
	anki_filter_active: boolean;
	total_terms: number;
	ignored_terms: number;
	batch_source: BatchSource;
	local_video: string | null;
	subtitle_tracks: SubtitleChoice[];
	subtitle_track: string | null;
	mined_before: MinedBefore | null;
	/** The browser video it was opened from; null for any other file, a saved copy included. */
	asbplayer_media_id: string | null;
	asbplayer_subtitle_file: string | null;
}

export interface MinedBefore {
	notes: number;
	/** The newest note's id, its creation time in ms. */
	last_note: number;
}

export interface SubtitleChoice {
	id: string;
	label: string;
	language: string | null;
	lines: number;
	/** `null` for a track that can't be loaded, with the reason in `unusable`. */
	path: string | null;
	unusable: string | null;
}

export interface RecentFileEntry {
	file_path: string;
	title: string;
	subtitle: string | null;
	creator: string | null;
	/** RFC3339 timestamp; `null` for an unmatched file only ever harvested. */
	last_opened: string | null;
	file_size: number | null;
	term_count: number | null;
	/** The mining mode it was loaded in; `null` for a book, which either mode lists. */
	mode: MiningMode | null;
	media: Media | null;
	/** What `setMediaMatch` takes to match it. */
	fingerprint: string | null;
}

export interface PosInfo {
	key: string;
	display_name: string;
}

/** Per-file analysis progress streamed over a `Channel` while `start_analysis`
 * runs. `current_file` is 1-based; `eta_secs` is the smoothed remaining-time
 * estimate (`null` until the first byte lands). */
export interface AnalysisProgressDto {
	total_files: number;
	current_file: number;
	message: string;
	total_bytes: number;
	bytes_processed: number;
	eta_secs: number | null;
}

export interface AnalysisPreviewEntry {
	term: string;
	reading: string | null;
	frequency: number;
	count: number;
}

export interface AnalysisPreview {
	entries: AnalysisPreviewEntry[];
	bottom: AnalysisPreviewEntry[];
	total: number;
}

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
	sentence_field?: string | null;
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

export interface SampleNote {
	sample_note: Record<string, string> | null;
	guessed_term: string | null;
	guessed_reading: string | null;
	guessed_sentence: string | null;
	guessed_sentence_audio: string | null;
	guessed_picture: string | null;
	guessed_source: string | null;
	detected: string | null;
	fields_differ: boolean;
}

export type MiningMode = 'local' | 'asbplayer';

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

export type SentenceColoring = 'knowledge' | 'none';

export type UnderlineToggles = Record<SegmentKnowledge, boolean>;

export interface AnkiConnectionSettings {
	host: string;
	port: number;
	api_key: string;
}

export interface AutoMine {
	stop: 'count' | 'min_score';
	limit: number;
	min_score: number;
	/** Null mines every term above `min_score`. */
	max_cards: number | null;
	pos_points: Record<string, number>;
	jlpt_points: Record<string, number>;
	skip: Record<Exclude<keyof AutoSkip, 'spelling_in_anki'>, boolean>;
	/** Cards a video must already have in Anki to be asked or told about; null never. */
	warn_mined_cards: number | null;
}

export interface PoolMine {
	roots: string[];
	/** Kept from older versions, which left these paths out of harvests. */
	excluded: string[];
	/** Leaves out a video with this many cards in Anki or more; null keeps every one. */
	skip_mined_cards: number | null;
	/** Most cards from one pool, however many videos; null has no cap. */
	max_cards: number | null;
	pick_mode: PoolPickMode;
}

export type PoolPickMode = 'pool' | 'per_video';

export interface LibraryGroup {
	id: string;
	name: string;
	/** Library item and book keys, including any that can't be found now. */
	items: string[];
	/** Keys taken out while a folder they came from stays in, which would add them back. */
	excluded: string[];
}

export interface SettingsData {
	anki_model_mappings: Record<string, FieldMapping>;
	anki_connection: AnkiConnectionSettings;
	anki_interval: number;
	websocket_settings: { port: number };
	frequency_weights: Record<string, FrequencyDictionarySetting>;
	pos_filters: Record<string, boolean>;
	show_possible_known_matches: boolean;
	/** Lists the words `auto_mine.skip` covers in the table. */
	show_auto_skipped: boolean;
	/** JLPT chip key (N5..N1, 'none') → enabled; missing = enabled. */
	jlpt_filters: Record<string, boolean>;
	/** Absolute harmonic ranks; null = not narrowed (full range). */
	freq_filter_min: number | null;
	freq_filter_max: number | null;
	freq_include_unknown: boolean;
	use_serif_font: boolean;
	dark_mode: boolean;
	theme_dark: string;
	theme_light: string;
	asbplayer_follow_new_media: boolean;
	asbplayer_follow_active_tab: boolean;
	asbplayer_poll_secs: number;
	auto_mine: AutoMine;
	pool: PoolMine;
	library_groups: LibraryGroup[];
	auto_review: boolean;
	font_scale: number;
	definition_scale: number;
	yomitan_url: string;
	mpv_path: string;
	sentence_coloring: SentenceColoring;
	sentence_underlines: UnderlineToggles;
	show_jlpt_tags: boolean;
	/** Term-table column order/visibility; empty = built-in layout. */
	table_columns: { id: string; visible: boolean }[];
	text_filters: TextFilterSetting[];
	/** Preset id → enabled; missing = off. */
	text_filter_presets: Record<string, boolean>;
	mining_mode: MiningMode;
	media_format: MediaFormat;
	/** Empty finds ffmpeg on PATH or uses the downloaded copy. */
	ffmpeg_path: string;
	tmdb_api_key: string;
	tmdb_matching: boolean;
	term_options: TermOptions;
}

export interface TermOptions {
	suru_as_verb: boolean;
	keep_affixed_nouns: boolean;
	verb_phrases: boolean;
	other_phrases: boolean;
	potential_forms: boolean;
	causative_forms: boolean;
	passive_forms: boolean;
}

export interface TextFilterSetting {
	pattern: string;
	replacement: string;
	enabled: boolean;
}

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

export interface SetupStatus {
	tools_loaded: boolean;
	anki_connected: boolean;
	has_field_mapping: boolean;
	has_frequency_dict: boolean;
	frequency_dict_count: number;
	media_ready: boolean;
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
	horizon?: number | null;
}

export interface LoadingMessage {
	message: string | null;
}

export type LanguageToolsStatus = 'loading' | 'ready' | { error: string };

export interface AnkiStatus {
	connected: boolean;
	fetching: boolean;
}

export interface PlayerStatus {
	mpv_connected: boolean;
	ws_clients: number;
	mode: MiningMode;
	server_state: 'running' | 'starting' | 'error' | 'stopped';
	server_error: string | null;
	/** Start-seconds the player confirmed seeking to this session; matching timestamp buttons show 👁. */
	confirmed_timestamps: number[];
}

export interface ErrorPayload {
	title: string;
	message: string;
	detail: string | null;
}

export interface ExportCompletePayload {
	ok: boolean;
	message: string;
}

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

export function getStartupError(): Promise<ErrorPayload | null> {
	return invoke('get_startup_error');
}

export function getDefaultSettings(): Promise<SettingsData> {
	return invoke('get_default_settings');
}

/** Saves only the fields in `patch`, over whatever any window saved last. */
export function saveSettings(patch: Partial<SettingsData>): Promise<void> {
	return invoke('save_settings', { patch });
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

export function createProfile(name: string): Promise<{ requires_relaunch: boolean }> {
	return invoke('create_profile', { name });
}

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

export function getUserThemes(): Promise<UserTheme[]> {
	return invoke('get_user_themes');
}

export function saveUserThemes(themes: UserTheme[]): Promise<void> {
	return invoke('save_user_themes', { themes });
}

export function openFileDialog(): Promise<string[]> {
	return invoke('open_file_dialog');
}

export function openFolderDialog(): Promise<string | null> {
	return invoke('open_folder_dialog');
}

export interface PoolVideo {
	path: string;
	show: string | null;
	episode: string | null;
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

/** Runs a command that sends its results through `channel`, resolving on its last message,
 * `done`: a large message can arrive after the command returns. */
function streamed<T>(
	onMessage: (message: T) => void,
	command: (channel: Channel<T | { kind: 'done' }>) => Promise<unknown>
): Promise<void> {
	return new Promise((resolve, reject) => {
		const channel = new Channel<T | { kind: 'done' }>();
		channel.onmessage = (m) =>
			(m as { kind?: string }).kind === 'done' ? resolve() : onMessage(m as T);
		command(channel).catch(reject);
	});
}

/** `temporary` checks the videos under `roots` though they aren't saved in the settings. */
export function scanPoolFolders(
	roots: string[],
	{ rescan, temporary }: { rescan: boolean; temporary: boolean },
	onEvent: (event: ScanEvent) => void
): Promise<void> {
	return streamed(onEvent, (folders) =>
		invoke('scan_pool_folders', { roots, rescan, temporary, folders })
	);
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

export function analyzePool(paths: string[], onFile: (event: PoolEvent) => void): Promise<void> {
	return streamed(onFile, (files) => invoke('analyze_pool', { paths, files }));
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

export interface EpubChapter {
	title: string;
	char_count: number;
	parts: EpubPart[];
}

export interface EpubBook {
	title: string;
	chapters: EpubChapter[];
}

export function getEpubChapters(path: string): Promise<EpubBook> {
	return invoke('get_epub_chapters', { path });
}

export function openVideoDialog(): Promise<string | null> {
	return invoke('open_video_dialog');
}

export function pairVideo(path: string | null): Promise<FileLoadResult | null> {
	return invoke('pair_video', { path });
}

export function openExecutableDialog(): Promise<string | null> {
	return invoke('open_executable_dialog');
}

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
	mode: MiningMode,
	onProgress: (msg: LoadingMessage) => void,
	epubChapters: number[] | null = null,
	epubLabel: string | null = null
): Promise<FileLoadResult> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('process_file', { path, epubChapters, epubLabel, mode, progress: channel });
}

export function getTerms(): Promise<FileLoadResult | null> {
	return invoke('get_terms');
}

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

/** Every file opened that still exists, latest first, then the unmatched ones only harvested. */
export function getRecentFiles(): Promise<RecentFileEntry[]> {
	return invoke('get_recent_files');
}

export function closeFile(): Promise<void> {
	return invoke('close_file');
}

export function getIgnoreList(): Promise<string[]> {
	return invoke('get_ignore_list');
}

export function addToIgnoreList(lemma: string): Promise<void> {
	return invoke('add_to_ignore_list', { lemma });
}

export function removeFromIgnoreList(lemma: string): Promise<void> {
	return invoke('remove_from_ignore_list', { lemma });
}

export interface IgnoreFile {
	path: string;
	enabled: boolean;
}

export interface IgnoreFileView extends IgnoreFile {
	exists: boolean;
	term_count: number;
}

export interface IgnoreListView {
	terms: string[];
	files: IgnoreFileView[];
}

export function getIgnoreListFull(): Promise<IgnoreListView> {
	return invoke('get_ignore_list_full');
}

export function importIgnoreFile(): Promise<IgnoreFileView | null> {
	return invoke('import_ignore_file');
}

export function refreshIgnoreFile(path: string): Promise<IgnoreFileView> {
	return invoke('refresh_ignore_file', { path });
}

export function saveIgnoreList(
	terms: string[],
	files: IgnoreFile[]
): Promise<FileLoadResult | null> {
	return invoke('save_ignore_list', { terms, files });
}

export function getDefaultIgnoredTerms(): Promise<string[]> {
	return invoke('get_default_ignored_terms');
}

export function exportIgnoreList(terms: string[]): Promise<string | null> {
	return invoke('export_ignore_list', { terms });
}

export function openDataFolder(): Promise<void> {
	return invoke('open_data_folder');
}

export function openThemesWindow(): Promise<void> {
	return invoke('open_themes_window');
}

export function exportThemeFile(name: string, json: string): Promise<boolean> {
	return invoke('export_theme_file', { name, json });
}

export function importThemeFile(): Promise<string | null> {
	return invoke('import_theme_file');
}

export function seekTimestamp(seconds: number, label: string): Promise<void> {
	return invoke('seek_timestamp', { seconds, label });
}

export type MpvLaunchOutcome = 'launched' | 'not_found';

export function launchMpv(
	videoPath: string,
	subtitlePath: string | null = null
): Promise<MpvLaunchOutcome> {
	return invoke('launch_mpv', { videoPath, subtitlePath });
}

export interface SubtitleTrack {
	track_number: number;
	file_name: string;
}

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

export function getAsbplayerMedia(): Promise<BoundMedia[]> {
	return invoke('get_asbplayer_media');
}

/** Whether the open file's browser video is in the active tab with the same subtitles still. */
export async function isOpenVideoPlaying(): Promise<boolean> {
	return invoke('is_open_video_playing');
}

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

export interface MinedState {
	mined_terms: string[];
	mined_sentences: string[];
	/** The Anki profile these are from; '' before the first sync. */
	collection: string;
}

export interface YomitanStatus {
	reachable: boolean;
	version: string | null;
}

export function openInAnki(noteId: number): Promise<void> {
	return invoke('open_in_anki', { noteId });
}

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
	/** The Anki profile it was mined into; null for older batches. */
	collection: string | null;
	/** The video a harvest read these from, which every retry uses; null for an opened file. */
	video: string | null;
	/** The harvest it was mined in, which has a batch for each video. */
	session_id: string | null;
	session_label: string | null;
}

export interface BatchStep {
	batch: BatchRecord;
	failure: BatchFailure | null;
	preview_file: string | null;
	preview_image: string | null;
	steps: Steps;
}

export interface BatchUndoResult {
	batches: BatchRecord[];
	deleted: number;
	already_gone: number;
	remaining: number;
	/** The batches whose videos auto mode can mine again. */
	reopened: string[];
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

export function getDefaultEntry(
	key: string,
	lemma: string,
	scanText: string | null,
	lexeme: string | null = null
): Promise<DefaultEntry> {
	return invoke('get_default_entry', { key, lemma, scanText, lexeme });
}

/** `video` is one a harvest read; without one, it's the open file's. */
export function prepareMedia(cues: TimeStampDto[], video: string | null = null): Promise<void> {
	return invoke('prepare_media', { cues, video });
}

export function prefetchPoolMedia(videos: [string, TimeStampDto[]][]): Promise<void> {
	return invoke('prefetch_pool_media', { videos });
}

export function stopPoolMedia(): Promise<void> {
	return invoke('stop_pool_media');
}

/** A `data:` URI; null without a paired video or in asbplayer mode. `video` is as in
 * `prepareMedia`. */
export function getLineMedia(
	cue: TimeStampDto,
	kind: 'frame' | 'audio',
	video: string | null = null
): Promise<string | null> {
	return invoke('get_line_media', { cue, kind, video });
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

/** `collection` is the Anki profile its batch was mined into; without one, it's the open one. */
export function markMediaProcessed(fingerprint: string, collection: string | null): Promise<void> {
	return invoke('mark_media_processed', { fingerprint, collection });
}

/** The profile Anki has open, or had when it was last reachable. */
export function getAnkiProfile(): Promise<string | null> {
	return invoke('get_anki_profile');
}

export function getLastBatch(): Promise<BatchRecord | null> {
	return invoke('get_last_batch');
}

/** The batch as saved, in any Anki profile, after whatever is mining finishes. */
export function getBatch(batchId: string): Promise<BatchRecord | null> {
	return invoke('get_batch', { batchId });
}

export function listBatches(): Promise<BatchRecord[]> {
	return invoke('list_batches');
}

/** `video` is what a harvest read; without one it mines the open file, which must still be the
 * browser video `mediaId`, or no browser video when that's null. With `collection`, it fails unless
 * Anki has that profile open. */
export function createBatch(
	source: BatchSource,
	items: BatchItem[],
	auto: boolean,
	video: string | null = null,
	mediaId: string | null = null,
	collection: string | null = null,
	sessionId: string | null = null,
	sessionLabel: string | null = null
): Promise<BatchRecord> {
	return invoke('create_batch', {
		source,
		items,
		auto,
		video,
		mediaId,
		collection,
		sessionId,
		sessionLabel
	});
}

export function finishBatch(batchId: string, runMs: number): Promise<BatchRecord> {
	return invoke('finish_batch', { batchId, runMs });
}

export function undoBatches(batchIds: string[]): Promise<BatchUndoResult> {
	return invoke('undo_batches', { batchIds });
}

export function getMediaPreview(filename: string): Promise<string | null> {
	return invoke('get_media_preview', { filename });
}

export interface Media {
	work: { kind: 'tv' | 'movie'; tmdb_id: number; title: string; original_title: string };
	season: number | null;
	episode: number | null;
	episode_title: string | null;
}

export interface MediaMatch extends Media {
	fingerprint: string;
	/** Linked by its file name, another file with the same episode's text, or the user;
	 * `suggested` is an uncertain match waiting for the user. */
	matched_by: 'name' | 'content' | 'user' | 'suggested';
}

export interface MediaCandidate {
	id: number;
	title: string;
	original_title: string;
	original_language: string;
	/** `YYYY-MM-DD`, or empty when TMDB has no date. */
	release_date: string;
	genres: string[];
}

export interface MediaReference {
	kind: 'tv' | 'movie';
	tmdb_id: number;
	season: number | null;
	episode: number | null;
}

export function getMediaMatch(fingerprint: string): Promise<MediaMatch | null> {
	return invoke('get_media_match', { fingerprint });
}

export function getMediaMatches(fingerprints: string[]): Promise<Record<string, Media>> {
	return invoke('get_media_matches', { fingerprints });
}

export interface TmdbEpisode {
	number: number;
	name: string;
}

/** The season's aired episodes, numbered as matches are shown; `null` without a TMDB key. */
export function getSeasonEpisodes(show: number, season: number): Promise<TmdbEpisode[] | null> {
	return invoke('get_season_episodes', { show, season });
}

export interface FoundEpisode extends Media {
	path: string;
	/** Whether it has Japanese or untagged subtitles to mine; `null` while that's checked. */
	subtitles: boolean | null;
	mined_before: boolean;
}

export function findEpisodes(
	opened: [string, number][],
	rescan: boolean,
	onFound: (episode: FoundEpisode) => void
): Promise<void> {
	const found = new Channel<FoundEpisode>();
	found.onmessage = onFound;
	return invoke('find_episodes', { opened, rescan, found });
}

type Work = Media['work'];

export interface LibraryWork extends Work {
	/** Live cards in the active Anki profile, from any of its files. */
	notes: number;
	episodes: WorkEpisode[];
}

/** `episode` is null for a film, or a show's file with no episode number. */
export interface WorkEpisode {
	season: number | null;
	episode: number | null;
	title: string | null;
	notes: number;
	files: {
		path: string;
		video: string | null;
		mode: MiningMode;
		/** Epoch ms; null when it was only harvested. */
		opened_at: number | null;
	}[];
}

/** Lists files no longer on disk too unless `verifyFiles`, which can take seconds on a network
 * share. */
export function getLibraryWorks(verifyFiles = false): Promise<LibraryWork[]> {
	return invoke('get_library_works', { verifyFiles });
}

/** A `data:` URI; null without a poster, or when TMDB can't be asked. */
export function getWorkPoster(kind: Work['kind'], tmdbId: number): Promise<string | null> {
	return invoke('get_work_poster', { kind, tmdbId });
}

export interface Artwork {
	file_path: string;
	kind: 'poster' | 'backdrop';
}

export interface ArtworkChoice extends Artwork {
	aspect_ratio: number;
	preview: string;
	chosen: boolean;
}

export function listWorkArtwork(kind: Work['kind'], tmdbId: number): Promise<ArtworkChoice[]> {
	return invoke('list_work_artwork', { kind, tmdbId });
}

/** Without `artwork`, goes back to TMDB's default poster. Returns what `getWorkPoster` now would. */
export function setWorkArtwork(
	kind: Work['kind'],
	tmdbId: number,
	artwork: Artwork | null
): Promise<string | null> {
	return invoke('set_work_artwork', { kind, tmdbId, artwork });
}

export interface MatchProgress {
	done: number;
	total: number;
	matched: number;
	/** Guesses for the user to confirm, which `getMediaSuggestions` lists. */
	unsure: number;
	/** Why it stopped before the last file. */
	problem: string | null;
}

export function matchUnmatchedSources(
	onProgress: (progress: MatchProgress) => void
): Promise<MatchProgress> {
	const progress = new Channel<MatchProgress>();
	progress.onmessage = onProgress;
	return invoke('match_unmatched_sources', { progress });
}

/** Uncertain matches made since the app started, by fingerprint. */
export function getMediaSuggestions(): Promise<Record<string, Media>> {
	return invoke('get_media_suggestions');
}

export interface MediaSearch {
	kind: 'tv' | 'movie';
	results: MediaCandidate[];
	season: number | null;
	episode: number | null;
}

export function hasBuiltinTmdbKey(): Promise<boolean> {
	return invoke('has_builtin_tmdb_key');
}

export function searchMedia(text: string, kind: 'tv' | 'movie'): Promise<MediaSearch> {
	return invoke('search_media', { text, kind });
}

export function setMediaMatch(fingerprint: string, reference: MediaReference): Promise<MediaMatch> {
	return invoke('set_media_match', { fingerprint, reference });
}

export function clearMediaMatch(fingerprint: string): Promise<void> {
	return invoke('clear_media_match', { fingerprint });
}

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

export function getMinedState(): Promise<MinedState> {
	return invoke('get_mined_state');
}

export function syncAnki(): Promise<void> {
	return invoke('sync_anki');
}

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

/** One Yomitan dictionary entry for the definition popover.
 * The `*_html` fields are Yomitan-rendered markers; sanitize before {@html}. */
export interface DefinitionEntry {
	/** Position in Yomitan's entry list (pre-filter) — a batch item's entry_index. */
	index: number;
	expression: string;
	reading: string;
	key: string;
	known: boolean;
	furigana_html: string;
	frequencies_html: string;
	glossary_html: string;
}

/** Rendered definitions for a term; empty = Yomitan has no entry. */
export function renderDefinition(term: string): Promise<DefinitionEntry[]> {
	return invoke('render_definition', { term });
}

export function setWebsocketPort(port: number): Promise<void> {
	return invoke('set_websocket_port', { port });
}

export function getPlayerStatus(): Promise<PlayerStatus> {
	return invoke('get_player_status');
}

export function getAnkiStatus(): Promise<AnkiStatus> {
	return invoke('get_anki_status');
}

export function getKnowledgeSummary(): Promise<KnowledgeSummary | null> {
	return invoke('get_knowledge_summary');
}

export interface ConnectionError {
	message: string;
	detail: string;
}

export type AnkiBackend = { kind: 'anki_connect' } | { kind: 'tsunagi'; version: string };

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
	path: string | null;
	downloadable: boolean;
}

export function getFfmpegStatus(configured: string): Promise<FfmpegStatus> {
	return invoke('get_ffmpeg_status', { configured });
}

export function installFfmpeg(onProgress: (msg: LoadingMessage) => void): Promise<string> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('install_ffmpeg', { progress: channel });
}

export interface DictionaryState {
	name: string;
	weight: number;
	enabled: boolean;
}

export function listDictionaries(): Promise<DictionaryState[]> {
	return invoke('list_dictionaries');
}

export function setDictionaryState(
	name: string,
	weight: number,
	enabled: boolean,
	hidden: boolean
): Promise<void> {
	return invoke('set_dictionary_state', { name, weight, enabled, hidden });
}

export interface RecommendedDictionary {
	name: string;
	title: string;
	description: string;
	installed_revision: string | null;
	latest_revision: string | null;
	/** Backend-derived: 'installed' = present but latest revision unknown. */
	status: 'not-installed' | 'installed' | 'up-to-date' | 'update-available';
}

export function getRecommendedDictionaries(): Promise<RecommendedDictionary[]> {
	return invoke('get_recommended_dictionaries');
}

export async function installRecommendedDictionary(
	title: string,
	onProgress: (msg: LoadingMessage) => void
): Promise<void> {
	const channel = new Channel<LoadingMessage>();
	channel.onmessage = onProgress;
	return invoke('install_recommended_dictionary', { title, progress: channel });
}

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

export function getSetupStatus(): Promise<SetupStatus> {
	return invoke('get_setup_status');
}

export interface UpdateInfo {
	current: string;
	latest: string;
	url: string;
}

/** `null` = up to date. */
export function checkForUpdate(): Promise<UpdateInfo | null> {
	return invoke('check_for_update');
}

export function findAnalysisFiles(dir: string): Promise<string[]> {
	return invoke('find_analysis_files', { dir });
}

export async function startAnalysis(
	paths: string[],
	balanceCorpus: boolean,
	onProgress: (p: AnalysisProgressDto) => void
): Promise<AnalysisPreview> {
	const channel = new Channel<AnalysisProgressDto>();
	channel.onmessage = onProgress;
	return invoke('start_analysis', { paths, balanceCorpus, progress: channel });
}

export function cancelAnalysis(): Promise<void> {
	return invoke('cancel_analysis');
}

export function exportAnalysis(output_dir: string, options: ExportOptions): Promise<string> {
	return invoke('export_analysis', { outputDir: output_dir, options });
}

export interface DragDropHandlers {
	onEnter?: (paths: string[]) => void;
	onDrop?: (paths: string[]) => void;
	onLeave?: () => void;
}

export function onDragDrop(handlers: DragDropHandlers): Promise<UnlistenFn> {
	return getCurrentWebview().onDragDropEvent((event) => {
		const p = event.payload;
		if (p.type === 'enter') handlers.onEnter?.(p.paths);
		else if (p.type === 'drop') handlers.onDrop?.(p.paths);
		else if (p.type === 'leave') handlers.onLeave?.();
	});
}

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
export const onAsbplayerMediaLoaded = (cb: (r: FileLoadResult) => void) =>
	listenTo('asbplayer-media-loaded', cb);
export const onMediaMatched = (cb: (m: MediaMatch) => void) => listenTo('media-matched', cb);
export const onThemesClosed = (cb: () => void) => listenTo('themes-closed', cb);
export const onMediaUnmatched = (cb: (u: { fingerprint: string; reason: string }) => void) =>
	listenTo('media-unmatched', cb);
export const onPastMediaMatched = (cb: () => void) => listenTo('past-media-matched', cb);

export interface AsbplayerContext {
	/** The video the other `active_` fields describe: the loaded one when several are active. */
	active_media_id: string | null;
	has_active_tab: boolean;
	active_title: string | null;
	active_has_subtitles: boolean;
	active_subtitles: string[];
	loaded_is_active: boolean;
	loaded_from_asbplayer: boolean;
	loaded_has_subtitles: boolean;
}
export const onAsbplayerContext = (cb: (c: AsbplayerContext) => void) =>
	listenTo('asbplayer-context', cb);
export const onError = (cb: (e: ErrorPayload) => void) => listenTo('error', cb);

export const onAnalysisComplete = (cb: (p: AnalysisPreview) => void) =>
	listenTo('analysis-complete', cb);
export const onAnalysisCancelled = (cb: () => void) =>
	listenTo<null>('analysis-cancelled', () => cb());
export const onExportComplete = (cb: (p: ExportCompletePayload) => void) =>
	listenTo('export-complete', cb);

function listenTo<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
	return listen<T>(event, (e) => cb(e.payload));
}

export function setDictionaryStates(
	updates: Record<string, FrequencyDictionarySetting>
): Promise<void> {
	return invoke('set_dictionary_states', { updates });
}
