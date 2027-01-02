<script lang="ts">
	import { comprehensionColor } from '$lib/comprehension';
	import type { FileLoadResult } from '$lib/ipc';
	import { mediaTitle } from '$lib/media';
	import { baseName } from '$lib/paths';
	import {
		activeView,
		ankiFilterActive,
		ankiStatus,
		asbContext,
		autoSkippedCount,
		backgroundTab,
		clearTableFilters,
		languageToolsStatus,
		launchMpvVideo,
		loadAndStore,
		localVideo,
		locateMpvAndRetry,
		mediaMatch,
		minedBefore,
		minedBeforeSummary,
		miningMode,
		mpvLocatePrompt,
		openSettings,
		pairVideo,
		playerStatus,
		posCatalog,
		posEnabled,
		queuedCount,
		refreshTerms,
		setShowAutoSkipped,
		settings,
		switchSubtitleTrack,
		visibleTerms,
		yomitanReachable
	} from '$lib/stores';
	import { showAutoSkipped } from '$lib/stores/knowledgeView';
	import AutoModeToggle from '$lib/components/auto/AutoModeToggle.svelte';
	import BrowserPanel from '$lib/components/browser/BrowserPanel.svelte';
	import FollowToggle from '$lib/components/browser/FollowToggle.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import KnowledgeSummary from './KnowledgeSummary.svelte';
	import MediaMatchChip from '$lib/components/shared/MediaMatchChip.svelte';
	import MineAbility from './MineAbility.svelte';
	import Popover from '$lib/components/shared/Popover.svelte';
	import TableControls from './TableControls.svelte';
	import TermTable from './TermTable.svelte';

	let { file }: { file: FileLoadResult } = $props();

	const pct = $derived(file.file_comprehension * 100);
	const known = $derived(file.total_terms - file.terms.length);
	const type = $derived(file.source_file.file_type);
	const timed = $derived(type === 'SRT' || type === 'SSA');
	const matched = $derived($mediaMatch?.matched_by === 'suggested' ? null : $mediaMatch);
	const canCard = $derived($ankiStatus.connected && $yomitanReachable);
	const followOn = $derived(
		($settings?.asbplayer_follow_new_media ?? false) ||
			($settings?.asbplayer_follow_active_tab ?? true)
	);
	const minesActiveTab = $derived(
		$miningMode === 'asbplayer' && $playerStatus.ws_clients > 0 && timed
	);
	const browser = $derived.by((): { text: string; tip: string; tone: string } | null => {
		if ($miningMode !== 'asbplayer') return null;
		const { loaded_from_asbplayer: bound, loaded_has_subtitles: subtitled } = $asbContext;
		if (bound && !subtitled)
			return {
				text: 'No subtitles in asbplayer',
				tip: 'asbplayer has no subtitles loaded on this video, so its cards get no audio or screenshot.',
				tone: 'warn'
			};
		if (bound && $asbContext.loaded_is_active)
			return {
				text: 'Live browser tab',
				tip: "Cards get their audio and screenshot from this video. It's asbplayer's active tab.",
				tone: 'ok'
			};
		if (bound)
			return {
				text: 'Background browser tab',
				tip: "This video's tab isn't active, so its cards get no audio or screenshot. Switch to its tab before mining.",
				tone: 'danger'
			};
		return minesActiveTab
			? {
					text: 'Mines the active tab',
					tip: "These subtitles aren't bound to a video, so audio and screenshots come from whatever tab is active.",
					tone: 'warn'
				}
			: null;
	});
</script>

