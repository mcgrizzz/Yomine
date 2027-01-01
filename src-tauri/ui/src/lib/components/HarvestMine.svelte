<script lang="ts">
	import { BUCKETS, bucketOf, countBuckets, type Bucket, type FeedCard } from '$lib/harvest';
	import { openNotesInAnki, type BatchItem } from '$lib/ipc';
	import { mediaParts } from '$lib/batch';
	import { plural } from '$lib/plural';
	import { termIn } from '$lib/pool';
	import {
		activeView,
		harvestFilter,
		lastError,
		mineQueueState,
		openBatchHistory,
		openInAnki,
		poolEntries,
		poolFeed,
		poolRun,
		poolRunning,
		poolStopping,
		poolUntouched,
		reviewUntouched
	} from '$lib/stores';
	import Furigana from './Furigana.svelte';
	import HarvestDefinition from './HarvestDefinition.svelte';
	import HarvestFailures from './HarvestFailures.svelte';
	import HarvestSentence from './HarvestSentence.svelte';
	import Icon from './Icon.svelte';
	import LinePreview from './LinePreview.svelte';

	const ORDER = Object.keys(BUCKETS) as Bucket[];

	let tab = $state<Bucket | null>(null);
	let openId = $state<string | null>(null);

	const run = $derived($poolRun);
	const planned = $derived(run?.picks.length ?? 0);
	const done = $derived($poolFeed.length);
	const counts = $derived(countBuckets($poolFeed, $poolRunning));
	const made = $derived(counts.created + counts.incomplete);
	const kindOf = (card: FeedCard) => bucketOf(card.item.outcome, $poolRunning);

	const perMinute = $derived.by(() => {
		const last = $poolFeed[0];
		if (!run || !last || made < 2) return null;
		return (made / Math.max(1, last.at - run.startedAt)) * 60_000;
	});

	const videos = $derived(new Map($poolEntries.map((e) => [e.video.path, e.video])));
	const files = $derived(new Map(run?.files.map((f) => [f.path, f]) ?? []));
	const picks = $derived(new Map(run?.picks.map((p) => [p.item.key, p]) ?? []));

	const inStrip = $derived(
		$harvestFilter ? $poolFeed.filter((c) => $harvestFilter.paths.has(c.path)) : $poolFeed
	);
	const shown = $derived(
		tab === null || $poolRunning ? inStrip : inStrip.filter((c) => kindOf(c) === tab)
	);
	const open = $derived($poolFeed.find((c) => c.id === openId) ?? null);

	const shows = $derived.by(() => {
		const rows = new Map<string, { picked: number; videos: Set<string>; cards: FeedCard[] }>();
		const rowOf = (path: string) => {
			const show = videos.get(path)?.show ?? path;
			if (!rows.has(show)) rows.set(show, { picked: 0, videos: new Set(), cards: [] });
			return rows.get(show)!;
		};
		for (const p of run?.picks ?? []) {
			const { path } = run!.files[p.file];
			const row = rowOf(path);
			row.picked++;
			row.videos.add(path);
		}
		for (const card of $poolFeed) rowOf(card.path).cards.push(card);
		return [...rows].map(([key, row]) => ({
			key,
			title: videos.get([...row.videos][0])?.showTitle ?? key,
			videos: row.videos.size,
			picked: row.picked,
			counts: countBuckets(row.cards, false),
			untouched: row.picked - row.cards.length
		}));
	});
	const used = $derived(ORDER.filter((b) => b === 'created' || counts[b] > 0));

	function outcomeText({ outcome }: BatchItem): string {
		switch (outcome.status) {
			case 'created':
				if ($poolRunning && mediaParts(outcome).includes('pending')) return 'Created, media next';
				if (bucketOf(outcome, false) === 'created') return 'Created';
				return `${BUCKETS.incomplete}${outcome.error ? `: ${outcome.error.message}` : ''}`;
			case 'failed':
				return outcome.error.message;
			case 'duplicate':
				return BUCKETS.duplicate;
			default:
				return 'Check in Anki: it never confirmed this card, so it may or may not be there';
		}
	}

	async function openCreated() {
		const ids = $poolFeed.flatMap(({ item: { outcome } }) =>
			outcome.status === 'created' ? [outcome.note_id] : []
		);
		try {
			await openNotesInAnki(ids);
		} catch (err) {
			lastError.set({ title: 'Open in Anki', message: String(err), detail: null });
		}
	}

	const clock = (at: number) => new Date(at).toLocaleTimeString();
