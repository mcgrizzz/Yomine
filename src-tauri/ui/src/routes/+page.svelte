<script lang="ts">
	// App shell: top bar over the main region — the landing screen (recents,
	// open actions) before a file loads, the term table + controls after.
	import { onMount } from 'svelte';
	import { comprehensionColor } from '$lib/comprehension';
	import {
		hydrate,
		openAndProcessFile,
		openFolder,
		openRecentFile,
		openAsbplayerModal,
		asbContext,
		playerStatus,
		languageToolsStatus,
		overlay,
		initProgress,
		fileResult,
		visibleTerms,
		clearTableFilters,
		posCatalog,
		posEnabled,
		openPosModal,
		recentFiles,
		dragHovering,
		lastError,
		notice,
		ankiFilterActive,
		refreshTerms,
		refreshMinedState,
		queuedCount,
		settings,
		ankiStatus,
		yomitanReachable,
		backgroundTab,
		miningMode,
		localVideo,
		pairVideo,
		switchSubtitleTrack,
		openBrowseModal,
		mediaMatch
	} from '$lib/stores';
	import BatchRecovery from '$lib/components/BatchRecovery.svelte';
	import CloseGuard from '$lib/components/CloseGuard.svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import TermTable from '$lib/components/TermTable.svelte';
	import TableControls from '$lib/components/TableControls.svelte';
	import IgnoreListModal from '$lib/components/IgnoreListModal.svelte';
	import WebsocketSettingsModal from '$lib/components/WebsocketSettingsModal.svelte';
	import MatchingSettingsModal from '$lib/components/MatchingSettingsModal.svelte';
	import MiningSettingsModal from '$lib/components/MiningSettingsModal.svelte';
	import AppearanceModal from '$lib/components/AppearanceModal.svelte';
	import AboutModal from '$lib/components/AboutModal.svelte';
	import AnkiSettingsModal from '$lib/components/AnkiSettingsModal.svelte';
	import SettingsWindow from '$lib/components/SettingsWindow.svelte';
	import LocalMediaModal from '$lib/components/LocalMediaModal.svelte';
	import FrequencyWeightsModal from '$lib/components/FrequencyWeightsModal.svelte';
	import PosFiltersModal from '$lib/components/PosFiltersModal.svelte';
	import SetupBanner from '$lib/components/SetupBanner.svelte';
	import SetupChecklistModal from '$lib/components/SetupChecklistModal.svelte';
	import ProfilesModal from '$lib/components/ProfilesModal.svelte';
	import FrequencyAnalyzerModal from '$lib/components/FrequencyAnalyzerModal.svelte';
	import AsbplayerModal from '$lib/components/AsbplayerModal.svelte';
	import TextFiltersModal from '$lib/components/TextFiltersModal.svelte';
	import BrowseFilesModal from '$lib/components/BrowseFilesModal.svelte';
	import EpubChapterPickerModal from '$lib/components/EpubChapterPickerModal.svelte';
	import KnowledgeSummary from '$lib/components/KnowledgeSummary.svelte';
	import AutoModeModal from '$lib/components/AutoModeModal.svelte';
	import PoolModal from '$lib/components/PoolModal.svelte';
	import AutoModeToggle from '$lib/components/AutoModeToggle.svelte';
	import MineAbility from '$lib/components/MineAbility.svelte';
	import QueueStepper from '$lib/components/QueueStepper.svelte';
	import RecentCard from '$lib/components/RecentCard.svelte';
	import ContinueCard from '$lib/components/ContinueCard.svelte';
	import MediaMatchChip from '$lib/components/MediaMatchChip.svelte';
	import { mediaTitle } from '$lib/media';
	import { filename, inMode, modeLabel, recentKey } from '$lib/recents';

	onMount(hydrate);

	const modeRecents = $derived(
		$recentFiles.filter((entry) => inMode(entry, $miningMode)).slice(0, 8)
	);

	const followOn = $derived(
		($settings?.asbplayer_follow_new_media ?? false) ||
			($settings?.asbplayer_follow_active_tab ?? true)
	);
	// Unbound subtitle session: mining falls through to asbplayer's active tab.
	const minesActiveTab = $derived(
		$playerStatus.mode === 'asbplayer' &&
			$playerStatus.ws_clients > 0 &&
			($fileResult?.source_file.file_type === 'SRT' || $fileResult?.source_file.file_type === 'SSA')
	);
	const timed = $derived(
		$fileResult?.source_file.file_type === 'SRT' || $fileResult?.source_file.file_type === 'SSA'
	);
	const matched = $derived($mediaMatch?.matched_by === 'suggested' ? null : $mediaMatch);
	const toolsError = $derived(
		typeof $languageToolsStatus === 'object' ? $languageToolsStatus.error : null
	);

	// F5 / Ctrl+R refresh terms (and block the webview's page reload).
	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'F5' || ((e.key === 'r' || e.key === 'R') && (e.ctrlKey || e.metaKey))) {
			e.preventDefault();
			refreshTerms();
		}
	}
