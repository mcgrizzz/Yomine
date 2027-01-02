<script lang="ts">
	import {
		BUCKET_ORDER,
		bucketCount,
		BUCKETS,
		bucketOf,
		canRetry,
		countBuckets,
		createdIds,
		historyEntries,
		isNotMade,
		outcomeText,
		retryIndices,
		sameSource,
		toneOf,
		type Bucket
	} from '$lib/batch';
	import { getMediaMatches, type BatchItem, type BatchRecord, type Media } from '$lib/ipc';
	import { mediaTitle } from '$lib/media';
	import { plural } from '$lib/plural';
	import {
		batchHistory,
		batchSaveError,
		fileResult,
		lastBatch,
		loadHistory,
		openAllInAnki,
		openedHistory,
		openInAnki,
		playerBusy,
		restoreBatchSelection,
		retryBatches,
		retryItems,
		syncedCollection,
		undoBatches
	} from '$lib/stores';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Furigana from '$lib/components/shared/Furigana.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	const ISSUES: Bucket[] = ['incomplete', 'failed', 'unconfirmed', 'unattempted'];

	let filter = $state<'all' | 'issues'>('all');
	let openCard = $state<string | null>(null);
	let media = $state<Record<string, Media>>({});

	// Each Anki profile has a history of its own.
	$effect(() => syncedCollection.subscribe(() => void load()));
	let loading = $state(true);
	async function load() {
		loading = true;
		await loadHistory();
		loading = false;
		const sources = new Set(($batchHistory ?? []).map((b) => b.source.fingerprint));
		media = await getMediaMatches([...sources]).catch(() => ({}));
	}

	const titleOf = ({ source }: BatchRecord) =>
		media[source.fingerprint] ? mediaTitle(media[source.fingerprint]) : source.title;
	const kindOf = (batch: BatchRecord) =>
		batch.session_id || batch.video ? 'Harvest' : batch.auto ? 'Auto' : 'Manual';

	const entries = $derived(
		historyEntries($batchHistory ?? []).map(({ id, batches }) => ({
			id,
			batches,
			title: batches[0].session_label ?? titleOf(batches[0]),
			kind: kindOf(batches[0]),
			at: batches[0].started_at,
			counts: countBuckets(batches.flatMap((b) => b.items))
		}))
	);
	const withIssues = $derived(entries.filter((e) => ISSUES.some((b) => e.counts[b] > 0)));
	const shown = $derived(filter === 'issues' ? withIssues : entries);
	const entry = $derived(entries.find((e) => e.id === $openedHistory) ?? entries[0]);

	const notes = $derived(createdIds(entry?.batches.flatMap((b) => b.items) ?? []));
	const retries = $derived(entry?.batches.flatMap((b) => retryIndices(b)).length ?? 0);
	const mediaRetries = $derived(entry?.batches.flatMap((b) => retryIndices(b, true)).length ?? 0);
	const retryable = $derived(entry?.batches.every((b) => canRetry(b, $fileResult)));
	const busy = $derived($playerBusy || $batchSaveError !== null);

	const when = (at: number) =>
		new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	const readingOf = ({ key, lemma }: BatchItem) =>
		key.startsWith(`${lemma} `) ? key.slice(lemma.length + 1) : '';

	/** Keeps an entry open when a retry takes it off the list. */
	function show(value: typeof filter) {
		filter = value;
		openedHistory.set((shown.includes(entry) ? entry : (shown[0] ?? entry)).id);
	}
</script>

