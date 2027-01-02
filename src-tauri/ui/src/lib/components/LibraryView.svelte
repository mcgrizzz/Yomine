<script module lang="ts">
	let scrolled = 0;
</script>

<script lang="ts">
	import {
		groupSuggestions,
		harvestable,
		nextUnmined,
		rowsOf,
		sortBooks,
		sortEntries,
		sortItems,
		titlesOf,
		type LibraryItem,
		type LibrarySort,
		type Suggestion
	} from '$lib/library';
	import { baseName } from '$lib/paths';
	import type { RecentFileEntry } from '$lib/ipc';
	import { plural } from '$lib/plural';
	import { recentKey, withoutCopies } from '$lib/recents';
	import {
		addFolder,
		closeTemporary,
		confirming,
		confirmSuggestions,
		createGroup,
		groups,
		library,
		libraryChecking,
		libraryFilter,
		libraryFinding,
		libraryLayout,
		libraryListing,
		libraryLoading,
		librarySearch,
		librarySort,
		libraryTileSize,
		loadAndStore,
		matching,
		matchingResult,
		matchUnmatched,
		mediaSuggestions,
		openAndProcessFile,
		openAsbplayerModal,
		openedGroup,
		openedItem,
		openFolder,
		openRecentFile,
		pickedVideos,
		pickVideos,
		playerStatus,
		rescanLibrary,
		saveFolder,
		settings,
		temporaryRoots,
		titleLanguage,
		tray,
		type LibraryFilter
	} from '$lib/stores';
	import { textMatches } from '$lib/table';
	import BookList from './BookList.svelte';
	import BrowserStrip from './BrowserStrip.svelte';
	import GroupCard from './GroupCard.svelte';
	import GroupDetail from './GroupDetail.svelte';
	import GroupMenu from './GroupMenu.svelte';
	import GroupNameForm from './GroupNameForm.svelte';
	import HarvestTray from './HarvestTray.svelte';
	import Icon from './Icon.svelte';
	import LibraryCard from './LibraryCard.svelte';
	import LibraryDetail from './LibraryDetail.svelte';
	import ManageFoldersModal from './ManageFoldersModal.svelte';
	import MediaMatchChip from './MediaMatchChip.svelte';
	import Popover from './Popover.svelte';
	import RecentCard from './RecentCard.svelte';
	import Segmented from './Segmented.svelte';
	import Shelf from './Shelf.svelte';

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
	/** Files in a folder above can be guessed too, but the rest of them are matched from there. */
	const unmatched = $derived($libraryFilter === 'all' ? named($library.unmatched) : []);
	const guessed = $derived.by(() => {
		const { suggested, rest } = groupSuggestions(unmatched, $mediaSuggestions);
		return { suggested, rest: rest.filter((e) => others.includes(e)) };
	});
	const guessFor = ({ fingerprint }: RecentFileEntry) =>
		fingerprint ? $mediaSuggestions[fingerprint] : undefined;
	const NAMED = 5;
	const inFolders = $derived(
		$libraryFilter === 'all'
			? shown.filter((i) => rowsOf(i).some((r) => r.unmatched && !guessFor(r.unmatched)))
			: []
	);
	const guesses = $derived(guessed.suggested.reduce((n, s) => n + s.files.length, 0));
	const guessedTitle = ({ work }: Suggestion) => titlesOf(work, $titleLanguage).title;

	const selectable = $derived(
		isGroups
			? [...new Map(shownGroups.flatMap((g) => g.videos).map((v) => [v.path, v])).values()]
			: shown.flatMap((i) => harvestable(rowsOf(i)))
	);
	const picked = $derived(selectable.filter((v) => $pickedVideos.has(v.path)));
	const pickedKeys = $derived([...new Set(picked.map((v) => v.show))]);

	const upNext = $derived.by(() => {
		for (const item of items) {
			if (item.kind !== 'show' || item.openedAt === null) continue;
			const row = nextUnmined(item);
			if (row?.open) return { item, row, open: row.open };
		}
		return null;
	});

	const roots = $derived($settings?.pool.roots ?? []);
	let managing = $state(false);
	let naming = $state(false);
	function nameGroup() {
		libraryFilter.set('group');
		naming = true;
	}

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

	$effect(() => {
		void $openedItem;
		return () => matchingResult.set(null);
	});

	let scroller = $state<HTMLElement | null>(null);
	$effect(() => {
		if (scroller) scroller.scrollTop = scrolled;
	});
</script>

