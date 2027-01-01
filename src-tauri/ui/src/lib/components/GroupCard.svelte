<script lang="ts">
	import type { ResolvedGroup } from '$lib/groups';
	import { describeProgress } from '$lib/library';
	import { plural } from '$lib/plural';
	import { openedGroup, posterOf } from '$lib/stores';
	import Icon from './Icon.svelte';
	import PickCard from './PickCard.svelte';

	let { group, list }: { group: ResolvedGroup; list: boolean } = $props();

	const MOST_POSTERS = 4;

	const members = $derived(group.items.length + group.books.length + group.missing.length);
	const progress = $derived(
		group.mined > 0
			? describeProgress(group.mined, group.files, 'video')
			: [plural(members, 'item'), group.files > 0 && plural(group.files, 'video')]
					.filter(Boolean)
					.join(' · ')
	);

	const works = $derived(JSON.stringify(group.items.flatMap((i) => i.work ?? [])));
	let posters = $state<string[]>([]);
	$effect(() => {
		posters = [];
		if (list) return;
		const from = JSON.parse(works);
		let current = true;
		void (async () => {
			const found: string[] = [];
			for (const work of from) {
				const image = await posterOf(work);
				if (!current) return;
				if (image) found.push(image);
				if (found.length === MOST_POSTERS) break;
			}
			posters = found;
		})();
		return () => (current = false);
	});
</script>

<PickCard
	{list}
	title={group.name}
	lang="ja"
	videos={group.videos}
	{progress}
	short={group.mined > 0 ? `${group.mined}/${group.files} mined` : plural(members, 'item')}
	mined={group.mined / group.files}
	opens="Members"
	onopen={() => openedGroup.set(group.id)}
>
	{#snippet art()}
		{#if posters.length > 0}
			<span class="collage" class:three={posters.length === 3}>
				{#each posters as poster, i (i)}<img src={poster} alt="" />{/each}
			</span>
		{:else}
			<span class="none"><Icon name="groups" size={44} /></span>
		{/if}
	{/snippet}
</PickCard>

<style>
	.collage {
		display: grid;
		grid-auto-rows: minmax(0, 1fr);
		grid-template-columns: repeat(auto-fit, minmax(34%, 1fr));
		gap: 2px;
		height: 100%;
	}
	.three img:first-child {
		grid-row: span 2;
	}
	img {
		display: block;
		width: 100%;
		height: 100%;
		min-height: 0;
		object-fit: cover;
	}
	.none {
		display: grid;
		place-items: center;
		height: 100%;
		color: color-mix(in srgb, var(--text) 45%, transparent);
	}
</style>