{#snippet outcomes(counts: ReturnType<typeof countBuckets>)}
	{#each BUCKET_ORDER.filter((b) => counts[b] > 0) as bucket (bucket)}
		<span style:color={toneOf(bucket)}>{counts[bucket]} {bucketCount(bucket)}</span>
	{/each}
{/snippet}

{#snippet cards(batch: BatchRecord)}
	<ul>
		{#each batch.items as item, index (index)}
			{@const { outcome } = item}
			{@const bucket = bucketOf(outcome)}
			{@const id = `${batch.id}:${index}`}
			<li>
				<div class="row">
					<button
						class="card"
						aria-expanded={openCard === id}
						onclick={() => (openCard = openCard === id ? null : id)}
					>
						<span class="word" lang="ja"
							><Furigana surface={item.lemma} reading={readingOf(item)} /></span
						>
						<span class="sentence truncate" lang="ja">{item.sentence}</span>
						<span class="badge-soft" style:--tone={toneOf(bucket)}>{BUCKETS[bucket]}</span>
						<Icon name={openCard === id ? 'up' : 'down'} size={13} />
					</button>
					{#if outcome.status === 'created'}
						<button class="btn-ghost btn-sm" onclick={() => void openInAnki(outcome.note_id)}
							>Open in Anki</button
						>
					{:else if isNotMade(outcome)}
						<button
							class="btn-secondary btn-sm"
							disabled={busy || !canRetry(batch, $fileResult)}
							onclick={() => void retryItems(batch, [index])}
							>{outcome.status === 'failed' ? 'Retry' : 'Mine'}</button
						>
					{/if}
				</div>
				{#if openCard === id}
					<div class="detail">
						<p class="full" lang="ja">{item.sentence}</p>
						<p style:color={toneOf(bucket)}>{outcomeText(outcome)}</p>
						<p class="hint">
							{titleOf(batch)}
							{#if item.timestamp}· {item.timestamp.start_label}{/if}
							{#if item.format_name}· {item.format_name}{/if}
						</p>
					</div>
				{/if}
			</li>
		{/each}
	</ul>
{/snippet}

{#if !entry}
	<div class="empty">
		{#if $batchHistory === null}
			<p>{loading ? 'Loading your history…' : 'Your history couldn’t be loaded.'}</p>
		{:else}
			<h1>No cards mined yet</h1>
			<p>Every harvest and batch in this Anki profile is kept here, to retry or undo later.</p>
		{/if}
	</div>
{:else}
	<div class="history">
		<nav aria-label="Harvests and batches">
			{#if withIssues.length > 0 || filter === 'issues'}
				<Segmented
					label="Show"
					options={[
						{ value: 'all', label: 'All' },
						{ value: 'issues', label: 'Has issues' }
					]}
					value={filter}
					onchange={show}
				/>
			{/if}
			<ul>
				{#each shown as e (e.id)}
					<li>
						<button
							class="entry"
							aria-current={e.id === entry.id ? 'true' : undefined}
							onclick={() => openedHistory.set(e.id)}
						>
							<span class="truncate" title={e.title}>{e.title}</span>
							<span class="hint"
								>{when(e.at)} · {e.kind}{e.batches.length > 1
									? ` · ${plural(e.batches.length, 'video')}`
									: ''}</span
							>
							<span class="outcomes">{@render outcomes(e.counts)}</span>
						</button>
					</li>
				{:else}
					<li class="hint none">Nothing has issues.</li>
				{/each}
			</ul>
		</nav>

		<section aria-label={entry.title}>
			<header>
				<div class="heading">
					<h1 class="truncate" title={entry.title}>{entry.title}</h1>
					<span class="badge-soft">{entry.kind}</span>
					<span class="hint">{when(entry.at)}</span>
					<span class="outcomes">{@render outcomes(entry.counts)}</span>
				</div>
				<div class="actions">
					{#if retries > 0}
						<button
							class="btn-primary"
							disabled={busy || !retryable}
							onclick={() => void retryBatches(entry.batches)}
							>{entry.counts.unattempted > 0
								? `Mine ${plural(retries, 'card')}`
								: `Retry ${retries} failed`}</button
						>
					{/if}
					{#if mediaRetries > 0}
						<button
							class="btn-secondary"
							disabled={busy || !retryable}
							onclick={() => void retryBatches(entry.batches, true)}
							>Retry media ({mediaRetries})</button
						>
					{/if}
					{#if notes.length > 0}
						<button class="btn-ghost" onclick={() => void openAllInAnki(notes)}
							>Open in Anki ({notes.length})</button
						>
					{/if}
					{#if entry.id === $lastBatch?.id && sameSource($lastBatch, $fileResult)}
						<button class="btn-ghost" disabled={busy} onclick={restoreBatchSelection}
							>Restore selection</button
						>
					{/if}
					{#if notes.length > 0}
						{#key entry.id}
							<ConfirmButton
								class="btn-ghost btn-danger"
								confirm="Delete {plural(notes.length, 'note')} from Anki?"
								title="Media files are kept"
								disabled={busy}
								onconfirm={() => void undoBatches(entry.batches)}
								>Undo {entry.batches[0].session_id ? 'session' : 'batch'}…</ConfirmButton
							>
						{/key}
					{/if}
				</div>
			</header>
			{#if $batchSaveError}
				<p class="alert">
					{$batchSaveError} Retry and undo are unavailable until the saved record can be verified.
				</p>
			{:else if !retryable && retries + mediaRetries > 0}
				<p class="hint">Open {entry.title} again to retry its cards.</p>
			{/if}
			<div class="scroll">
				{#each entry.batches as batch (batch.id)}
					{#if entry.batches.length > 1}
						<h2>
							<span class="truncate" title={titleOf(batch)}>{titleOf(batch)}</span>
							<span class="outcomes">{@render outcomes(countBuckets(batch.items))}</span>
						</h2>
					{/if}
					{@render cards(batch)}
				{/each}
			</div>
		</section>
	</div>
{/if}

<style>
	p,
	ul,
	h1,
	h2 {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	h1 {
		font-size: 1.25rem;
		line-height: 1.4;
	}
	.history {
		display: grid;
		flex: 1;
		grid-template-columns: minmax(16rem, 24rem) minmax(0, 1fr);
		gap: 1.5rem;
		min-height: 0;
	}
	nav,
	section {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		min-width: 0;
		min-height: 0;
	}
	nav {
		align-items: flex-start;
	}
	nav ul,
	.scroll {
		flex: 1;
		width: 100%;
		min-height: 0;
		overflow-y: auto;
	}
	.entry {
		display: grid;
		gap: 0.1rem;
		width: 100%;
		padding: 0.55rem 0.8rem;
		text-align: left;
		background: none;
		border: none;
		border-radius: var(--radius-soft);
	}
	.entry[aria-current] {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
	}
	.outcomes {
		display: flex;
		flex-wrap: wrap;
		gap: 0 0.3rem;
		font-size: 0.8rem;
	}
	.outcomes span {
		white-space: nowrap;
	}
	.outcomes span:not(:last-child)::after {
		content: ' ·';
		color: var(--text-muted);
	}
	.none {
		padding: 0.55rem 0.8rem;
	}
	.heading,
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.35rem 0.75rem;
	}
	.heading h1 {
		max-width: 100%;
	}
	header {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.6rem;
	}
	.actions {
		min-height: 2rem;
	}
	.alert {
		font-size: 0.85rem;
		color: var(--warning);
	}
	.scroll {
		background: color-mix(in srgb, var(--bg-panel) 60%, transparent);
		border-radius: 12px;
	}
	h2 {
		position: sticky;
		top: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 0.75rem;
		padding: 0.5rem 0.9rem;
		font-size: 0.875rem;
		background: var(--bg-panel);
	}
	h2 .outcomes {
		font-weight: normal;
	}
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 6.6rem;
		align-items: center;
		padding-right: 0.6rem;
	}
	.row:hover {
		background: var(--hover);
	}
	.card {
		display: grid;
		grid-template-columns: minmax(6rem, 10rem) minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 0.75rem;
		min-width: 0;
		padding: 0.4rem 0.9rem;
		text-align: left;
		border: none;
		border-radius: 0;
	}
	.card,
	.card:hover:not(:disabled) {
		background: none;
	}
	.card:focus-visible,
	.entry:focus-visible {
		outline-offset: -2px;
	}
	.word {
		font-size: 1.05rem;
		color: var(--term);
	}
	.sentence {
		font-size: 0.85rem;
	}
	.detail {
		display: grid;
		gap: 0.3rem;
		padding: 0.4rem 0.9rem 0.8rem;
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}
	.full {
		font-size: 1.05rem;
		line-height: 1.7;
	}
	.empty {
		display: grid;
		justify-items: center;
		gap: 0.75rem;
		padding: 4rem 1rem;
		text-align: center;
		color: var(--text-muted);
	}
	.empty h1 {
		font-size: 1.5rem;
		color: var(--text);
	}
</style>