</script>

<div class="numbers">
	<div
		class="track"
		role="progressbar"
		aria-label="Cards finished"
		aria-valuemin={0}
		aria-valuemax={planned}
		aria-valuenow={done}
	>
		{#each ORDER as bucket (bucket)}
			<span class={bucket} style:flex-grow={counts[bucket]}></span>
		{/each}
		<span style:flex-grow={planned - done}></span>
	</div>
	<div class="stats">
		<span><strong>{done} / {planned}</strong> {$poolRunning ? 'done' : 'finished'}</span>
		{#each used as bucket (bucket)}
			<span class="toned {bucket}"
				><strong>{counts[bucket]}</strong>
				{BUCKETS[bucket][0].toLowerCase() + BUCKETS[bucket].slice(1)}</span
			>
		{/each}
		{#if !$poolRunning && $poolUntouched.length > 0}
			<span><strong>{$poolUntouched.length}</strong> untouched</span>
		{/if}
		{#if perMinute !== null}
			<span class="rate"
				>{perMinute < 10 ? perMinute.toFixed(1) : Math.round(perMinute)} cards/min</span
			>
		{/if}
	</div>
</div>

{#if $poolRunning}
	<p class="now truncate" role="status">
		{#if $poolStopping}
			Stopping after the current card…
		{:else if $mineQueueState}
			<span class="word" lang="ja">{$mineQueueState.current}</span>
			{$mineQueueState.message ?? 'Starting…'}
		{:else}
			Preparing the next video…
		{/if}
	</p>
{:else}
	<div class="after">
		<button class="btn-primary" disabled={made === 0} onclick={() => void openCreated()}
			>Open created in Anki ({made})</button
		>
		{#if $poolUntouched.length > 0}
			<button class="btn-secondary" onclick={reviewUntouched}
				>Review untouched ({$poolUntouched.length})</button
			>
		{/if}
		<button class="btn-ghost" onclick={openBatchHistory}>Batch history…</button>
		<button class="btn-ghost" onclick={() => activeView.set('library')}>Back to Library</button>
	</div>
	<HarvestFailures />
	{#each run?.problems ?? [] as [path, problem] (path)}
		<p class="bad">{files.get(path)?.title}: {problem}.</p>
	{/each}
	{#if shows.length > 1}
		<table>
			<thead>
				<tr>
					<th>Show</th><th>Videos</th><th>Picked</th>
					{#each used as bucket (bucket)}<th>{BUCKETS[bucket]}</th>{/each}
					{#if $poolUntouched.length > 0}<th>Untouched</th>{/if}
				</tr>
			</thead>
			<tbody>
				{#each shows as row (row.key)}
					<tr>
						<td lang="ja">{row.title}</td>
						<td>{row.videos}</td>
						<td>{row.picked}</td>
						{#each used as bucket (bucket)}<td>{row.counts[bucket]}</td>{/each}
						{#if $poolUntouched.length > 0}<td>{row.untouched}</td>{/if}
					</tr>
				{/each}
			</tbody>
		</table>
	{/if}
	{#if used.length > 1}
		<div class="filter-pills" role="group" aria-label="Show">
			<button aria-pressed={tab === null} onclick={() => (tab = null)}>All ({done})</button>
			{#each used as bucket (bucket)}
				<button aria-pressed={tab === bucket} onclick={() => (tab = bucket)}
					>{BUCKETS[bucket]} ({counts[bucket]})</button
				>
			{/each}
		</div>
	{/if}
{/if}

{#if $harvestFilter}
	<p class="filtered">
		{$harvestFilter.label}: {plural(shown.length, 'card')} shown
		<button class="btn-ghost btn-sm" onclick={() => harvestFilter.set(null)}>Show all</button>
	</p>
{/if}

<div class="feed" class:split={open !== null}>
	<ul aria-label="Cards, latest first">
		{#each shown as card (card.id)}
			{@const pick = picks.get(card.item.key)}
			{@const file = files.get(card.path)}
			{@const video = videos.get(card.path)}
			{@const kind = kindOf(card)}
			<li>
				<button
					class="card {kind}"
					aria-pressed={openId === card.id}
					onclick={() => (openId = openId === card.id ? null : card.id)}
				>
					<span class="dot" aria-hidden="true"></span>
					{#if card.preview}<img class="thumb" src={card.preview} alt="" />{:else}<span
							class="thumb"
						></span>{/if}
					<span class="word" lang="ja">{card.item.lemma}</span>
					<span class="truncate"
						>{#if pick && file}<HarvestSentence {file} {pick} />{:else}{card.item
								.sentence}{/if}</span
					>
					<span class="outcome truncate" title={outcomeText(card.item)}
						>{outcomeText(card.item)}</span
					>
					<span class="episode truncate" title="{video?.showTitle} {video?.label}"
						>{shows.length > 1 ? `${video?.showTitle} ` : ''}{video?.label}</span
					>
					<time>{clock(card.at)}</time>
				</button>
			</li>
		{:else}
			<li class="none">
				{done === 0
					? $poolRunning
						? 'The first card is on its way.'
						: 'No card was mined.'
					: 'None here.'}
			</li>
		{/each}
	</ul>
	{#if open}
		{@const card = open}
		{@const file = files.get(card.path)}
		{@const video = videos.get(card.path)}
		{@const term = file && termIn(file, card.item.key)}
		{@const pick = picks.get(card.item.key)}
		{@const outcome = card.item.outcome}
		<aside class={kindOf(card)} aria-label="Card">
			<header>
				<span class="big" lang="ja"
					><Furigana surface={card.item.lemma} reading={term?.lemma_reading ?? ''} /></span
				>
				<button class="btn-icon close" aria-label="Close" onclick={() => (openId = null)}
					><Icon name="x" /></button
				>
			</header>
			<p class="outcome">{outcomeText(card.item)}</p>
			{#if file && !$poolRunning}
				<LinePreview video={file.path} cue={card.item.timestamp} />
			{:else if card.preview}
				<img class="shot" src={card.preview} alt="On the card" />
			{/if}
			<p class="full">
				{#if pick && file}<HarvestSentence {file} {pick} />{:else}{card.item.sentence}{/if}
			</p>
			<p class="where">
				{video?.showTitle} · {video?.label}
				{card.item.timestamp?.start_label ?? ''}
			</p>
			{#if outcome.status === 'created'}
				<button class="btn-secondary anki" onclick={() => void openInAnki(outcome.note_id)}
					>Open in Anki</button
				>
			{/if}
			<HarvestDefinition
				id={card.item.key}
				lemma={card.item.lemma}
				lexeme={term?.lexeme ?? null}
				entryIndex={card.item.entry_index}
			/>
		</aside>
	{/if}
</div>

<style>
	p,
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.numbers {
		display: grid;
		flex-shrink: 0;
		gap: 0.5rem;
	}
	.track {
		display: flex;
		height: 0.55rem;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--bg-raised);
	}
	.track span {
		flex-basis: 0;
		transition: flex-grow 0.3s;
	}
	.created {
		--tone: var(--success);
	}
	.incomplete,
	.unconfirmed {
		--tone: var(--warning);
	}
	.duplicate {
		--tone: var(--text-muted);
	}
	.failed {
		--tone: var(--danger);
	}
	.track span,
	.dot {
		background: var(--tone, transparent);
	}
	.outcome,
	.stats .toned strong {
		color: var(--tone);
	}
	.stats {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.25rem 1.5rem;
		font-size: 0.875rem;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.stats strong {
		font-size: 1.15rem;
		color: var(--text);
	}
	.rate {
		margin-left: auto;
	}
	.bad {
		flex-shrink: 0;
		color: var(--danger);
	}
	.now {
		flex-shrink: 0;
		min-height: 1.8em;
		font-size: 0.875rem;
		color: var(--text-muted);
	}
	.word {
		font-size: 1.05rem;
		color: var(--term);
	}
	.now .word {
		margin-right: 0.5rem;
	}
	.after {
		display: flex;
		flex-shrink: 0;
		flex-wrap: wrap;
		gap: 0.6rem;
	}
	table {
		flex-shrink: 0;
		border-collapse: collapse;
		font-size: 0.85rem;
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		padding: 0.25rem 0.75rem;
		text-align: right;
		border-bottom: 1px solid var(--hairline);
	}
	th {
		font-weight: normal;
		color: var(--text-muted);
	}
	th:first-child,
	td:first-child {
		width: 40%;
		text-align: left;
	}
	.filter-pills {
		flex-wrap: wrap;
	}
	.filtered {
		flex-shrink: 0;
		font-size: 0.85rem;
	}
	.filtered button {
		margin-left: 0.5rem;
	}
	.feed {
		display: grid;
		flex: 1;
		grid-template-columns: minmax(0, 1fr);
		min-height: 10rem;
		overflow: hidden;
		background: color-mix(in srgb, var(--bg-panel) 60%, transparent);
		border-radius: 12px;
	}
	.feed.split {
		grid-template-columns: minmax(0, 1fr) minmax(18rem, 38%);
	}
	.feed ul {
		min-height: 0;
		overflow-y: auto;
	}
	.card {
		display: grid;
		grid-template-columns:
			auto 3.6rem minmax(5rem, auto) minmax(0, 1fr) minmax(0, 14rem)
			minmax(0, 9rem) auto;
		align-items: center;
		gap: 0.75rem;
		width: 100%;
		padding: 0.35rem 0.9rem;
		text-align: left;
		font-size: 0.85rem;
		background: none;
		border: none;
		border-radius: 0;
	}
	.card[aria-pressed='true'] {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
	}
	.card:focus-visible {
		outline-offset: -2px;
	}
	.split .card {
		grid-template-columns: auto 3.6rem minmax(5rem, auto) minmax(0, 1fr) minmax(0, 9rem);
	}
	.split .episode,
	.split time {
		display: none;
	}
	.thumb {
		width: 3.6rem;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		background: var(--bg-deep);
		border-radius: var(--radius-sm);
	}
	.dot {
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
	}
	.episode,
	time,
	.where {
		color: var(--text-muted);
	}
	.episode,
	time {
		font-size: 0.75rem;
		font-variant-numeric: tabular-nums;
	}
	.none {
		padding: 2rem;
		text-align: center;
		color: var(--text-muted);
	}
	aside {
		display: flex;
		flex-direction: column;
		gap: 0.7rem;
		min-height: 0;
		overflow-y: auto;
		padding: 0.9rem 1.1rem 1.25rem;
		border-left: 1px solid var(--hairline);
		animation: slide 0.15s ease-out;
	}
	aside > :global(*) {
		flex-shrink: 0;
	}
	aside header {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
	}
	aside .outcome {
		overflow-wrap: anywhere;
	}
	.big {
		font-size: 1.6rem;
		line-height: 1.2;
		color: var(--term);
	}
	.close {
		align-self: flex-start;
	}
	.shot {
		width: 100%;
		border-radius: var(--radius);
	}
	.full {
		font-size: 1.05rem;
		line-height: 1.7;
	}
	.where {
		font-size: 0.82rem;
	}
	.anki {
		align-self: flex-start;
	}
	@keyframes slide {
		from {
			opacity: 0;
			transform: translateX(1rem);
		}
	}
</style>
