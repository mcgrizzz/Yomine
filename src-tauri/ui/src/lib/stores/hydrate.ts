import { derived, get } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { termKey } from '$lib/table';
import {
	activeView,
	dragHovering,
	initProgress,
	openExternal,
	reportError,
	showMessage
} from './ui';
import { ankiStatus, knowledge, languageToolsStatus } from './status';
import { checkForUpdate, installing, installUpdate, updateInfo } from './update';
import { browserSeen, playerStatus } from './player';
import { fileResult, matchProblem, mediaMatch, openPaths } from './file';
import { jlptEnabled, posCatalog, posEnabled } from './controls';
import { defaultSettings, settings } from './settings';
import { refreshIgnoredLemmas } from './ignore';
import { refreshRecommendedDicts } from './dictionaries';
import { applyMinedState, playerBusy, refreshMinedState, yomitanReachable } from './mining';
import { clearSelection, selectedTerms } from './selection';
import { openAboutModal, settingsHidden } from './modals';
import { autoMode, onNewVideo } from './auto';
import { loadLastBatch } from './batches';
import { followLibraryMatches } from './groups';
import { openLibrary, refreshLibrary } from './library';
import { refreshSetupStatus } from './setup';

let hydrated = false;

export async function hydrate(): Promise<void> {
	if (hydrated) return;
	hydrated = true;

	void refreshLibrary();
	const settingsPull = ipc.getSettings();
	void ipc.getDefaultSettings().then((d) => defaultSettings.set(d));

	let playerEventSeen = false;
	let ankiEventSeen = false;
	let knowledgeEventSeen = false;
	let fileEventSeen = false;
	void ipc.onLanguageToolsStatus((s) => languageToolsStatus.set(s));
	void ipc.onMinedState(applyMinedState);
	void ipc.onAnkiStatus((s) => {
		ankiEventSeen = true;
		ankiStatus.set(s);
	});
	void ipc.onPlayerStatus((s) => {
		playerEventSeen = true;
		playerStatus.set(s);
	});
	void ipc.onKnowledgeSummary((s) => {
		knowledgeEventSeen = true;
		knowledge.set(s);
	});
	void ipc.onYomitanStatus((s) => yomitanReachable.set(s.reachable));
	void ipc.onTermsRefreshed((r) => {
		fileEventSeen = true;
		fileResult.set(r);
	});
	void ipc.onError((e) => reportError(e.title, e.message, e.detail));
	void ipc.getStartupError().then((e) => e && reportError(e.title, e.message, e.detail));
	void ipc.onAsbplayerMediaLoaded((r) => {
		fileEventSeen = true;
		fileResult.set(r);
		void refreshMinedState(true);
		showMessage({
			kind: 'success',
			title: 'Loaded from asbplayer',
			text: r.source_file.title
		});
		onNewVideo();
	});
	void ipc.onAsbplayerContext((c) => browserSeen.set(c));
	void ipc.onMediaMatched((m) => {
		if (get(fileResult)?.batch_source.fingerprint === m.fingerprint) {
			mediaMatch.set(m);
			matchProblem.set(null);
		}
		if (m.matched_by !== 'suggested') void refreshLibrary();
	});
	void ipc.onThemesClosed(() => settingsHidden.set(false));
	void ipc.onMediaUnmatched((u) => {
		if (get(fileResult)?.batch_source.fingerprint === u.fingerprint) matchProblem.set(u.reason);
	});
	void ipc.onPastMediaMatched(() => void refreshLibrary());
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
	void ipc.onDictionariesChanged(() => {
		void refreshSetupStatus();
	});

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

	const toolsUsable = () => typeof get(languageToolsStatus) !== 'object';
	void ipc.onDragDrop({
		onEnter: (paths) => dragHovering.set(toolsUsable() && paths.length > 0),
		onDrop: (paths) => {
			dragHovering.set(false);
			if (toolsUsable() && paths.length > 0) void openPaths(paths);
		},
		onLeave: () => dragHovering.set(false)
	});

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
	followLibraryMatches();
	openLibrary();

	const [catalog, currentFile, player, anki, summary] = await batch;
	posCatalog.set(catalog);
	if (!fileEventSeen) {
		fileResult.set(currentFile);
		if (currentFile) activeView.set('file');
	}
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

	void refreshSetupStatus();
	void refreshIgnoredLemmas();
	void refreshRecommendedDicts();
	void refreshMinedState(true);
	void loadLastBatch();
	void ipc.setBatchRunning(false);
	const restored = get(settings)?.auto_review ? 'review' : 'off';
	autoMode.set(restored);
	void ipc.setAutoMode(restored === 'review');

	void checkForUpdate().then(offerUpdate);
}

function offerUpdate(): void {
	const update = get(updateInfo);
	if (!update) return;
	const { current, latest, url, installable } = update;
	showMessage({
		kind: 'info',
		title: `Yomine ${latest.replace(/^v/, '')} is available`,
		text: `You have ${current}.`,
		action: installable
			? {
					label: 'Update',
					confirm: 'Restart?',
					run: () => (get(playerBusy) ? openAboutModal() : installUpdate())
				}
			: { label: 'Open release page', run: () => openExternal(url) },
		validWhile: derived(
			[updateInfo, installing],
			([$update, $installing]) => $update?.latest === latest && !$installing
		)
	});
}
