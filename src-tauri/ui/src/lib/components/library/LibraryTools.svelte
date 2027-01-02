<script lang="ts">
	import type { HarvestVideo, LibrarySort } from '$lib/library';
	import {
		addFolder,
		libraryChecking,
		libraryFilter,
		libraryFinding,
		libraryLayout,
		libraryListing,
		librarySearch,
		librarySort,
		libraryTileSize,
		openAndProcessFile,
		openAsbplayerModal,
		pickedVideos,
		pickVideos,
		playerStatus,
		rescanLibrary,
		settings,
		titleLanguage,
		tray,
		type LibraryFilter
	} from '$lib/stores';
	import GroupMenu from './GroupMenu.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import Popover from '$lib/components/shared/Popover.svelte';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	let {
		selectable,
		onnewgroup,
		onmanagefolders
	}: {
		selectable: HarvestVideo[];
		onnewgroup: () => void;
		onmanagefolders: () => void;
	} = $props();

	const FILTERS: [LibraryFilter, string][] = [
		['all', 'All'],
		['show', 'Shows'],
		['film', 'Films'],
		['book', 'Books'],
		['group', 'Groups']
	];

	const SORTS: Record<LibrarySort, string> = {
		opened: 'Last opened',
		title: 'Title',
		mined: 'Least mined'
	};

	const ROOM_FOR_WORDS = 1160;
	let width = $state(Infinity);
	const narrow = $derived(width < ROOM_FOR_WORDS);

	const isGroups = $derived($libraryFilter === 'group');
	const picked = $derived(selectable.filter((v) => $pickedVideos.has(v.path)));
	const pickedKeys = $derived([...new Set(picked.map((v) => v.show))]);

	const roots = $derived($settings?.pool.roots ?? []);
	const busy = $derived(
		$libraryListing
			? 'Listing folders…'
			: $libraryFinding
				? 'Looking for more episodes…'
				: $libraryChecking
					? 'Checking for subtitles inside videos…'
					: null
	);
	const lookAgain = "Look for new files in your folders and beside the files you've opened (F5)";
</script>

