import { get } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { termKey } from '$lib/table';
import { dragHovering, initProgress, lastError, showNotice } from './ui';
import { ankiStatus, knowledge, languageToolsStatus } from './status';
import { checkForUpdate } from './update';
import { asbContext, playerStatus } from './player';
import { fileResult, matchProblem, mediaMatch, openPaths, recentFiles } from './file';
import { jlptEnabled, posCatalog, posEnabled } from './controls';
import { defaultSettings, settings } from './settings';
import { refreshIgnoredLemmas } from './ignore';
import { refreshRecommendedDicts } from './dictionaries';
import { applyMinedState, refreshMinedState, yomitanReachable } from './mining';
import { clearSelection, selectedTerms } from './selection';
import { settingsHidden } from './modals';
import { autoMode, onNewVideo } from './auto';
import { loadLastBatch } from './batches';
import { refreshSetupStatus } from './setup';

let hydrated = false;

/** Idempotent; called once from the root page. */
export async function hydrate(): Promise<void> {
	if (hydrated) return;
	hydrated = true;

	const settingsPull = ipc.getSettings();
	void ipc.getDefaultSettings().then((d) => defaultSettings.set(d));
	// Not awaited: checking that each recent file still exists can be slow on a network share.
	void ipc.getRecentFiles().then((r) => recentFiles.set(r));

	// Events are wired before any await so early emits aren't missed. player/
	// anki/knowledge emit only on *change*: if one fires during the pulls below,
	// that event is fresher than the pull — a stale pull must not clobber it,
	// since the backend won't re-emit until the next change.
	let playerEventSeen = false;
	let ankiEventSeen = false;
	let knowledgeEventSeen = false;
	let fileEventSeen = false;
	ipc.onLanguageToolsStatus((s) => languageToolsStatus.set(s));
	ipc.onMinedState(applyMinedState);
	ipc.onAnkiStatus((s) => {
		ankiEventSeen = true;
		ankiStatus.set(s);
	});
	ipc.onPlayerStatus((s) => {
		playerEventSeen = true;
		playerStatus.set(s);
	});
	ipc.onKnowledgeSummary((s) => {
		knowledgeEventSeen = true;
		knowledge.set(s);
	});
	// Backend probe (5s poll, change-only) — keeps the dot fresh even when no
	// file is loaded and nothing calls refreshMinedState.
	ipc.onYomitanStatus((s) => yomitanReachable.set(s.reachable));
	ipc.onTermsRefreshed((r) => {
		fileEventSeen = true;
		fileResult.set(r);
	});
	ipc.onError((e) => lastError.set(e));
	ipc.onAsbplayerMediaLoaded((r) => {
		fileEventSeen = true;
		fileResult.set(r);
		void refreshMinedState(true);
		showNotice(`Loaded from asbplayer: ${r.source_file.title}`);
		onNewVideo();
	});
	ipc.onAsbplayerContext((c) => asbContext.set(c));
	ipc.onMediaMatched((m) => {
		if (get(fileResult)?.batch_source.fingerprint === m.fingerprint) {
			mediaMatch.set(m);
			matchProblem.set(null);
		}
		if (m.matched_by !== 'suggested') void ipc.getRecentFiles().then((r) => recentFiles.set(r));
	});
	ipc.onThemesClosed(() => settingsHidden.set(false));
	ipc.onMediaUnmatched((u) => {
		if (get(fileResult)?.batch_source.fingerprint === u.fingerprint) matchProblem.set(u.reason);
	});
	ipc.onPastMediaMatched(() => void ipc.getRecentFiles().then((r) => recentFiles.set(r)));
	// A match made before the file reached the page is read back here.
	let matchedFor: string | null = null;
	fileResult.subscribe((r) => {
		const fingerprint = r?.batch_source.fingerprint ?? null;
		if (fingerprint === matchedFor) return;
		matchedFor = fingerprint;
		mediaMatch.set(null);
		matchProblem.set(null);
		if (!fingerprint) return;
		void ipc.getMediaMatch(fingerprint).then((m) => {
			if (m && matchedFor === fingerprint) mediaMatch.set(m);
		});
		void ipc.getUnmatchedReason(fingerprint).then((reason) => {
			if (reason && matchedFor === fingerprint) matchProblem.set(reason);
		});
	});
	ipc.onDictionariesChanged(() => {
		refreshSetupStatus();
	});

	// A selection belongs to the file it was made in; rows dropped by a refresh
	// (mined/ignored) silently leave it. Wired here, not in selection.ts — see the note there.
	let selectedIn: string | null = null;
	fileResult.subscribe((r) => {
		const fingerprint = r?.batch_source.fingerprint ?? null;
		if (fingerprint !== selectedIn) {
			selectedIn = fingerprint;
			clearSelection();
			return;
		}
		const live = new Set(r?.terms.map(termKey) ?? []);
		selectedTerms.update((s) => new Set([...s].filter((k) => live.has(k))));
	});

	// Drag-drop works while the tools are still loading (loadAndStore waits for
	// them); only a failed init disables it.
	const toolsUsable = () => typeof get(languageToolsStatus) !== 'object';
	ipc.onDragDrop({
		// Any path may be a folder, which only the backend can tell.
		onEnter: (paths) => dragHovering.set(toolsUsable() && paths.length > 0),
		onDrop: (paths) => {
			dragHovering.set(false);
			if (toolsUsable() && paths.length > 0) void openPaths(paths);
		},
		onLeave: () => dragHovering.set(false)
	});

	// player/anki must be pulled as well as subscribed: a (re)loaded webview
	// would otherwise sit on the placeholder until the next change event.
	const batch = Promise.all([
		ipc.getPosCatalog(),
		ipc.getTerms(),
		ipc.getPlayerStatus(),
		ipc.getAnkiStatus(),
		ipc.getKnowledgeSummary()
	]);

	const loadedSettings = await settingsPull;
	settings.set(loadedSettings);
	posEnabled.set({ ...loadedSettings.pos_filters });
	jlptEnabled.set({ ...loadedSettings.jlpt_filters });

	const [catalog, currentFile, player, anki, summary] = await batch;
	posCatalog.set(catalog);
	if (!fileEventSeen) fileResult.set(currentFile);
	if (!playerEventSeen) playerStatus.set(player);
	if (!ankiEventSeen) ankiStatus.set(anki);
	if (summary && !knowledgeEventSeen) knowledge.set(summary);

	initProgress.set('Loading language tools…');
	try {
		await ipc.loadLanguageTools((msg) => initProgress.set(msg.message));
	} catch (err) {
		languageToolsStatus.set({ error: String(err) });
	} finally {
		initProgress.set(null);
	}

	// These need the tools loaded (setup's freq-dict bit, the ignore command,
	// the recommended catalog's install states), so they run after.
	refreshSetupStatus();
	refreshIgnoredLemmas();
	refreshRecommendedDicts();
	// Restores mined state / mine-button gating on a webview reload.
	void refreshMinedState(true);
	void loadLastBatch();
	void ipc.setBatchRunning(false);
	// Mine is never restored, so a saved auto mode comes back as Review.
	const restored = get(settings)?.auto_review ? 'review' : 'off';
	autoMode.set(restored);
	void ipc.setAutoMode(restored === 'review');

	// Best-effort update check; a failure just means no notice.
	void checkForUpdate();
}
