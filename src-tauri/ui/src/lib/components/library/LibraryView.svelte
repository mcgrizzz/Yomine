<script module lang="ts">
	let scrolled = 0;
</script>

<script lang="ts">
	import {
		harvestable,
		nextUnmined,
		rowsOf,
		sortBooks,
		sortEntries,
		sortItems,
		type LibraryItem
	} from '$lib/library';
	import { baseName } from '$lib/paths';
	import type { RecentFileEntry } from '$lib/ipc';
	import { withoutCopies } from '$lib/recents';
	import {
		addFolder,
		closeTemporary,
		createGroup,
		groups,
		library,
		libraryFilter,
		libraryLayout,
		libraryListing,
		libraryLoading,
		librarySearch,
		librarySort,
		loadAndStore,
		matchingResult,
		openAndProcessFile,
		openedGroup,
		openedItem,
		openFolder,
		saveFolder,
		temporaryRoots,
		titleLanguage
	} from '$lib/stores';
	import { textMatches } from '$lib/table';
	import BookList from './BookList.svelte';
	import BrowserStrip from '$lib/components/browser/BrowserStrip.svelte';
	import GroupCard from './GroupCard.svelte';
	import GroupDetail from './GroupDetail.svelte';
	import GroupNameForm from './GroupNameForm.svelte';
	import HarvestTray from '$lib/components/harvest/HarvestTray.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import LibraryCard from './LibraryCard.svelte';
	import LibraryDetail from './LibraryDetail.svelte';
	import LibraryTools from './LibraryTools.svelte';
	import ManageFoldersModal from './ManageFoldersModal.svelte';
	import OtherFiles from './OtherFiles.svelte';
	import Shelf from './Shelf.svelte';

	const items = $derived($library.items);
	const opened = $derived(items.find((i) => i.key === $openedItem) ?? null);
	const group = $derived($groups.find((g) => g.id === $openedGroup) ?? null);
	const search = $derived($librarySearch.trim());

	const matches = (item: LibraryItem) =>
		search === '' ||
		textMatches(item.title, search) ||
		textMatches(item.secondary ?? '', search) ||
		rowsOf(item).some((r) => r.video && textMatches(baseName(r.video.path), search));
	const shown = $derived(
		sortItems(
			items.filter((i) => ($libraryFilter === 'all' || i.kind === $libraryFilter) && matches(i)),
			$librarySort,
			$titleLanguage
		)
	);
	const isGroups = $derived($libraryFilter === 'group');
	const shownGroups = $derived(
		isGroups
			? sortEntries(
					$groups.filter((g) => search === '' || textMatches(g.name, search)),
					$librarySort,
					$titleLanguage,
					(g) => g.name,
					(g) => g.videos
				)
			: []
	);
	const named = (entries: RecentFileEntry[]) =>
		withoutCopies(entries).filter(
			(e) => search === '' || textMatches(e.title || e.file_path, search)
		);
	const books = $derived(
		['all', 'book'].includes($libraryFilter)
			? sortBooks(named($library.books), $librarySort, $titleLanguage)
			: []
	);
	const others = $derived($libraryFilter === 'all' ? named($library.others) : []);

	const selectable = $derived(
		isGroups
			? [...new Map(shownGroups.flatMap((g) => g.videos).map((v) => [v.path, v])).values()]
			: shown.flatMap((i) => harvestable(rowsOf(i)))
	);

	const upNext = $derived.by(() => {
		for (const item of items) {
			if (item.kind !== 'show' || item.openedAt === null) continue;
			const row = nextUnmined(item);
			if (row?.open) return { item, row, open: row.open };
		}
		return null;
	});

	let managing = $state(false);
	let naming = $state(false);
	function nameGroup() {
		libraryFilter.set('group');
		naming = true;
	}

	$effect(() => {
		void $openedItem;
		return () => matchingResult.set(null);
	});

	let scroller = $state<HTMLElement | null>(null);
	$effect(() => {
		if (scroller) scroller.scrollTop = scrolled;
	});
</script>