<div class="tools" class:narrow bind:clientWidth={width}>
	<div class="filter-pills" role="group" aria-label="Show">
		{#each FILTERS as [value, label] (value)}
			<button aria-pressed={$libraryFilter === value} onclick={() => libraryFilter.set(value)}
				>{label}</button
			>
		{/each}
	</div>
	<label class="search-field">
		<Icon name="search" />
		<input
			type="search"
			placeholder="Search"
			aria-label="Search the Library"
			bind:value={$librarySearch}
		/>
		{#if $librarySearch}
			<button
				class="btn-icon btn-sm"
				aria-label="Clear the search"
				onclick={() => librarySearch.set('')}><Icon name="x" size={14} /></button
			>
		{/if}
	</label>
	<span class="actions">
		{#if picked.length > 0}
			<button
				class="btn-ghost"
				title="Unselects what's shown here. Anything the filter or search hides stays selected."
				onclick={() => pickVideos(selectable, false)}>Select none</button
			>
			{#if !isGroups}
				<GroupMenu
					selection
					compact={narrow}
					keys={pickedKeys}
					what={pickedKeys.length === 1
						? 'the selected item'
						: `the ${pickedKeys.length} selected items`}
				/>
			{/if}
		{:else}
			<button
				class="btn-ghost"
				disabled={selectable.length === 0}
				title="Selects every video of what's shown here that can be harvested"
				onclick={() => pickVideos(selectable, true)}>Select all</button
			>
		{/if}
		{#if isGroups}
			{#if narrow}
				<button class="btn-icon" title="New group" aria-label="New group" onclick={onnewgroup}
					><Icon name="groups" /></button
				>
			{:else}
				<button class="btn-ghost" onclick={onnewgroup}><Icon name="plus" />New group</button>
			{/if}
		{/if}
		<Popover
			label="Sort by: {SORTS[$librarySort]}"
			title="Sort by: {SORTS[$librarySort]}"
			kind="btn-secondary"
			menu
		>
			{#snippet trigger()}
				<Icon name="sort" />{SORTS[$librarySort]}
				<span class="caret"><Icon name="down" size={13} /></span>
			{/snippet}
			{#snippet children(close)}
				{#each Object.entries(SORTS) as [value, label] (value)}
					<button
						class="pop-item"
						aria-pressed={$librarySort === value}
						onclick={() => (librarySort.set(value as LibrarySort), close())}
						><span class="pop-mark"
							>{#if $librarySort === value}<Icon name="check" size={14} />{/if}</span
						>{label}</button
					>
				{/each}
			{/snippet}
		</Popover>
		<Segmented
			label="Layout"
			value={$libraryLayout}
			options={[
				{ value: 'grid', label: 'Grid', icon: 'grid' },
				{ value: 'list', label: 'List', icon: 'list' }
			]}
			onchange={(layout) => libraryLayout.set(layout)}
		/>
		<Popover label="View options" title="View options" kind="btn-icon">
			{#snippet trigger()}<Icon name="options" size={16} />{/snippet}
			<div class="view">
				{#if $libraryLayout === 'grid'}
					<span class="pop-label">Grid size</span>
					<Segmented
						label="Grid size"
						value={$libraryTileSize}
						options={[
							{ value: 'small', label: 'Small' },
							{ value: 'medium', label: 'Medium' },
							{ value: 'large', label: 'Large' }
						]}
						onchange={(size) => libraryTileSize.set(size)}
					/>
				{/if}
				<span class="pop-label">Titles</span>
				<Segmented
					label="Titles"
					value={$titleLanguage}
					options={[
						{ value: 'ja', label: '日本語' },
						{ value: 'en', label: 'English' }
					]}
					onchange={(language) => titleLanguage.set(language)}
				/>
			</div>
		</Popover>
		<Popover label="Add" icon="plus" kind="btn-secondary" menu>
			{#snippet children(close)}
				{@const run = (action: () => unknown) => (close(), void action())}
				<button class="pop-item" onclick={() => run(openAndProcessFile)}
					><Icon name="file" /> Open file…</button
				>
				<button class="pop-item" onclick={() => run(addFolder)}
					><Icon name="folder-add" /> Add folder…</button
				>
				<button class="pop-item" onclick={() => run(onnewgroup)}
					><Icon name="groups" /> New group…</button
				>
				{#if $playerStatus.ws_clients > 0}
					<button class="pop-item" onclick={() => run(openAsbplayerModal)}
						><Icon name="browser" /> Load from browser (asbplayer)…</button
					>
				{/if}
				<div class="pop-sep"></div>
				<button class="pop-item" onclick={() => run(onmanagefolders)}
					><Icon name="folder" /> Manage folders{roots.length > 0
						? ` (${roots.length})`
						: ''}…</button
				>
			{/snippet}
		</Popover>
		<button
			class="btn-icon"
			class:busy
			title={busy ?? lookAgain}
			aria-label="Rescan"
			disabled={$libraryListing}
			onclick={() => void rescanLibrary()}><Icon name="refresh" size={16} /></button
		>
		<span class="visually-hidden" role="status">{busy ?? ''}</span>
		<span class="visually-hidden" role="status">{$tray.length} selected</span>
	</span>
</div>

<style>
	.tools {
		display: flex;
		flex-shrink: 0;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.75rem;
		padding-bottom: 0.9rem;
	}
	.search-field {
		flex: 1 1 7rem;
		max-width: 22rem;
	}
	.actions {
		display: inline-flex;
		flex-shrink: 0;
		align-items: center;
		gap: 0.5rem;
		margin-left: auto;
	}
	.narrow .filter-pills button {
		padding-inline: 0.6rem;
	}
	.narrow .actions {
		justify-content: flex-end;
		gap: 0.3rem;
		min-width: 35rem;
	}
	.caret {
		opacity: 0.7;
	}
	.view {
		display: grid;
		grid-template-columns: auto auto;
		align-items: center;
		gap: 0.7rem 1.25rem;
	}
	.view > :global([role='radiogroup']) {
		justify-self: end;
	}
	.busy > :global(svg) {
		animation: turn 1.6s linear infinite;
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}
</style>
