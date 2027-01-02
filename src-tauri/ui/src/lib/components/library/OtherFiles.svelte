<script lang="ts">
	import {
		groupSuggestions,
		rowsOf,
		titlesOf,
		type LibraryItem,
		type Suggestion
	} from '$lib/library';
	import type { RecentFileEntry } from '$lib/ipc';
	import { plural } from '$lib/plural';
	import { recentKey } from '$lib/recents';
	import {
		confirming,
		confirmSuggestions,
		matching,
		matchingResult,
		matchUnmatched,
		mediaSuggestions,
		openedItem,
		openRecentFile,
		titleLanguage
	} from '$lib/stores';
	import Icon from '$lib/components/shared/Icon.svelte';
	import RecentCard from './RecentCard.svelte';
	import UnmatchedChip from './UnmatchedChip.svelte';

	let {
		others,
		unmatched,
		items
	}: {
		others: RecentFileEntry[];
		unmatched: RecentFileEntry[];
		items: LibraryItem[];
	} = $props();

	const guessed = $derived.by(() => {
		const { suggested, rest } = groupSuggestions(unmatched, $mediaSuggestions);
		return { suggested, rest: rest.filter((e) => others.includes(e)) };
	});
	const guessFor = ({ fingerprint }: RecentFileEntry) =>
		fingerprint ? $mediaSuggestions[fingerprint] : undefined;
	const NAMED = 5;
	const inFolders = $derived(
		items.filter((i) => rowsOf(i).some((r) => r.unmatched && !guessFor(r.unmatched)))
	);
	const guesses = $derived(guessed.suggested.reduce((n, s) => n + s.files.length, 0));
	const guessedTitle = ({ work }: Suggestion) => titlesOf(work, $titleLanguage).title;
</script>

{#snippet other(entry: RecentFileEntry)}
	<li>
		<RecentCard {entry} onopen={() => void openRecentFile(entry)} />
		<span class="match"><UnmatchedChip {entry} /></span>
	</li>
{/snippet}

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

<style>
	ul,
	p {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.files:not(:first-child) {
		margin-top: 2rem;
	}
	.count {
		font-size: 0.8rem;
		white-space: nowrap;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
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
	.elsewhere {
		margin-top: 0.75rem;
		font-size: 0.85rem;
		color: var(--quiet);
	}
	li {
		position: relative;
	}
	.match {
		position: absolute;
		right: 0.6rem;
		bottom: 0.4rem;
	}
	h2 {
		margin: 0;
		font-size: 1rem;
		font-weight: 600;
	}
	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(26rem, 100%), 1fr));
		gap: 0.5rem;
	}
</style>
