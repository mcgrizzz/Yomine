<script lang="ts">
	import { describeRules, mostCards } from '$lib/harvest';
	import {
		eligible,
		selectedShows,
		trayChips,
		type HarvestVideo,
		type Subtitles
	} from '$lib/library';
	import { keepClear } from '$lib/placement';
	import { plural } from '$lib/plural';
	import {
		activeView,
		ankiStatus,
		discardHarvest,
		harvestFree,
		harvestStage,
		harvestUnmined,
		library,
		nextRules,
		pickedVideos,
		pickVideos,
		poolEntries,
		setNextRules,
		startHarvest,
		titleLanguage,
		tray,
		yomitanReachable
	} from '$lib/stores';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import PickRules from './PickRules.svelte';
	import Popover from '$lib/components/shared/Popover.svelte';

	const rules = $derived($nextRules);

	const shows = $derived(selectedShows($tray));
	const shown = $derived(trayChips(shows));
	const unitOf = (videos: HarvestVideo[]) =>
		$library.items.find((i) => i.key === videos[0].show)?.kind === 'show' ? 'episode' : 'video';
	const having = (subtitles: Subtitles) => $tray.filter((v) => v.subtitles === subtitles).length;
	const usable = $derived(rules ? eligible($tray, rules.skip).length : 0);
	const skipped = $derived($tray.length - having('none') - usable);
	const summary = $derived(
		[
			[having('inside'), 'embedded'],
			[having('none'), 'without JP subs'],
			[skipped, 'skipped as already mined']
		]
			.filter(([n]) => n)
			.map(([n, label]) => `${n} ${label}`)
			.join(' · ')
	);
	const cards = $derived(rules ? mostCards(usable, rules) : 0);

	const running = $derived(
		$harvestStage === 'read'
			? 'A harvest is reading its videos.'
			: $harvestStage === 'mine'
				? 'A harvest is mining.'
				: $harvestStage === 'done'
					? `The last harvest left ${plural($harvestUnmined, 'pick')} unmined.`
					: `A harvest has ${plural($harvestUnmined, 'pick')} to review.`
	);
	const harvested = $derived(new Set($poolEntries.map((e) => e.video.path)));
	const added = $derived($tray.filter((v) => !harvested.has(v.path)).length);
	const waiting = $derived($harvestStage === 'review' || $harvestStage === 'done');
	const clear = () => pickedVideos.set(new Set());

	const noMining = $derived(
		!$ankiStatus.connected
			? "Anki isn't connected"
			: !$yomitanReachable
				? "Yomitan isn't connected"
				: null
	);
</script>

{#if !$harvestFree}
	<div class="tray on-raised" role="region" use:keepClear aria-label="Active harvest">
		<div class="line">
			<strong class="heading">Active harvest</strong>
			<span class="grow">{running}</span>
			{#if waiting}
				<ConfirmButton
					confirm="Discard {plural($harvestUnmined, 'pick')}?"
					onconfirm={discardHarvest}>Discard picks</ConfirmButton
				>
			{/if}
			<button class="btn-primary" onclick={() => activeView.set('harvest')}
				>{waiting ? `Resume ${plural($harvestUnmined, 'pick')}` : 'View active harvest'}</button
			>
		</div>
		{#if added > 0}
			<div class="line next">
				<span class="grow"
					>{plural(added, 'more video')} selected for the next harvest. {waiting
						? 'Finish or discard this one to start it.'
						: 'It can start once this one is done.'}</span
				>
				<button class="btn-ghost" onclick={clear}>Clear selection</button>
			</div>
		{/if}
	</div>
{:else if $tray.length > 0 && rules}
	<div class="tray on-raised" role="region" use:keepClear aria-label="Harvest selection">
		<div class="line">
			<strong class="heading">Harvest selection · {plural($tray.length, 'video')}</strong>
			<div class="chips">
				{#each shown.chips as { key, title, videos } (key)}
					<span class="chip">
						<span
							class="name truncate"
							lang={$titleLanguage}
							title={[title, videos.map((v) => v.label).join(', ')].join('\n')}>{title}</span
						>
						<span class="n">{videos.length}</span>
						<button
							class="btn-icon btn-sm"
							aria-label="Unselect {title}"
							onclick={() => pickVideos(videos, false)}><Icon name="x" size={12} /></button
						>
					</span>
				{/each}
			</div>
			{#if shown.more > 0}
				<Popover label="+{shown.more} more" kind="btn-ghost btn-sm" align="left">
					<strong>{plural(shows.length, 'selected show')}</strong>
					<ul>
						{#each shows as { key, title, videos } (key)}
							<li>
								<span class="name truncate" lang={$titleLanguage} {title}>{title}</span>
								<span class="n">{plural(videos.length, unitOf(videos))}</span>
								<button
									class="btn-icon btn-sm"
									aria-label="Unselect {title}"
									onclick={() => pickVideos(videos, false)}><Icon name="x" size={14} /></button
								>
							</li>
						{/each}
					</ul>
				</Popover>
			{/if}
			<span class="grow"></span>
			<button class="btn-ghost" onclick={clear}>Clear</button>
		</div>
		<div class="line">
			<div class="grow facts">
				<span
					title={cards === Infinity ? 'No card limit' : `Up to ${plural(cards, 'card')} in total`}
					>{describeRules(rules, $tray.length)}</span
				>
				<Popover label="Harvest options…" kind="btn-ghost btn-sm" icon="options" align="left">
					<PickRules {rules} videos={$tray.length} onchange={setNextRules} />
				</Popover>
				{#if summary}<span class="summary truncate" title={summary}>{summary}</span>{/if}
			</div>
			<button
				class="btn-secondary"
				disabled={usable === 0 || noMining !== null}
				title={noMining ?? 'Reads the videos, then mines the best picks without asking'}
				onclick={() => void startHarvest($tray, true)}>Mine without review</button
			>
			<button
				class="btn-primary"
				disabled={usable === 0}
				title="Reads the videos and shows you the picks. Nothing is mined until you say so."
				onclick={() => void startHarvest($tray, false)}>Review picks</button
			>
		</div>
	</div>
{/if}

<style>
	.tray {
		position: relative;
		display: grid;
		flex-shrink: 0;
		gap: 0.4rem;
		margin: 0 -1.5rem -1.25rem;
		padding: 0.6rem 1.5rem 0.75rem;
		background: var(--bg-raised);
		border-top: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
		box-shadow: 0 -8px 24px rgba(0, 0, 0, 0.22);
	}
	.line {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
	}
	.heading {
		flex-shrink: 0;
		font-variant-numeric: tabular-nums;
	}
	.next {
		font-size: 0.85rem;
		color: var(--quiet);
	}
	.grow {
		flex: 1;
		min-width: 0;
	}
	.chips {
		display: flex;
		gap: 0.35rem;
		min-width: 0;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 4.5rem;
		padding: 0.05rem 0.15rem 0.05rem 0.75rem;
		font-size: 0.85rem;
		background: var(--hover);
		border-radius: var(--radius-pill);
	}
	.chip button {
		border-radius: 50%;
	}
	.chip .name {
		max-width: 11rem;
	}
	.n {
		flex-shrink: 0;
		font-size: 0.8rem;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
	}
	ul {
		width: 21rem;
		max-height: 18rem;
		overflow-y: auto;
		margin: 0.5rem 0 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.15rem 0;
		font-size: 0.875rem;
	}
	li .name {
		flex: 1;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0 0.4rem;
		font-size: 0.85rem;
		white-space: nowrap;
	}
	.summary {
		font-size: 0.8rem;
		color: var(--quiet);
	}
</style>