<div class="header-row">
	<div class="header-left">
		<div class="title-row">
			<h2
				class="title truncate"
				lang={matched ? 'ja' : undefined}
				title={[
					matched?.work.title,
					matched?.episode_title,
					file.source_file.title,
					baseName(file.source_file.original_file)
				]
					.filter(Boolean)
					.join('\n')}
			>
				{matched ? mediaTitle(matched) : file.source_file.title}
			</h2>
			{#if file.source_file.epub_label}
				<span class="selection-label truncate" title={file.source_file.epub_label}
					>{file.source_file.epub_label}</span
				>
			{/if}
			<span class="chips">
				{#if timed || $mediaMatch}
					<MediaMatchChip
						fingerprint={file.batch_source.fingerprint}
						match={$mediaMatch}
						fileTitle={file.source_file.title}
					/>
				{/if}
				{#if file.subtitle_tracks.length > 1}
					<select
						class="track"
						title="Subtitles loaded from this video"
						aria-label="Subtitle track"
						value={file.subtitle_track}
						onchange={(e) => switchSubtitleTrack(e.currentTarget.value)}
					>
						{#each file.subtitle_tracks as track (track.id)}
							<option value={track.id} disabled={track.path === null}
								>{track.label}{track.path === null
									? ` (${track.unusable})`
									: `, ${track.lines} lines`}</option
							>
						{/each}
					</select>
				{/if}
				{#if $miningMode === 'local'}
					{#if $localVideo && file.subtitle_tracks.length === 0}
						<button
							class="badge-soft ok"
							title={`Audio and screenshots are cut from ${$localVideo}. Click to pair a different video.`}
							onclick={() => pairVideo()}
							><span class="status-dot"></span>Video<Icon name="swap" size={12} /></button
						><button
							class="btn-icon btn-sm unpair"
							title="Unpair the video"
							aria-label="Unpair the video"
							onclick={() => pairVideo(true)}><Icon name="x" size={12} /></button
						>
					{:else if !$localVideo && timed}
						<button
							class="badge-soft warn"
							title="Pick the video these subtitles belong to, so mined cards get its audio and a screenshot"
							onclick={() => pairVideo()}><span class="status-dot"></span>Pair video…</button
						>
						{#if $playerStatus.ws_clients > 0}
							<button
								class="badge-soft"
								title="Records audio and screenshots from asbplayer's active tab instead of a video file"
								onclick={() => loadAndStore(file.source_file.original_file, 'asbplayer')}
								>Use browser tab</button
							>
						{/if}
					{/if}
					{#if $localVideo}
						<button
							class="badge-soft"
							class:ok={$playerStatus.mpv_connected}
							disabled={$playerStatus.mpv_connected}
							title={$playerStatus.mpv_connected
								? 'mpv is open. Clicking a timestamp seeks in it.'
								: 'Open the video in mpv, with these subtitles'}
							onclick={() => void launchMpvVideo()}
							>{#if $playerStatus.mpv_connected}<span class="status-dot"></span>{:else}<Icon
									name="play"
									size={12}
								/>{/if}mpv</button
						>
						{#if $mpvLocatePrompt}
							<button
								class="badge-soft warn"
								title="mpv wasn't found (tried “{$settings?.mpv_path}”)"
								onclick={() => void locateMpvAndRetry()}>mpv not found. Locate…</button
							>
						{/if}
					{/if}
					{#if timed}
						<MineAbility note={canCard} media={canCard && $localVideo !== null} />
					{/if}
				{/if}
			</span>
		</div>
		{#if browser}
			<div class="browser" role="group" aria-label="Browser video">
				<span class="live {browser.tone}" title={browser.tip}
					><span class="status-dot"></span>{browser.text}</span
				>
				<Popover label="Switch tab" kind="btn-secondary btn-sm" align="left">
					{#snippet trigger()}Switch tab<Icon name="swap" size={14} />{/snippet}
					{#snippet children(close)}<BrowserPanel onclose={close} />{/snippet}
				</Popover>
				<FollowToggle />
				<MineAbility
					note={canCard}
					media={canCard &&
						!$backgroundTab &&
						!($asbContext.loaded_from_asbplayer && !$asbContext.loaded_has_subtitles)}
				/>
				{#if followOn && $asbContext.has_active_tab && !$asbContext.active_has_subtitles}
					<span
						class="live warn"
						title="Follow can't switch until subtitles are loaded on the active video in asbplayer"
						>The active video has no subtitles yet</span
					>
				{/if}
			</div>
		{/if}
		{#if $ankiFilterActive && file.sentences.length > 0}
			<p
				class="comprehension"
				style:color={comprehensionColor(pct)}
				title="Overall estimated comprehension across all sentences"
			>
				Comprehension estimate: {pct.toFixed(1)}%
			</p>
		{/if}
		{#if $minedBefore?.fingerprint === file.batch_source.fingerprint}
			<p class="mined-before">Mined before: {minedBeforeSummary($minedBefore)}</p>
		{/if}
		<p class="counts">
			{$visibleTerms.length} shown
			{#if known > 0}
				· <span
					class="excluded"
					title={`Ignore list: ${file.ignored_terms}\nAnki filtered: ${known - file.ignored_terms}`}
					>{known} excluded</span
				>
			{/if}
			· {file.total_terms} total
			<button
				class="btn-icon btn-sm refresh"
				title="Reapply the ignore list and Anki filters (F5)"
				aria-label="Refresh terms"
				disabled={$languageToolsStatus !== 'ready'}
				onclick={refreshTerms}><Icon name="refresh" size={13} /></button
			>
		</p>
	</div>
	<div class="header-right">
		<AutoModeToggle />
		<KnowledgeSummary />
	</div>
</div>
<TableControls />
<div class="table-scroll" class:bulk-open={$queuedCount > 0}>
	{#if $visibleTerms.length === 0}
		{@const posNarrowed = $posCatalog.some((p) => $posEnabled[p.key] === false)}
		<div class="landing">
			{#if file.terms.length === 0}
				<h1 class="landing-title">Nothing left to mine</h1>
				<p class="landing-jp">もう掘るものがありません</p>
				<p class="landing-hint">
					Every term in this file is already in Anki or on your ignore list.
				</p>
				<div class="landing-actions">
					<button class="btn-primary" onclick={() => activeView.set('library')}
						>Back to Library</button
					>
				</div>
			{:else}
				<h1 class="landing-title">Your filters are hiding everything</h1>
				<p class="landing-jp">ちょっと絞り込みすぎたみたいです。</p>
				<p class="landing-hint">
					{file.terms.length} terms in this file, none of them shown.
				</p>
				<div class="landing-actions">
					<button class="btn-primary" onclick={clearTableFilters}>Clear filters</button>
					{#if posNarrowed}
						<button class="btn-secondary" onclick={() => openSettings('pos')}>
							Part of Speech Filters…
						</button>
					{/if}
					{#if $autoSkippedCount > 0 && !$showAutoSkipped}
						<button class="btn-secondary" onclick={() => setShowAutoSkipped(true)}>
							Show Auto Mode Skips
						</button>
					{/if}
				</div>
			{/if}
		</div>
	{:else}
		<TermTable terms={$visibleTerms} sentences={file.sentences} />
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
		margin: 0 0 0.25rem;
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
	}
	.chips {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
	}
	.track {
		max-width: 16rem;
		padding-block: 0.05rem;
		font-size: 0.75rem;
	}
	.unpair {
		margin-left: -0.4rem;
	}
	.browser {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.9rem;
		margin: 0.15rem 0 0.5rem;
	}
	.live {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--tone);
		cursor: help;
	}
	.ok {
		--tone: var(--success);
	}
	.warn {
		--tone: var(--warning);
	}
	.danger {
		--tone: var(--danger);
	}
	.comprehension {
		margin: 0 0 0.15rem;
		font-size: 13px;
		font-weight: 600;
	}
	.mined-before {
		margin: 0 0 0.15rem;
		font-size: 13px;
		color: var(--warning);
	}
	.counts {
		margin: 0 0 1rem;
		font-size: 12px;
		color: var(--text-muted);
	}
	.refresh {
		vertical-align: middle;
	}
	.badge-soft:disabled {
		opacity: 1;
		cursor: default;
	}
	.excluded {
		cursor: help;
	}
	.table-scroll {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
	}
	.table-scroll.bulk-open {
		padding-bottom: 3.5rem;
	}
	.landing {
		display: flex;
		flex-direction: column;
		align-items: center;
		text-align: center;
		padding-top: 3rem;
	}
	.landing-title {
		margin: 0;
		font-size: 2rem;
		font-weight: 700;
		color: var(--accent-text);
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
		flex-wrap: wrap;
		justify-content: center;
		gap: 0.6rem;
		margin-top: 1.25rem;
	}
</style>
