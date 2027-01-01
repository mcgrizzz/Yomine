<script lang="ts">
	import { tick } from 'svelte';
	import type { ResolvedGroup } from '$lib/groups';
	import { describeProgress } from '$lib/library';
	import { plural } from '$lib/plural';
	import { deleteGroup, openedGroup, posterOf, renameGroup } from '$lib/stores';
	import DeleteGroupButton from './DeleteGroupButton.svelte';
	import GroupNameForm from './GroupNameForm.svelte';
	import Icon from './Icon.svelte';
	import PickCard from './PickCard.svelte';
	import Popover from './Popover.svelte';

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

	let root = $state<HTMLElement | null>(null);
	let open = $state(false);
	let renaming = $state(false);

	/** Saving can move this card, filter it out or remove it, which drops the focus. */
	async function save(change: Promise<unknown>) {
		const card = root;
		const entry = card?.closest('li');
		const neighbor = entry?.nextElementSibling ?? entry?.previousElementSibling;
		await change;
		await tick();
		const shown = card?.isConnected ? card : neighbor;
		shown?.scrollIntoView({ block: 'nearest' });
		if (document.activeElement === document.body)
			shown?.querySelector<HTMLElement>('.more button')?.focus();
	}
</script>

<div class="group" class:list bind:this={root}>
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
	<span class="more">
		<Popover
			label="More for {group.name}"
			title="More for {group.name}"
			kind="btn-icon btn-sm"
			menu={!renaming}
			bind:open={() => open, (now) => ((open = now), (renaming = false))}
		>
			{#snippet trigger()}<Icon name="more" size={16} />{/snippet}
			{#snippet children(close)}
				{#if renaming}
					<div class="rename">
						<GroupNameForm
							value={group.name}
							action="Save"
							autofocus
							onsave={(name) => (close(), void save(renameGroup(group.id, name)))}
							oncancel={close}
						/>
					</div>
				{:else}
					<button class="pop-item" onclick={() => (renaming = true)}>Rename</button>
					<DeleteGroupButton
						class="pop-item"
						armedClass="pop-item btn-danger"
						onconfirm={() => (close(), void save(deleteGroup(group.id)))}
					/>
				{/if}
			{/snippet}
		</Popover>
	</span>
</div>

<style>
	.group {
		--beside-title: 1.75rem;
		position: relative;
	}
	.more {
		position: absolute;
		right: 0;
		bottom: 1.4rem;
		display: grid;
	}
	.list {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.25rem;
	}
	.list .more {
		position: static;
	}
	.rename {
		width: 20rem;
		max-width: 100%;
	}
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
