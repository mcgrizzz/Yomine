<script lang="ts">
	import { plural } from '$lib/plural';
	import {
		activeView,
		discardHarvest,
		harvestRules,
		harvestStage,
		harvestUnmined,
		poolChosen,
		poolEntries,
		poolFeed,
		poolMinesNext,
		poolPicking,
		poolPicks,
		poolRemainder,
		poolRun,
		poolStopping,
		reviewReadSoFar,
		setHarvestRules,
		stopPool
	} from '$lib/stores';
	import ConfirmButton from './ConfirmButton.svelte';
	import HarvestMine from './HarvestMine.svelte';
	import HarvestRead from './HarvestRead.svelte';
	import HarvestReview from './HarvestReview.svelte';
	import HarvestStrip from './HarvestStrip.svelte';
	import Icon from './Icon.svelte';
	import PickRules from './PickRules.svelte';
	import Popover from './Popover.svelte';

	const title = $derived.by(() => {
		const videos = $poolEntries.map((e) => e.video);
		const shows = new Set(videos.map((v) => v.show));
		if (videos.length === 1) return `${videos[0].showTitle} · ${videos[0].label}`;
		if (shows.size === 1) return `${videos[0].showTitle} · ${videos.length} videos`;
		return `${shows.size} shows · ${videos.length} videos`;
	});
	const read = $derived($poolEntries.filter((e) => e.status === 'read').length);
	const finished = $derived($poolEntries.filter((e) => e.status !== 'waiting').length);
	const status = $derived.by(() => {
		switch ($harvestStage) {
			case 'read':
				return $poolPicking
					? 'Picking…'
					: `Reading ${Math.min(finished + 1, $poolEntries.length)} of ${$poolEntries.length}…`;
			case 'review':
				return $poolPicking ? 'Picking again…' : `Review · ${plural($poolChosen.length, 'pick')}`;
			case 'mine':
				return $poolStopping
					? 'Stopping after this card…'
					: `Mining ${$poolFeed.length} of ${$poolRun?.picks.length ?? 0}`;
			default:
				return 'Done';
		}
	});
	const strip = $derived(
		$poolEntries.length > 1 &&
			new Set(
				$harvestStage === 'review'
					? $poolPicks?.picks.map((p) => p.file)
					: $poolRun?.picks.map((p) => p.file)
			).size > 1
	);
</script>

{#snippet leave(label: string, kind: string)}
	{#if $harvestUnmined > 0}
		<ConfirmButton
			class={kind}
			confirm="Discard {plural($harvestUnmined, 'pick')}?"
			onconfirm={discardHarvest}>{label}</ConfirmButton
		>
	{:else}
		<button class={kind} onclick={discardHarvest}>{label}</button>
	{/if}
{/snippet}

<div class="run">
	<header>
		<button class="btn-ghost" onclick={() => activeView.set('library')}
			><Icon name="left" />Library</button
		>
		<h1 class="truncate" lang="ja" {title}>{title}</h1>
		<span class="status" role="status">{status}</span>
		<span class="spacer"></span>
		{#if $harvestStage === 'read'}
			<button
				class="btn-secondary"
				disabled={read === 0 || $poolStopping || $poolPicking}
				title="Stops reading and shows the picks from these videos. Nothing is mined until you say so."
				onclick={reviewReadSoFar}>Review {read} read so far</button
			>
			{#if read === 0 || !$poolPicks}
				<button class="btn-ghost" onclick={discardHarvest}>Cancel reading</button>
			{/if}
		{:else if $harvestStage === 'review'}
			{#if $harvestRules && !$poolRemainder}
				<Popover label="Harvest options…" icon="options" disabled={$poolMinesNext}>
					<PickRules
						rules={$harvestRules}
						videos={$poolEntries.length}
						onchange={setHarvestRules}
					/>
				</Popover>
			{/if}
			{@render leave('Discard picks', 'btn-ghost')}
		{:else if $harvestStage === 'mine'}
			<button class="btn-secondary btn-danger" disabled={$poolStopping} onclick={stopPool}
				>Stop</button
			>
		{:else}
			{@render leave('New harvest', 'btn-secondary')}
		{/if}
	</header>
	{#if strip}<HarvestStrip />{/if}

	{#if $harvestStage === 'read'}
		<HarvestRead />
	{:else if $harvestStage === 'review'}
		<HarvestReview />
	{:else}
		<HarvestMine />
	{/if}
</div>

<style>
	.run {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 0.75rem;
		min-height: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		gap: 0.75rem;
		white-space: nowrap;
	}
	h1 {
		margin: 0;
		font-size: 1.05rem;
	}
	.status {
		flex-shrink: 0;
		font-size: 0.9rem;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.spacer {
		flex: 1;
	}
</style>
