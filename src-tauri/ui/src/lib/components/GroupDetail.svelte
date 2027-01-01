<script lang="ts">
	import type { ResolvedGroup } from '$lib/groups';
	import { describeProgress, sortBooks, sortItems } from '$lib/library';
	import { plural } from '$lib/plural';
	import {
		deleteGroup,
		libraryLayout,
		librarySettled,
		librarySort,
		pickedVideos,
		pickVideos,
		renameGroup,
		setInGroup,
		titleLanguage
	} from '$lib/stores';
	import BookList from './BookList.svelte';
	import ConfirmButton from './ConfirmButton.svelte';
	import GroupNameForm from './GroupNameForm.svelte';
	import Icon from './Icon.svelte';
	import LibraryCard from './LibraryCard.svelte';
	import Shelf from './Shelf.svelte';

	let { group }: { group: ResolvedGroup } = $props();

	const members = $derived(group.items.length + group.books.length + group.missing.length);
	const facts = $derived(
		[
			plural(members, 'item'),
			group.files > 0 && describeProgress(group.mined, group.files, 'video')
		]
			.filter(Boolean)
			.join(' · ')
	);
	const items = $derived(sortItems(group.items, $librarySort, $titleLanguage));
	const books = $derived(sortBooks(group.books, $librarySort, $titleLanguage));
	const picked = $derived(group.videos.filter((v) => $pickedVideos.has(v.path)).length);
	const unmined = $derived(group.videos.filter((v) => v.cards === 0 && !$pickedVideos.has(v.path)));

	let renaming = $state(false);
	const takeOut = (keys: string[]) => void setInGroup(group.id, keys, false);
</script>

<header>
	<div class="detail-top">
		<div class="detail-names">
			{#if renaming}
				<div class="rename">
					<GroupNameForm
						value={group.name}
						action="Save"
						autofocus
						onsave={(name) => {
							renaming = false;
							void renameGroup(group.id, name);
						}}
						oncancel={() => (renaming = false)}
					/>
				</div>
			{:else}
				<h1 class="truncate" title={group.name}>{group.name}</h1>
			{/if}
			<p class="detail-facts">{facts}</p>
		</div>
		<span class="detail-actions">
			<button class="btn-ghost btn-sm" disabled={renaming} onclick={() => (renaming = true)}
				>Rename</button
			>
			<ConfirmButton
				class="btn-ghost btn-sm"
				armedClass="btn-secondary btn-danger btn-sm"
				title="Deletes only the group. Everything in it stays in the Library."
				confirm="Delete this group?"
				onconfirm={() => void deleteGroup(group.id)}>Delete group</ConfirmButton
			>
		</span>
	</div>
	<div class="detail-line">
		{#if picked > 0}
			<button class="btn-secondary" onclick={() => pickVideos(group.videos, false)}
				>Select none</button
			>
		{:else}
			<button
				class="btn-secondary"
				disabled={group.videos.length === 0}
				onclick={() => pickVideos(group.videos, true)}>Select all</button
			>
		{/if}
		<button
			class="btn-ghost"
			disabled={unmined.length === 0}
			title="Selects what you haven't mined yet"
			onclick={() => pickVideos(unmined, true)}>Select unmined</button
		>
		{#if picked > 0}<span class="detail-facts" role="status">{picked} selected</span>{/if}
	</div>
</header>

<div class="scroll">
	{#if group.missing.length > 0}
		{#if $librarySettled}
			<div class="missing">
				<span>{plural(group.missing.length, 'unavailable item')}</span>
				<button
					class="btn-ghost btn-sm"
					title="Takes out what the Library can't find. If its drive is only unplugged, leave it and it comes back."
					onclick={() => takeOut(group.missing)}>Remove unavailable</button
				>
			</div>
		{:else}
			<p class="missing" role="status">Listing the Library…</p>
		{/if}
	{/if}
	{#if group.items.length > 0}
		<Shelf>
			{#each items as item (item.key)}
				<li class="member {$libraryLayout}">
					<LibraryCard {item} list={$libraryLayout === 'list'} />
					<button
						class="btn-icon btn-sm remove"
						title="Remove from group"
						aria-label="Remove {item.title} from group"
						onclick={() => takeOut([item.key])}><Icon name="x" size={14} /></button
					>
				</li>
			{/each}
		</Shelf>
	{/if}
	{#if group.books.length > 0}
		<section>
			{#if group.items.length > 0}<h2>Books</h2>{/if}
			<BookList {books} onremove={(key) => takeOut([key])} />
		</section>
	{/if}
	{#if members === 0}
		<p class="empty">
			Nothing in this group yet. Select shows or films in the Library, then use Add to group. Each
			book has its own Groups button.
		</p>
	{/if}
</div>

<style>
	header {
		display: grid;
		flex-shrink: 0;
		gap: 0.6rem;
		margin-bottom: 1rem;
		padding: 1rem 1.1rem;
		background: var(--bg-panel);
		border-radius: 12px;
	}
	header > div {
		min-width: 0;
	}
	.rename {
		display: grid;
		align-items: center;
		max-width: 28rem;
		min-height: 2.16rem;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		margin: 0 -0.75rem 0 -4px;
		padding: 4px 0.75rem 0 4px;
	}
	.missing {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 1.6rem;
		margin: 0 0 0.75rem;
		font-size: 0.8rem;
		color: var(--quiet);
	}
	.member {
		position: relative;
	}
	.member.list {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.25rem;
	}
	.member.grid .remove {
		position: absolute;
		top: 0.5rem;
		right: 0.5rem;
		color: var(--text);
		background: color-mix(in srgb, var(--bg-panel) 88%, transparent);
	}
	.grid .remove {
		opacity: 0;
		transition: opacity 0.12s;
	}
	.member:hover .remove,
	.member:focus-within .remove {
		opacity: 1;
	}
	section {
		margin-top: 2rem;
	}
	section:first-child {
		margin-top: 0;
	}
	h2 {
		margin: 0 0 0.5rem;
		font-size: 1rem;
		font-weight: 600;
	}
	.empty {
		max-width: 34rem;
		margin: 3rem auto;
		text-align: center;
		color: var(--text-muted);
	}
</style>