</script>

<!-- Before BatchRecovery: backdrops share --z-modal, so the batch prompts and history the pool
     opens paint above it. -->
<PoolModal />
<BatchRecovery />
<CloseGuard />

<!-- Focus refresh catches cards mined outside Yomine (issue #3). -->
<svelte:window onkeydown={onKeydown} onfocus={() => void refreshMinedState()} />

<div class="app-shell">
	<TopBar />
	<SetupBanner />

	<main class="app-main">
		{#if toolsError}
			<p class="error">Failed to load language tools: {toolsError}</p>
		{:else if $fileResult}
			{@const pct = $fileResult.file_comprehension * 100}
			{@const total = $fileResult.total_terms}
			{@const known = total - $fileResult.terms.length}
			<div class="header-row">
				<div class="header-left">
					<div class="title-row">
						<QueueStepper />
						<h2
							class="title"
							lang={matched ? 'ja' : undefined}
							title={[
								matched?.work.title,
								matched?.episode_title,
								$fileResult.source_file.title,
								filename($fileResult.source_file.original_file)
							]
								.filter(Boolean)
								.join('\n')}
						>
							{matched ? mediaTitle(matched) : $fileResult.source_file.title}
						</h2>
						{#if $fileResult.source_file.epub_label}
							<span class="selection-label" title={$fileResult.source_file.epub_label}
								>{$fileResult.source_file.epub_label}</span
							>
						{/if}
						<span class="chips">
							{#if timed || $mediaMatch}
								<MediaMatchChip
									fingerprint={$fileResult.batch_source.fingerprint}
									match={$mediaMatch}
									fileTitle={$fileResult.source_file.title}
								/>
							{/if}
							{#if $fileResult.subtitle_tracks.length > 1}
								<select
									class="tab-chip track"
									title="Subtitles loaded from this video"
									aria-label="Subtitle track"
									value={$fileResult.subtitle_track}
									onchange={(e) => switchSubtitleTrack(e.currentTarget.value)}
								>
									{#each $fileResult.subtitle_tracks as track (track.id)}
										<option value={track.id} disabled={track.path === null}
											>{track.label}{track.path === null
												? ` (${track.unusable})`
												: `, ${track.lines} lines`}</option
										>
									{/each}
								</select>
							{/if}
							{#if $miningMode === 'local'}
								{#if $localVideo && $fileResult.subtitle_tracks.length === 0}
									<button
										class="tab-chip ok"
										title={`Audio and screenshots are cut from ${$localVideo}. Click to pair a different video.`}
										onclick={() => pairVideo()}>● Video ⇄</button
									><button
										class="tab-chip unpair"
										title="Unpair the video"
										aria-label="Unpair the video"
										onclick={() => pairVideo(true)}>×</button
									>
								{:else if !$localVideo && timed}
									<button
										class="tab-chip warn"
										title="Pick the video these subtitles belong to, so mined cards get its audio and a screenshot"
										onclick={() => pairVideo()}>● Pair video…</button
									>
								{/if}
								{#if timed}
									{@const note = $ankiStatus.connected && $yomitanReachable}
									<MineAbility {note} media={note && $localVideo !== null} />
								{/if}
							{:else}
								{#if followOn && $asbContext.has_active_tab && !$asbContext.active_has_subtitles}
									<span
										class="tab-chip warn"
										title="Follow can't switch until subtitles are loaded on the active video in asbplayer"
										>● no subtitles on active video</span
									>
								{/if}
								{#if $asbContext.loaded_from_asbplayer && !$asbContext.loaded_has_subtitles}
									<button
										class="tab-chip warn"
										title="asbplayer has no subtitles loaded on this video — cards will mine without audio/screenshot. Click to open the picker."
										onclick={openAsbplayerModal}>● no subtitles in asbplayer ⇄</button
									>
								{:else if $asbContext.loaded_from_asbplayer && $asbContext.loaded_is_active}
									<button
										class="tab-chip ok"
										title="Mining captures media from this video — it's asbplayer's active tab. Click to open the video picker."
										onclick={openAsbplayerModal}>● active tab ⇄</button
									>
								{:else if $asbContext.loaded_from_asbplayer}
									<button
										class="tab-chip danger"
										title="This video's tab isn't active, so mined cards get no audio or screenshot (asbplayer records the visible tab). Switch to its tab before mining. Click to open the video picker."
										onclick={openAsbplayerModal}>⚠ background tab ⇄</button
									>
								{:else if minesActiveTab}
									<button
										class="tab-chip warn"
										title="These subtitles aren't bound to a video — mining captures from whatever tab is active in asbplayer. Click to pick one."
										onclick={openAsbplayerModal}>● mines active tab ⇄</button
									>
								{/if}
								{#if $asbContext.loaded_from_asbplayer || minesActiveTab}
									{@const note = $ankiStatus.connected && $yomitanReachable}
									<MineAbility
										{note}
										media={note &&
											!$backgroundTab &&
											!($asbContext.loaded_from_asbplayer && !$asbContext.loaded_has_subtitles)}
									/>
								{/if}
							{/if}
						</span>
					</div>
					{#if $ankiFilterActive && $fileResult.sentences.length > 0}
						<p
							class="comprehension"
							style:color={comprehensionColor(pct)}
							title="Overall estimated comprehension across all sentences"
						>
							Comprehension estimate: {pct.toFixed(1)}%
						</p>
					{/if}
					<p class="counts">
						{$visibleTerms.length} shown
						{#if known > 0}
							· <span
								class="excluded"
								title={`Ignore list: ${$fileResult.ignored_terms}\nAnki filtered: ${known - $fileResult.ignored_terms}`}
								>{known} excluded</span
							>
						{/if}
						· {total} total
					</p>
				</div>
				<div class="header-right">
					<AutoModeToggle />
					<KnowledgeSummary />
				</div>
			</div>
			<TableControls />
			<!-- The one scroll region in the file view: title/coverage/controls above
			     stay put, the sticky column header sticks to this container's top. -->
			<div class="table-scroll" class:bulk-open={$queuedCount > 0}>
				{#if $visibleTerms.length === 0}
					{@const posNarrowed = $posCatalog.some((p) => $posEnabled[p.key] === false)}
					<div class="landing empty">
						{#if $fileResult.terms.length === 0}
							<h1 class="landing-title">Nothing left to mine</h1>
							<p class="landing-jp">もう掘るものがありません</p>
							<p class="landing-hint">
								Every term in this file is already in Anki or on your ignore list.
							</p>
							<div class="landing-actions">
								<button class="landing-open" onclick={openAndProcessFile}>Open File…</button>
							</div>
						{:else}
							<h1 class="landing-title">Your filters are hiding everything</h1>
							<p class="landing-jp">ちょっと絞り込みすぎたみたいです。</p>
							<p class="landing-hint">
								{$fileResult.terms.length} terms in this file, none of them shown.
							</p>
							<div class="landing-actions">
								<button class="landing-open" onclick={clearTableFilters}>Clear filters</button>
								{#if posNarrowed}
									<button class="landing-open" onclick={openPosModal}>
										Part of Speech Filters…
									</button>
								{/if}
							</div>
						{/if}
					</div>
				{:else}
					<TermTable terms={$visibleTerms} sentences={$fileResult.sentences} />
				{/if}
			</div>
		{:else}
			<div class="landing">
				<h1 class="landing-title">No File Loaded</h1>
				<p class="landing-jp">ファイルがまだ読み込まれていません</p>
				<p class="landing-hint">ℹ You can drag and drop a file at any time to load it.</p>
				<div class="landing-actions">
					<button class="landing-open" onclick={openAndProcessFile}>Open File…</button>
					<button class="landing-open" onclick={openFolder}>Open Folder…</button>
					{#if $miningMode === 'asbplayer' && $playerStatus.ws_clients > 0}
						<!-- Only offered while asbplayer is actually connected (issue #105). -->
						<button class="landing-open asb" onclick={openAsbplayerModal}
							>▶ Load from asbplayer</button
						>
					{/if}
					<AutoModeToggle />
				</div>

				{#if $recentFiles.length > 0}
					<section class="recents">
						{#if $miningMode === 'local'}<ContinueCard />{/if}
						<div class="recents-head">
							<h2 class="recents-title">
								Recent in {modeLabel($miningMode)}
							</h2>
							<button class="recents-all" onclick={openBrowseModal}>Browse all files ›</button>
						</div>
						{#if modeRecents.length === 0}
							<p class="recents-empty">Nothing opened in {modeLabel($miningMode)} yet.</p>
						{/if}
						<ul class="recents-list">
							{#each modeRecents as entry (recentKey(entry))}
								<li>
									<RecentCard {entry} showBadge={false} onopen={() => openRecentFile(entry)} />
								</li>
							{/each}
						</ul>
					</section>
				{/if}
			</div>
		{/if}
	</main>

	<!-- First: every backdrop shares --z-modal, so paint order is DOM order, and the
	     checklist is the one modal that opens others on top of itself. -->
	<SetupChecklistModal />
	<ProfilesModal />
	<IgnoreListModal />
	<AsbplayerModal />
	<AutoModeModal />
	<AboutModal />
	<SettingsWindow>
		<AppearanceModal />
		<AnkiSettingsModal />
		<LocalMediaModal />
		<WebsocketSettingsModal />
		<MiningSettingsModal />
		<MatchingSettingsModal />
	</SettingsWindow>
	<FrequencyWeightsModal />
	<PosFiltersModal />
	<TextFiltersModal />
	<BrowseFilesModal />
	<EpubChapterPickerModal />
	<FrequencyAnalyzerModal />

	{#if $lastError}
		<div class="error-banner" role="alert">
			<strong>{$lastError.title}</strong>
			<span>{$lastError.message}</span>
			{#if $lastError.detail}<span class="detail">{$lastError.detail}</span>{/if}
			<button onclick={() => lastError.set(null)} aria-label="Dismiss">✕</button>
		</div>
	{/if}

	{#if $notice}
		<div class="notice" role="status">{$notice}</div>
	{/if}

	{#if $dragHovering}
		<div class="drop-overlay">
			<div class="drop-card">📥&nbsp; Drop to open</div>
		</div>
	{/if}

	{#if $overlay}
		<div class="overlay">{$overlay}</div>
	{/if}

	{#if $initProgress && !$overlay}
		<div class="init-pill" role="status">{$initProgress}</div>
	{/if}
</div>

<style>
	.header-row {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.75rem;
	}
	.header-left {
		min-width: 0;
	}
	.title-row {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
	}
	.title {
		min-width: 0;
		margin: 0 0 0.25rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.header-right {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.6rem;
		flex-shrink: 0;
	}
	.selection-label {
		font-size: 0.78rem;
		color: var(--text-muted);
		max-width: 28rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* Centred on each other, while the group sits on the chip text's baseline in the title row. */
	.chips {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
	}
	.tab-chip {
		padding: 0.05rem 0.4rem;
		font-size: 0.72rem;
		font-family: inherit;
		border-radius: var(--radius);
		white-space: nowrap;
		cursor: help;
	}
	button.tab-chip {
		border: 1px solid color-mix(in srgb, currentColor 35%, transparent);
		cursor: pointer;
	}
	button.tab-chip:hover {
		background: color-mix(in srgb, currentColor 20%, transparent);
		border-color: currentColor;
	}
	.tab-chip.ok {
		color: var(--success);
		background: color-mix(in srgb, var(--success) 10%, transparent);
	}
	.tab-chip.warn {
		color: var(--warning);
		background: color-mix(in srgb, var(--warning) 10%, transparent);
	}
	select.tab-chip.track {
		max-width: 16rem;
		color: var(--text);
		background: var(--bg-raised);
		border: 1px solid var(--border);
		cursor: pointer;
	}
	button.tab-chip.unpair {
		margin-left: -0.3rem;
		padding: 0.05rem 0.3rem;
		color: var(--text-muted);
		background: transparent;
		border-color: transparent;
	}
	.tab-chip.danger {
		color: var(--danger);
		background: color-mix(in srgb, var(--danger) 10%, transparent);
	}
	.comprehension {
		margin: 0 0 0.15rem;
		font-size: 13px;
		font-weight: 600;
	}
	.counts {
		margin: 0 0 1rem;
		font-size: 12px;
		color: var(--text-muted);
	}
	.excluded {
		cursor: help;
	}
	.table-scroll {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
	}
	/* Must clear `.bulk-bar` (TermTable), which is fixed and out of flow. */
	.table-scroll.bulk-open {
		padding-bottom: 3.5rem;
	}
	.landing {
		display: flex;
		flex-direction: column;
		align-items: center;
		text-align: center;
		padding-top: 5rem;
		/* Fill the (bounded) main region so only the recents list scrolls,
		   never the whole welcome screen. */
		height: 100%;
		min-height: 0;
	}
	.landing.empty {
		padding-top: 3rem;
		height: auto;
	}
	.landing-title {
		margin: 0;
		font-size: 2rem;
		font-weight: 700;
		color: var(--accent);
	}
	.landing-jp {
		margin: 0.25rem 0 0;
		font-size: 1.125rem;
		color: var(--text-muted);
	}
	.landing-hint {
		margin: 0.25rem 0 0;
		font-size: 0.75rem;
		color: var(--text-muted);
	}
	.landing-actions {
		display: flex;
		gap: 0.6rem;
		margin-top: 1.25rem;
	}
	.landing-open.asb {
		color: var(--success);
	}
	.recents {
		margin-top: 2.5rem;
		width: min(640px, 90%);
		text-align: left;
		/* Grow into the remaining height; the list inside is the scroll region. */
		flex: 1 1 auto;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.recents-head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.5rem;
	}
	.recents-title {
		margin: 0;
		font-size: 0.85rem;
		font-weight: 600;
		color: var(--accent);
	}
	.recents-all {
		padding: 0;
		background: none;
		border: none;
		font-size: 0.75rem;
		color: var(--text-muted);
	}
	.recents-all:hover {
		color: var(--accent);
	}
	.recents-empty {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.recents-list {
		list-style: none;
		margin: 0;
		padding: 0 0.4rem 0.5rem 0;
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		/* The one scrollable region on the welcome screen. */
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
	}
	.error {
		color: var(--danger);
		overflow-y: auto;
		overflow-wrap: anywhere;
	}
	.error-banner {
		position: fixed;
		left: 50%;
		bottom: 1rem;
		transform: translateX(-50%);
		display: flex;
		align-items: center;
		gap: 0.6rem;
		max-width: 90%;
		padding: 0.6rem 0.9rem;
		background: var(--bg-panel);
		border: 1px solid var(--danger);
		border-radius: var(--radius);
		color: var(--text);
		box-shadow: var(--shadow-overlay);
		/* Above modal backdrops (z 50): errors from modal actions must stay visible. */
		z-index: var(--z-toast);
	}
	.error-banner strong {
		color: var(--danger);
	}
	/* Transient toast (e.g. follow mode swapped in a new asbplayer video). */
	.notice {
		position: fixed;
		top: 3.2rem;
		left: 50%;
		transform: translateX(-50%);
		max-width: 80%;
		padding: 0.45rem 0.9rem;
		background: var(--bg-raised);
		border: 1px solid var(--success);
		border-radius: var(--radius);
		color: var(--text);
		font-size: 0.85rem;
		box-shadow: var(--shadow-overlay);
		/* Above modal backdrops (z 50): follow-mode loads can land mid-modal. */
		z-index: var(--z-toast);
	}
	.error-banner .detail {
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.error-banner button {
		padding: 0.1rem 0.4rem;
	}
	.overlay {
		position: fixed;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		background: color-mix(in srgb, var(--bg-deep) 75%, transparent);
		color: var(--text);
		font-size: 1.1rem;
	}
	/* Non-blocking init indicator; escalates to .overlay if a load is requested. */
	.init-pill {
		position: fixed;
		right: 1rem;
		bottom: 1rem;
		max-width: 24rem;
		padding: 0.35rem 0.8rem;
		background: var(--bg-raised);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--text-muted);
		font-size: 0.8rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		box-shadow: var(--shadow-overlay);
	}
	.drop-overlay {
		position: fixed;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		background: color-mix(in srgb, var(--bg-deep) 70%, transparent);
		/* Don't intercept the native OS drop. */
		pointer-events: none;
		z-index: var(--z-drop);
	}
	.drop-card {
		padding: 2rem 3rem;
		font-size: 1.5rem;
		font-weight: 600;
		color: var(--accent);
		background: var(--bg-raised);
		border: 2px dashed var(--accent);
		border-radius: var(--radius);
	}
</style>