{#if opened}
	<LibraryDetail item={opened} />
{:else if group}
	<GroupDetail {group} />
{:else}
	<LibraryTools {selectable} onnewgroup={nameGroup} onmanagefolders={() => (managing = true)} />
	<BrowserStrip />

	<div class="scroll" bind:this={scroller} onscroll={(e) => (scrolled = e.currentTarget.scrollTop)}>
		{#each $temporaryRoots as root (root)}
			<div class="callout">
				<span class="lead">Temporary folder</span>
				<span class="what truncate" title={root}>{baseName(root)}</span>
				<button class="btn-secondary btn-sm" onclick={() => void saveFolder(root)}
					>Save folder</button
				>
				<button
					class="btn-icon btn-sm"
					aria-label="Close {baseName(root)}"
					onclick={() => closeTemporary(root)}><Icon name="x" size={14} /></button
				>
			</div>
		{/each}
		{#if upNext && search === '' && ['all', upNext.item.kind].includes($libraryFilter)}
			<button
				type="button"
				class="callout continue"
				onclick={() => void loadAndStore(upNext.open.path, upNext.open.mode)}
			>
				<span class="lead"><Icon name="play" size={14} /> Continue</span>
				<span class="what truncate"
					><span lang={$titleLanguage}>{upNext.item.title}</span> · {upNext.row.label}{upNext.row
						.name
						? `, ${upNext.row.name}`
						: ''}</span
				>
				<span class="resume" aria-hidden="true">Resume <Icon name="right" size={14} /></span>
			</button>
		{/if}

		{#if isGroups}
			{#if naming}
				<div class="naming">
					<GroupNameForm
						action="Create"
						autofocus
						onsave={(name) => {
							naming = false;
							librarySearch.set('');
							void createGroup(name);
						}}
						oncancel={() => (naming = false)}
					/>
				</div>
			{/if}
			{#if shownGroups.length > 0}
				<Shelf>
					{#each shownGroups as group (group.id)}
						<li><GroupCard {group} list={$libraryLayout === 'list'} /></li>
					{/each}
				</Shelf>
			{:else if $groups.length > 0}
				<div class="empty"><p>Nothing here matches.</p></div>
			{:else if !naming}
				<div class="empty">
					<p>Groups keep shows, films and books together, so you can harvest them in one click.</p>
					<button class="btn-secondary" onclick={nameGroup}><Icon name="plus" />New group</button>
				</div>
			{/if}
		{:else if shown.length > 0}
			<Shelf>
				{#each shown as item (item.key)}
					<li><LibraryCard {item} list={$libraryLayout === 'list'} /></li>
				{/each}
			</Shelf>
		{:else if others.length + books.length === 0}
			<div class="empty">
				{#if $libraryLoading || $libraryListing}
					<p>Loading your Library…</p>
				{:else if $libraryFilter === 'book' && $library.books.length === 0}
					<p>No books opened yet — open an EPUB from + Add to read it here.</p>
				{:else if items.length + $library.books.length + $library.others.length > 0}
					<p>Nothing here matches.</p>
					<button
						class="btn-secondary"
						onclick={() => {
							librarySearch.set('');
							libraryFilter.set('all');
						}}>Show everything</button
					>
				{:else}
					<h1>Your Library is empty</h1>
					<p>Add the folder your shows are in, or open one file. You can also drop either here.</p>
					<div class="starts">
						<button class="btn-primary" onclick={addFolder}>Add folder…</button>
						<button class="btn-secondary" onclick={openAndProcessFile}>Open file…</button>
						<button class="btn-ghost" onclick={openFolder}>Open a folder without saving it…</button>
					</div>
				{/if}
			</div>
		{/if}

		{#if books.length > 0}
			<section class="files">
				{#if $libraryFilter === 'all'}<h2>Books</h2>{/if}
				<BookList {books} />
			</section>
		{/if}

		{#if $libraryFilter === 'all'}
			<OtherFiles {others} unmatched={named($library.unmatched)} items={shown} />
		{/if}
	</div>
{/if}
{#if managing}<ManageFoldersModal onclose={() => (managing = false)} />{/if}
<HarvestTray />

<style>
	p {
		margin: 0;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		margin: 0 -0.75rem 0 -4px;
		padding: 4px 0.75rem 0 4px;
	}
	.callout {
		margin-bottom: 0.75rem;
	}
	.lead {
		flex-shrink: 0;
		font-weight: 600;
	}
	.what {
		flex: 1;
	}
	.continue {
		width: 100%;
		padding-right: 0.9rem;
		text-align: left;
		border: none;
		transition: background-color 0.12s;
	}
	.continue:hover:not(:disabled),
	.continue:focus-visible {
		background: var(--hover);
	}
	.continue .lead,
	.resume {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}
	.continue .lead {
		color: var(--accent-text);
	}
	.resume {
		flex-shrink: 0;
		gap: 0.2rem;
		color: var(--quiet);
		transition: color 0.12s;
	}
	.continue:hover .resume,
	.continue:focus-visible .resume {
		color: var(--accent-text);
	}
	.naming {
		max-width: 26rem;
		margin-bottom: 1rem;
	}
	.empty {
		display: grid;
		justify-items: center;
		gap: 0.75rem;
		padding: 4rem 1rem;
		text-align: center;
		color: var(--text-muted);
	}
	h1 {
		margin: 0;
		font-size: 1.5rem;
		color: var(--text);
	}
	.starts {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0.6rem;
		margin-top: 0.5rem;
	}
	.files:not(:first-child) {
		margin-top: 2rem;
	}
	h2 {
		margin: 0 0 0.5rem;
		font-size: 1rem;
		font-weight: 600;
	}
</style>