{#snippet other(entry: RecentFileEntry)}
	{@const { fingerprint } = entry}
	{@const guess = guessFor(entry)}
	<li>
		<RecentCard {entry} onopen={() => void openRecentFile(entry)} />
		{#if fingerprint}
			<span class="match">
				<MediaMatchChip
					{fingerprint}
					match={guess ? { ...guess, fingerprint, matched_by: 'suggested' } : null}
					fileTitle={entry.title || baseName(entry.file_path)}
					right
				/>
			</span>
		{/if}
	</li>
{/snippet}

{#if opened}
	<LibraryDetail item={opened} />
{:else if group}
	<GroupDetail {group} />
{:else}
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
					<button class="btn-icon" title="New group" aria-label="New group" onclick={nameGroup}
						><Icon name="groups" /></button
					>
				{:else}
					<button class="btn-ghost" onclick={nameGroup}><Icon name="plus" />New group</button>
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
					<button class="pop-item" onclick={() => run(nameGroup)}
						><Icon name="groups" /> New group…</button
					>
					{#if $playerStatus.ws_clients > 0}
						<button class="pop-item" onclick={() => run(openAsbplayerModal)}
							><Icon name="browser" /> Load from browser (asbplayer)…</button
						>
					{/if}
					<div class="pop-sep"></div>
					<button class="pop-item" onclick={() => run(() => (managing = true))}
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

		{#if guesses + guessed.rest.length + inFolders.length > 0}
			<section class="files">
				<div class="head">
					<h2>{others.length > 0 ? 'Other files' : 'Unmatched files'}</h2>
					{#if guesses > 1}
						{@const [only, another] = guessed.suggested}
						<button
							class="btn-secondary btn-sm"
							disabled={$confirming !== null}
							title="Links each file to the show and episode guessed for it below"
							onclick={() => void confirmSuggestions(guessed.suggested)}
							><Icon name="check" size={14} />{another
								? `Confirm all ${guesses} suggested`
								: `Confirm all ${guesses} · ${guessedTitle(only)}`}</button
						>
					{/if}
					<button
						class="btn-ghost btn-sm"
						disabled={$matching !== null || $confirming !== null}
						title="Looks up every unmatched file you've opened or harvested on TMDB by its name"
						onclick={() => void matchUnmatched()}>Match unmatched</button
					>
					<span class="count" role="status"
						>{$matching
							? `Matching ${$matching.done} of ${$matching.total}… ${$matching.matched} matched`
							: $confirming
								? `Confirming ${$confirming.done} of ${$confirming.total}…`
								: ($matchingResult ?? '')}</span
					>
				</div>
				{#each guessed.suggested as suggestion (`${suggestion.work.kind}:${suggestion.work.tmdb_id}`)}
					{@const count = suggestion.files.length}
					<div class="guess">
						<h3 class="truncate" lang={$titleLanguage}>{guessedTitle(suggestion)}</h3>
						<span class="count">{plural(count, 'suggested file')}</span>
						{#if count > 1 && guessed.suggested.length > 1}
							<button
								class="btn-ghost btn-sm"
								disabled={$confirming !== null}
								onclick={() => void confirmSuggestions([suggestion])}>Confirm all {count}</button
							>
						{/if}
					</div>
					<ul>
						{#each suggestion.files as { entry } (recentKey(entry))}{@render other(entry)}{/each}
					</ul>
				{/each}
				{#if guessed.rest.length > 0}
					{#if guesses > 0}<div class="guess"><h3>No match yet</h3></div>{/if}
					<ul>
						{#each guessed.rest as entry (recentKey(entry))}{@render other(entry)}{/each}
					</ul>
				{/if}
				{#if inFolders.length > 0}
					<p class="elsewhere">
						{#each inFolders.slice(0, NAMED) as item, i (item.key)}{i > 0 ? ', ' : ''}<button
								class="btn-link"
								lang={$titleLanguage}
								onclick={() => openedItem.set(item.key)}>{item.title}</button
							>{/each}{inFolders.length > NAMED ? ` and ${inFolders.length - NAMED} more` : ''}
						{inFolders.length === 1 ? 'has' : 'have'} unmatched files too. Open one to match them.
					</p>
				{/if}
			</section>
		{/if}
	</div>
{/if}
{#if managing}<ManageFoldersModal onclose={() => (managing = false)} />{/if}
<HarvestTray />

<style>
	ul,
	p {
		margin: 0;
		padding: 0;
		list-style: none;
	}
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
	.count {
		font-size: 0.8rem;
		white-space: nowrap;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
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
	.head,
	.guess {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 2rem;
		margin-bottom: 0.4rem;
	}
	.guess {
		gap: 0.75rem;
		margin-top: 0.6rem;
	}
	h3 {
		margin: 0;
		font-size: 0.9rem;
		font-weight: 600;
	}
	.head h2 {
		margin: 0;
	}
	.elsewhere {
		margin-top: 0.75rem;
		font-size: 0.85rem;
		color: var(--quiet);
	}
	.files li {
		position: relative;
	}
	.match {
		position: absolute;
		right: 0.6rem;
		bottom: 0.4rem;
	}
	h2 {
		margin: 0 0 0.5rem;
		font-size: 1rem;
		font-weight: 600;
	}
	.files ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(26rem, 100%), 1fr));
		gap: 0.5rem;
	}
</style>
