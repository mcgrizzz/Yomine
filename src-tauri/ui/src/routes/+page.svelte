<script lang="ts">
	import { onMount } from 'svelte';
	import {
		dragHovering,
		fileResult,
		hydrate,
		languageToolsStatus,
		overlay,
		refreshMinedState,
		refreshTerms,
		rescanLibrary,
		shownView
	} from '$lib/stores';
	import AboutModal from '$lib/components/app/AboutModal.svelte';
	import AnkiSettingsModal from '$lib/components/settings/AnkiSettingsModal.svelte';
	import AppearanceModal from '$lib/components/settings/AppearanceModal.svelte';
	import AsbplayerModal from '$lib/components/browser/AsbplayerModal.svelte';
	import AutoModeModal from '$lib/components/settings/AutoModeModal.svelte';
	import BatchRecovery from '$lib/components/batch/BatchRecovery.svelte';
	import CloseGuard from '$lib/components/app/CloseGuard.svelte';
	import EpubChapterPickerModal from '$lib/components/file/EpubChapterPickerModal.svelte';
	import FileView from '$lib/components/file/FileView.svelte';
	import FrequencyAnalyzerModal from '$lib/components/app/FrequencyAnalyzerModal.svelte';
	import FrequencyWeightsModal from '$lib/components/settings/FrequencyWeightsModal.svelte';
	import HarvestRunView from '$lib/components/harvest/HarvestRunView.svelte';
	import HistoryView from '$lib/components/history/HistoryView.svelte';
	import IgnoreListModal from '$lib/components/settings/IgnoreListModal.svelte';
	import LibraryView from '$lib/components/library/LibraryView.svelte';
	import LocalMediaModal from '$lib/components/settings/LocalMediaModal.svelte';
	import MatchingSettingsModal from '$lib/components/settings/MatchingSettingsModal.svelte';
	import Messages from '$lib/components/app/Messages.svelte';
	import MiningSettingsModal from '$lib/components/settings/MiningSettingsModal.svelte';
	import PosFiltersModal from '$lib/components/settings/PosFiltersModal.svelte';
	import ProfilesModal from '$lib/components/app/ProfilesModal.svelte';
	import SettingsWindow from '$lib/components/settings/SettingsWindow.svelte';
	import SetupBanner from '$lib/components/app/SetupBanner.svelte';
	import SetupChecklistModal from '$lib/components/app/SetupChecklistModal.svelte';
	import TextFiltersModal from '$lib/components/settings/TextFiltersModal.svelte';
	import TopBar from '$lib/components/app/TopBar.svelte';
	import WebsocketSettingsModal from '$lib/components/settings/WebsocketSettingsModal.svelte';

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

	<Messages />

	{#if $dragHovering}
		<div class="drop-overlay">
			<div class="drop-card">Drop to open</div>
		</div>
	{/if}

	{#if $overlay}
		<div class="overlay">{$overlay}</div>
	{/if}
</div>

<style>
	.error {
		color: var(--danger);
		overflow-y: auto;
		overflow-wrap: anywhere;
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
