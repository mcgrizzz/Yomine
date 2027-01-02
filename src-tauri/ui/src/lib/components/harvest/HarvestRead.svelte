<script lang="ts">
	import { groupedBy } from '$lib/library';
	import {
		harvestFilter,
		harvestRules,
		inReadingOrder,
		QUICKEST,
		poolEntries,
		poolPicking,
		poolStopping,
		skippedFor,
		type PoolEntry
	} from '$lib/stores';
	import Icon from '$lib/components/shared/Icon.svelte';

	const skip = $derived($harvestRules?.skip ?? null);
	const leftOut = (e: PoolEntry) => skippedFor(e, skip);

	function tally(entries: PoolEntry[]) {
		const count = (test: (e: PoolEntry) => boolean) => entries.filter(test).length;
		const left = count((e) => leftOut(e) !== null);
		return {
			read: count((e) => e.status === 'read') - left,
			left,
			noSubtitles: count((e) => e.status === 'failed' && e.noSubtitles),
			failed: count((e) => e.status === 'failed' && !e.noSubtitles)
		};
	}
	const counts = $derived(tally($poolEntries));
	const waiting = $derived($poolEntries.filter((e) => e.status === 'waiting'));
	const current = $derived(inReadingOrder(waiting)[0]);

	const shown = $derived(
		$poolEntries.filter((e) => !$harvestFilter || $harvestFilter.paths.has(e.video.path))
	);
	const groups = $derived([...groupedBy(shown, (e) => e.video.show)]);

	function summary(entries: PoolEntry[]): string {
		const { read, left, noSubtitles, failed } = tally(entries);
		const parts: [number, string][] = [
			[read, 'read'],
			[entries.length - read - left - noSubtitles - failed, 'waiting'],
			[left, 'left out for the cards they have'],
			[noSubtitles, 'without Japanese subtitles'],
			[failed, "couldn't be read"]
		];
		return parts
			.filter(([n]) => n > 0)
			.map((part) => part.join(' '))
			.join(' · ');
	}
</script>

<div class="stats">
	<span><strong>{counts.read}</strong> read</span>
	{#if counts.left > 0}
		<span><strong>{counts.left}</strong> left out for the cards they have</span>
	{/if}
	{#if counts.noSubtitles > 0}
		<span><strong>{counts.noSubtitles}</strong> no Japanese subtitles</span>
	{/if}
	{#if counts.failed > 0}<span class="bad"><strong>{counts.failed}</strong> failed</span>{/if}
	<span class="total">{waiting.length} waiting</span>
</div>

<p class="now" role="status">
	{#if $poolStopping}
		Stopping once the video being read is done…
	{:else if $poolPicking}
		Picking from {counts.read} videos…
	{:else if current}
		Reading {current.video.showTitle}
		{current.video.label}{QUICKEST.includes(current.video.subtitles)
			? '…'
			: ': extracting the subtitles inside it, which reads the whole video. This is slow the first time, more so over a network.'}
	{/if}
</p>

<div class="groups">
	{#each groups as [show, entries] (show)}
		<details open={groups.length === 1}>
			<summary>
				<span class="turn"><Icon name="right" size={13} /></span>
				<span class="name truncate" lang="ja">{entries[0].video.showTitle}</span>
				<span class="hint">{summary(entries)}</span>
			</summary>
			{#each entries as entry (entry.video.path)}
				{@const cards = leftOut(entry)}
				<div class="video">
					<span class="name truncate" title={entry.video.path}>{entry.video.label}</span>
					<span class="hint" class:bad={entry.status === 'failed' && !entry.noSubtitles}>
						{#if entry.status === 'waiting'}
							{entry === current && !$poolStopping ? 'Reading…' : 'Waiting'}
						{:else if entry.status === 'failed'}
							{entry.noSubtitles ? 'No Japanese subtitles' : entry.message}
						{:else if cards !== null}
							Left out: {cards} cards in Anki
						{:else}
							{entry.file.terms.length} new words{entry.file.mined_before
								? `, ${entry.file.mined_before.notes} cards in Anki`
								: ''}
						{/if}
					</span>
				</div>
			{/each}
		</details>
	{/each}
</div>

<style>
	.stats {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1.5rem;
		font-size: 0.875rem;
		color: var(--text-muted);
	}
	.stats strong {
		font-size: 1.15rem;
		color: var(--text);
		font-variant-numeric: tabular-nums;
	}
	.total {
		margin-left: auto;
		align-self: end;
	}
	.now {
		min-height: 1.5em;
		margin: 0;
		font-size: 0.875rem;
	}
	.groups {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		background: color-mix(in srgb, var(--bg-panel) 60%, transparent);
		border-radius: 12px;
	}
	details + details {
		border-top: 1px solid var(--hairline);
	}
	summary,
	.video {
		display: flex;
		align-items: baseline;
		gap: 1rem;
		padding: 0.4rem 0.9rem;
		font-size: 0.875rem;
	}
	summary {
		cursor: pointer;
		font-weight: 600;
	}
	.turn {
		align-self: center;
		color: var(--quiet);
	}
	details[open] .turn {
		transform: rotate(90deg);
	}
	.video {
		padding-left: 2.5rem;
	}
	.name {
		flex: 1 0 8rem;
	}
	.hint {
		font-weight: normal;
		text-align: right;
	}
	.bad,
	.bad strong {
		color: var(--danger);
	}
</style>
