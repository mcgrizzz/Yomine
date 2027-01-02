<script lang="ts">
	import { countBuckets } from '$lib/batch';
	import { groupedBy } from '$lib/library';
	import {
		filterHarvest,
		harvest,
		harvestFilter,
		harvestRules,
		harvestStage,
		poolChosen,
		poolEntries,
		poolFeed,
		poolPicks,
		poolRun,
		poolRunning,
		skippedFor,
		type PoolEntry
	} from '$lib/stores';

	const MOST_EPISODES = 36;

	const videos = $derived($poolEntries.filter((e) => e.status !== 'failed' || !e.noSubtitles));
	const byShow = $derived(videos.length > MOST_EPISODES);

	const shows = $derived([...groupedBy(videos, (e) => e.video.show)]);

	let strip = $state<HTMLElement | null>(null);
	let visible = $state(0);
	let expanded = $state(false);
	let clipped = $state(false);
	$effect(() => {
		void [shows, visible];
		if (strip && !expanded) clipped = strip.scrollHeight > strip.clientHeight + 2;
	});

	function tally(paths: string[]): Map<string, number> {
		const counts = new Map<string, number>();
		for (const path of paths) counts.set(path, (counts.get(path) ?? 0) + 1);
		return counts;
	}
	const chosen = $derived(tally($poolChosen.map((p) => $poolPicks?.files[p.file].path ?? '')));
	const planned = $derived(tally($poolRun?.picks.map((p) => $poolRun.files[p.file].path) ?? []));

	const current = $derived($harvest.stage === 'mine' ? $harvest.current : null);

	const leftOut = (e: PoolEntry) => skippedFor(e, $harvestRules?.skip ?? null);

	function cellOf(entries: PoolEntry[]) {
		const sum = (counts: Map<string, number>) =>
			entries.reduce((n, e) => n + (counts.get(e.video.path) ?? 0), 0);
		if ($harvestStage === 'read') {
			const read = entries.filter((e) => e.status !== 'waiting').length;
			const bad = entries.filter((e) => e.status === 'failed').length;
			const out = entries.filter((e) => leftOut(e) !== null).length;
			return {
				fill: read / entries.length,
				tone: bad === entries.length ? 'bad' : out === entries.length ? 'out' : 'read',
				text: entries.length > 1 ? `${read}/${entries.length}` : '',
				tip: `${read} of ${entries.length} read${out ? `, ${out} left out for the cards they have` : ''}${bad ? `, ${bad} couldn't be read` : ''}`
			};
		}
		if ($harvestStage === 'review') {
			const picks = sum(chosen);
			const all = entries.length === 1 ? leftOut(entries[0]) : null;
			return {
				fill: 0,
				tone: picks > 0 ? 'picked' : 'out',
				text: picks > 0 ? String(picks) : '–',
				tip: all !== null ? `Left out: ${all} cards in Anki` : `${picks} to mine`
			};
		}
		const all = sum(planned);
		const paths = new Set(entries.map((e) => e.video.path));
		const cards = $poolFeed.filter((c) => paths.has(c.path));
		const { created, incomplete, duplicate, failed, unconfirmed, deleted } = countBuckets(
			cards.map((c) => c.item),
			$poolRunning
		);
		const inAnki = created + incomplete + duplicate;
		const toCheck = failed + incomplete + unconfirmed;
		return {
			fill: all > 0 ? cards.length / all : 0,
			tone:
				deleted === all ? 'out' : toCheck === 0 ? 'done' : failed === cards.length ? 'bad' : 'warn',
			text: all > 0 ? `${inAnki}/${all}` : '–',
			tip: `${inAnki} of ${all} cards in Anki${toCheck ? `, ${toCheck} to check` : ''}`
		};
	}

	function toggle(id: string, label: string, entries: PoolEntry[]) {
		const paths = new Set(entries.map((e) => e.video.path));
		filterHarvest($harvestFilter?.id === id ? null : { id, label, paths });
	}
</script>

{#snippet cell(id: string, label: string, full: string, entries: PoolEntry[])}
	{@const c = cellOf(entries)}
	{@const active = entries.some((e) => e.video.path === current)}
	<button
		class="cell {c.tone}"
		class:active
		class:wide={byShow}
		aria-pressed={$harvestFilter?.id === id}
		title="{full}: {c.tip}. Click to show only this."
		onclick={() => toggle(id, full, entries)}
	>
		<span class="fill" style:width="{c.fill * 100}%"></span>
		<span class="label truncate">{label}</span>
		{#if c.text}<span class="count">{c.text}</span>{/if}
	</button>
{/snippet}

<div class="bar">
	<div
		class="strip"
		class:shows={byShow}
		class:expanded
		role="group"
		aria-label="Videos in this harvest"
		bind:clientHeight={visible}
		bind:this={strip}
	>
		{#each shows as [key, entries] (key)}
			{@const show = entries[0].video.showTitle}
			{#if byShow}
				{@render cell(key, show, show, entries)}
			{:else}
				<div class="group">
					{#if shows.length > 1}<span class="show truncate" title={show}>{show}</span>{/if}
					<div class="cells">
						{#each entries as entry (entry.video.path)}
							{@const episode = entry.video.label}
							{@render cell(entry.video.path, episode, `${show} ${episode}`, [entry])}
						{/each}
					</div>
				</div>
			{/if}
		{/each}
	</div>
	{#if expanded || clipped}
		<button class="btn-ghost btn-sm" aria-expanded={expanded} onclick={() => (expanded = !expanded)}
			>{expanded ? 'Show fewer' : `Show all ${videos.length} videos`}</button
		>
	{/if}
</div>

<style>
	.strip {
		display: flex;
		flex-shrink: 0;
		flex-wrap: wrap;
		gap: 0.4rem 1rem;
		flex: 1;
		min-width: 0;
		max-height: 4.1rem;
		overflow: hidden;
		padding: 2px;
	}
	.strip.expanded {
		max-height: none;
	}
	.bar {
		display: flex;
		flex-shrink: 0;
		align-items: flex-start;
		gap: 0.75rem;
	}
	.strip.shows {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: 0.35rem;
	}
	.group {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.show {
		font-size: 0.75rem;
		color: var(--text-muted);
	}
	.cells {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
	}
	.cell {
		position: relative;
		display: inline-flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.4rem;
		max-width: 14rem;
		min-width: 3.4rem;
		overflow: hidden;
		padding: 0.15rem 0.5rem;
		font-size: 0.75rem;
		background: var(--bg-raised);
		border-color: transparent;
	}
	.cell.wide {
		max-width: none;
	}
	.cell.active {
		border-color: var(--success);
	}
	.cell[aria-pressed='true'] {
		border-color: var(--accent);
		box-shadow: 0 0 0 1px var(--accent);
	}
	.cell.out {
		color: var(--text-muted);
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		background: color-mix(in srgb, var(--success) 35%, transparent);
		transition: width 0.3s;
	}
	.read .fill {
		background: color-mix(in srgb, var(--accent) 28%, transparent);
	}
	.out .fill {
		background: color-mix(in srgb, var(--text-muted) 20%, transparent);
	}
	.warn .fill {
		background: color-mix(in srgb, var(--warning) 35%, transparent);
	}
	.bad .fill {
		background: color-mix(in srgb, var(--danger) 35%, transparent);
	}
	.label,
	.count {
		position: relative;
	}
	.count {
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
</style>
