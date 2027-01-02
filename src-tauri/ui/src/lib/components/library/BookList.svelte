<script lang="ts">
	import { bookKey } from '$lib/groups';
	import type { RecentFileEntry } from '$lib/ipc';
	import { recentKey } from '$lib/recents';
	import { openRecentFile } from '$lib/stores';
	import GroupMenu from './GroupMenu.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import RecentCard from './RecentCard.svelte';

	let {
		books,
		onremove
	}: {
		books: RecentFileEntry[];
		/** Shown in place of the menu of every group. */
		onremove?: (key: string) => void;
	} = $props();
</script>

<ul>
	{#each books as entry (recentKey(entry))}
		<li>
			<RecentCard {entry} onopen={() => void openRecentFile(entry)} />
			<span class="action">
				{#if onremove}
					<button
						class="btn-icon btn-sm"
						title="Remove from group"
						aria-label="Remove {entry.title} from group"
						onclick={() => onremove(bookKey(entry))}><Icon name="x" size={14} /></button
					>
				{:else}
					<GroupMenu keys={[bookKey(entry)]} what={entry.title || 'this book'} compact />
				{/if}
			</span>
		</li>
	{/each}
</ul>

<style>
	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(26rem, 100%), 1fr));
		gap: 0.5rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		position: relative;
		min-width: 0;
	}
	li > :global(.card) {
		padding-right: 2.6rem;
	}
	.action {
		position: absolute;
		top: 0.35rem;
		right: 0.4rem;
	}
</style>
