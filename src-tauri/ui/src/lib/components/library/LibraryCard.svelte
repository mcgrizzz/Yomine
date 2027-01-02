<script lang="ts">
	import {
		describeMined,
		harvestable,
		isPending,
		minedRows,
		rowsOf,
		type LibraryItem
	} from '$lib/library';
	import { posterFor } from '$lib/poster.svelte';
	import { libraryFinding, libraryListing, openedItem, titleLanguage } from '$lib/stores';
	import PickCard from './PickCard.svelte';

	let { item, list }: { item: LibraryItem; list: boolean } = $props();

	const rows = $derived(rowsOf(item));
	const pending = $derived(isPending(item, $libraryListing, $libraryFinding));
	const mined = $derived(minedRows(item));
	const progress = $derived(pending ? 'Listing its files…' : describeMined(item));

	const poster = posterFor(() => (list ? null : item.work));
</script>

<PickCard
	{list}
	title={item.title}
	secondary={item.secondary}
	videos={harvestable(rows)}
	{progress}
	short={mined > 0 ? `${mined}/${rows.length} mined` : null}
	mined={mined / rows.length}
	{pending}
	opens={item.kind === 'show' ? 'Episodes' : 'Open'}
	onopen={() => openedItem.set(item.key)}
>
	{#snippet art()}
		{#if poster.image}
			<img src={poster.image} alt="" />
		{:else}
			<span class="blank" lang={$titleLanguage}>{item.title}</span>
		{/if}
	{/snippet}
</PickCard>

<style>
	img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.blank {
		position: absolute;
		inset: 0;
		display: grid;
		align-content: center;
		overflow: hidden;
		padding: 2.2rem 0.8rem 1rem;
		font-weight: 600;
		line-height: 1.4;
		text-align: center;
		overflow-wrap: anywhere;
		color: color-mix(in srgb, var(--text) 80%, transparent);
	}
</style>
