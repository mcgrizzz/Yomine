<script lang="ts">
	import { onMount } from 'svelte';
	import {
		dragHovering,
		fileResult,
		hydrate,
		initProgress,
		languageToolsStatus,
		lastError,
		notice,
		overlay,
		refreshMinedState,
		refreshTerms,
		rescanLibrary,
		shownView
	} from '$lib/stores';
	import AboutModal from '$lib/components/AboutModal.svelte';
	import AnkiSettingsModal from '$lib/components/AnkiSettingsModal.svelte';
	import AppearanceModal from '$lib/components/AppearanceModal.svelte';
	import AsbplayerModal from '$lib/components/AsbplayerModal.svelte';
	import AutoModeModal from '$lib/components/AutoModeModal.svelte';
	import BatchRecovery from '$lib/components/BatchRecovery.svelte';
	import CloseGuard from '$lib/components/CloseGuard.svelte';
	import EpubChapterPickerModal from '$lib/components/EpubChapterPickerModal.svelte';
	import FileView from '$lib/components/FileView.svelte';
	import FrequencyAnalyzerModal from '$lib/components/FrequencyAnalyzerModal.svelte';
	import FrequencyWeightsModal from '$lib/components/FrequencyWeightsModal.svelte';
	import HarvestRunView from '$lib/components/HarvestRunView.svelte';
	import HistoryView from '$lib/components/HistoryView.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import IgnoreListModal from '$lib/components/IgnoreListModal.svelte';
	import LibraryView from '$lib/components/LibraryView.svelte';
	import LocalMediaModal from '$lib/components/LocalMediaModal.svelte';
	import MatchingSettingsModal from '$lib/components/MatchingSettingsModal.svelte';
	import MiningSettingsModal from '$lib/components/MiningSettingsModal.svelte';
	import PosFiltersModal from '$lib/components/PosFiltersModal.svelte';
	import ProfilesModal from '$lib/components/ProfilesModal.svelte';
	import SettingsWindow from '$lib/components/SettingsWindow.svelte';
	import SetupBanner from '$lib/components/SetupBanner.svelte';
	import SetupChecklistModal from '$lib/components/SetupChecklistModal.svelte';
	import TextFiltersModal from '$lib/components/TextFiltersModal.svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import WebsocketSettingsModal from '$lib/components/WebsocketSettingsModal.svelte';

	onMount(hydrate);

	const toolsError = $derived(
		typeof $languageToolsStatus === 'object' ? $languageToolsStatus.error : null
	);

	function onKeydown(e: KeyboardEvent) {
		if (e.key !== 'F5' && !(e.key.toLowerCase() === 'r' && (e.ctrlKey || e.metaKey))) return;
		e.preventDefault();
		if ($shownView === 'file') void refreshTerms();
		if ($shownView === 'library') void rescanLibrary();
	}
</script>

<BatchRecovery />
<CloseGuard />

<svelte:window onkeydown={onKeydown} onfocus={() => void refreshMinedState()} />

<div class="app-shell">
	<TopBar />
	<SetupBanner />

	<main class="app-main">
		{#if toolsError}
			<p class="error">Failed to load language tools: {toolsError}</p>
		{:else if $shownView === 'file' && $fileResult}
			<FileView file={$fileResult} />
		{:else if $shownView === 'harvest'}
			<HarvestRunView />
		{:else if $shownView === 'history'}
			<HistoryView />
		{:else}
			<LibraryView />
		{/if}
	</main>

	<SetupChecklistModal />
	<ProfilesModal />
	<AsbplayerModal />
	<AboutModal />
	<SettingsWindow>
		<AppearanceModal />
		<AnkiSettingsModal />
		<LocalMediaModal />
		<WebsocketSettingsModal />
		<AutoModeModal />
		<FrequencyWeightsModal />
		<MiningSettingsModal />
		<PosFiltersModal />
		<TextFiltersModal />
		<IgnoreListModal />
		<MatchingSettingsModal />
	</SettingsWindow>
	<EpubChapterPickerModal />
	<FrequencyAnalyzerModal />

	{#if $lastError}
		<div class="error-banner" role="alert">
			<strong>{$lastError.title}</strong>
			<span>{$lastError.message}</span>
			{#if $lastError.detail}<span class="detail">{$lastError.detail}</span>{/if}
			<button class="btn-icon btn-sm" onclick={() => lastError.set(null)} aria-label="Dismiss"
				><Icon name="x" /></button
			>
		</div>
	{/if}

	{#if $notice}
		<div class="notice" role="status">{$notice}</div>
	{/if}

	{#if $dragHovering}
		<div class="drop-overlay">
			<div class="drop-card">Drop to open</div>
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
		z-index: var(--z-toast);
	}
	.error-banner strong {
		color: var(--danger);
	}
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
		z-index: var(--z-toast);
	}
	.error-banner .detail {
		color: var(--text-muted);
		font-size: 0.85rem;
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
		pointer-events: none;
		z-index: var(--z-drop);
	}
	.drop-card {
		padding: 2rem 3rem;
		font-size: 1.5rem;
		font-weight: 600;
		color: var(--accent-text);
		background: var(--bg-raised);
		border: 2px dashed var(--accent);
		border-radius: var(--radius);
	}
</style>
