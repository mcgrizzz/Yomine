<script lang="ts">
	import Modal from '$lib/components/shared/Modal.svelte';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import RecordingSteps from './RecordingSteps.svelte';
	import AutoLedger from '$lib/components/auto/AutoLedger.svelte';
	import AutoWaiting from '$lib/components/auto/AutoWaiting.svelte';
	import type { BatchItem, BatchRecord } from '$lib/ipc';
	import {
		batchStatus,
		BUCKET_ORDER,
		bucketCount,
		BUCKETS,
		bucketOf,
		canRetry,
		countBuckets,
		createdIds,
		lacksMedia,
		retryIndices,
		sameSource,
		toneOf,
		undone,
		unfinished,
		type Bucket
	} from '$lib/batch';
	import { plural } from '$lib/plural';
	import {
		batchSaveError,
		restoreBatchSelection,
		retryBatches,
		undoBatches
	} from '$lib/stores/batches';
	import { autoMode } from '$lib/stores/auto';
	import { fileResult } from '$lib/stores/file';
	import { openAllInAnki, openInAnki, playerBusy } from '$lib/stores/mining';

	let { batch, onclose }: { batch: BatchRecord; onclose: () => void } = $props();

	type Row = { item: BatchItem; index: number };
	type Tag = { text: string; detail: string | null };

	const ADVICE: Partial<Record<Bucket, string>> = {
		unconfirmed: 'Anki didn’t confirm these. Check whether each exists before mining it again.',
		failed: 'Open a tag to see why a card failed.',
		unattempted: 'The batch stopped before these were mined.',
		incomplete: 'These cards are in Anki. Retry media adds the recording to the same cards.'
	};
	const PROBLEMS = Object.keys(ADVICE) as Bucket[];

	let expanded = $state(new Set<number>());

	const counts = $derived(countBuckets(batch.items));
	const problems = $derived(PROBLEMS.filter((b) => counts[b] > 0));
	const finished = $derived(BUCKET_ORDER.filter((b) => counts[b] > 0 && !ADVICE[b]));
	const noteIds = $derived(createdIds(batch.items));
	const retryCount = $derived(retryIndices(batch).length);
	const mediaCount = $derived(retryIndices(batch, true).length);
	const retryable = $derived(canRetry(batch, $fileResult));
	const blocked = $derived($playerBusy || !!$batchSaveError || !retryable);
	const status = $derived(batchStatus(batch));
	const unrecorded = $derived(
		batch.items.some(
			({ outcome: o }) => o.status === 'created' && o.error?.kind === 'media_unverified'
		)
	);

	const rowsIn = (buckets: Bucket[]): Row[] =>
		batch.items
			.map((item, index) => ({ item, index }))
			.filter(({ item }) => buckets.includes(bucketOf(item.outcome)));

	function tagOf(item: BatchItem): Tag | null {
		const o = item.outcome;
		if (o.status === 'failed') return { text: o.error.stage, detail: o.error.message };
		if (o.status === 'duplicate') return { text: BUCKETS.duplicate, detail: null };
		if (o.status === 'deleted') return { text: BUCKETS.deleted, detail: null };
		if (o.status !== 'created' || !lacksMedia(o)) return null;
		if (o.audio === 'skipped' || o.picture === 'skipped') {
			return { text: 'Recording skipped', detail: null };
		}
		if (!o.error) return { text: 'Not recorded yet', detail: null };
		const missingOnly = (part: string, other: string) => part === 'failed' && other !== 'failed';
		const text = missingOnly(o.audio, o.picture)
			? 'No sentence audio'
			: missingOnly(o.picture, o.audio)
				? 'No screenshot'
				: 'Not recorded';
		return { text, detail: o.error.message };
	}

	function toggle(index: number) {
		const next = new Set(expanded);
		if (!next.delete(index)) next.add(index);
		expanded = next;
	}

	function duration(ms: number): string {
		const secs = Math.max(1, Math.round(ms / 1000));
		if (secs < 60) return plural(secs, 'second');
		const mins = Math.floor(secs / 60);
		if (mins < 60) return `${mins} min ${secs % 60} sec`;
		return `${Math.floor(mins / 60)} hr ${mins % 60} min`;
	}
</script>

{#snippet rowList(rows: Row[])}
	<ul>
		{#each rows as { item, index } (`${batch.id}:${index}`)}
			{@const outcome = item.outcome}
			{@const tag = tagOf(item)}
			<li>
				<div class="row">
					{#if outcome.status === 'created'}
						<button
							class="word btn-link"
							lang="ja"
							title="Open in Anki"
							onclick={() => openInAnki(outcome.note_id)}>{item.lemma}</button
						>
					{:else}
						<span class="word" lang="ja">{item.lemma}</span>
					{/if}
					<span class="sentence" lang="ja" title={item.sentence}>{item.sentence}</span>
					{#if item.adhoc}<span class="badge-soft">Ad-hoc</span>{/if}
					{#if tag?.detail}
						<button
							class="badge-soft"
							aria-expanded={expanded.has(index)}
							onclick={() => toggle(index)}
							>{tag.text}<Icon name={expanded.has(index) ? 'up' : 'down'} size={11} /></button
						>
					{:else if tag}
						<span class="badge-soft">{tag.text}</span>
					{/if}
				</div>
				{#if tag?.detail && expanded.has(index)}<p class="detail">{tag.detail}</p>{/if}
			</li>
		{/each}
	</ul>
{/snippet}

<Modal title="Batch summary" width="min(52rem, calc(100vw - 2rem))" {onclose}>
	<div class="body">
		<header class="heading">
			<h2 title={batch.source.title}>{batch.source.title}</h2>
			<p class="meta">
				{new Date(batch.started_at).toLocaleString()} ·
				<span class:attention={unfinished(status)} class:undone={undone(status)}>{status}</span>
				· {plural(batch.items.length, 'card')}
				{#if batch.finished_at !== null && batch.run_ms !== null}
					in {duration(batch.run_ms)}
				{/if}
			</p>
		</header>

		<div class="bar" aria-hidden="true">
			{#each BUCKET_ORDER as bucket (bucket)}
				<span style:background={toneOf(bucket)} style:flex={counts[bucket]}></span>
			{/each}
		</div>
		<ul class="legend">
			{#each BUCKET_ORDER.filter((b) => counts[b] > 0) as bucket (bucket)}
				<li>
					<span class="status-dot" style:color={toneOf(bucket)}></span>
					<strong>{counts[bucket]}</strong>
					{bucketCount(bucket)}
				</li>
			{/each}
		</ul>

		{#if batch.auto && $autoMode !== 'off'}
			<details class="auto">
				<summary><AutoWaiting /></summary>
				<AutoLedger />
			</details>
		{/if}

		{#if $batchSaveError}
			<p class="notice alert">
				{$batchSaveError} Retry and undo are unavailable until the saved record can be verified.
			</p>
		{:else if !retryable}
			<p class="notice">Load the original source to retry cards or restore the selection.</p>
		{/if}

		<div class="scroll">
			{#each problems as bucket (bucket)}
				<section class="panel" style:--tone={toneOf(bucket)}>
					<div class="panel-head">
						<h3>{BUCKETS[bucket]} ({counts[bucket]})</h3>
						<p>{ADVICE[bucket]}</p>
					</div>
					{#if bucket === 'incomplete' && unrecorded}
						<div class="steps"><RecordingSteps retryLabel="Retry media" /></div>
					{/if}
					{@render rowList(rowsIn([bucket]))}
				</section>
			{/each}

			{#if finished.length > 0}
				<details class="finished" open={problems.length === 0}>
					<summary>
						Finished
						<span class="count"
							>{finished.map((b) => `${counts[b]} ${bucketCount(b)}`).join(' · ')}</span
						>
					</summary>
					{@render rowList(rowsIn(finished))}
				</details>
			{/if}
		</div>
	</div>

	{#snippet footer()}
		<div class="dialog-footer">
			<ConfirmButton
				class="btn-ghost btn-danger"
				confirm="Delete {plural(noteIds.length, 'note')} from Anki?"
				title="Media files are kept"
				disabled={$playerBusy || !!$batchSaveError || noteIds.length === 0}
				onconfirm={() => void undoBatches([batch])}>Undo batch…</ConfirmButton
			>
			<button
				class="btn-ghost push-right"
				disabled={$playerBusy || !sameSource(batch, $fileResult)}
				onclick={restoreBatchSelection}>Restore selection</button
			>
			<button
				class="btn-secondary"
				disabled={noteIds.length === 0}
				onclick={() => void openAllInAnki(noteIds)}>Open in Anki ({noteIds.length})</button
			>
			{#if retryCount > 0}
				<button class="btn-primary" disabled={blocked} onclick={() => void retryBatches([batch])}
					>Mine {plural(retryCount, 'card')}</button
				>
			{/if}
			{#if mediaCount > 0}
				<button
					class={retryCount > 0 ? 'btn-secondary' : 'btn-primary'}
					disabled={blocked}
					onclick={() => void retryBatches([batch], true)}>Retry media</button
				>
			{/if}
			<button
				class={retryCount + mediaCount > 0 ? 'btn-secondary' : 'btn-primary'}
				onclick={onclose}>Done</button
			>
		</div>
	{/snippet}
</Modal>

<style>
	.body {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		min-height: 0;
		padding: 0.25rem 1rem 0.5rem;
	}
	.auto {
		padding: 0.4rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.auto summary {
		cursor: pointer;
	}
	.auto[open] summary {
		margin-bottom: 0.4rem;
	}
	.heading h2 {
		margin: 0;
		font-size: 1rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta {
		margin: 0.2rem 0 0;
		color: var(--text-muted);
		font-size: 0.8rem;
	}
	.attention {
		color: var(--warning);
	}
	.undone {
		color: var(--danger);
	}
	.bar {
		display: flex;
		gap: 2px;
		height: 0.5rem;
		overflow: hidden;
		border-radius: var(--radius-pill);
		background: var(--bg-raised);
	}
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
		margin: -0.25rem 0 0;
		padding: 0;
		list-style: none;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.legend li {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0;
		border: none;
	}
	.legend strong {
		color: var(--text);
	}
	.notice {
		margin: 0;
		font-size: 0.85rem;
		color: var(--text-muted);
	}
	.notice.alert {
		color: var(--warning);
	}
	.scroll {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		max-height: 52vh;
		min-height: 0;
		overflow: auto;
	}
	.panel {
		border: 1px solid var(--border);
		border-left: 3px solid var(--tone);
		border-radius: var(--radius);
		background: var(--bg-raised);
	}
	.panel-head {
		padding: 0.7rem 0.85rem 0.5rem;
	}
	h3 {
		margin: 0;
		font-size: 0.95rem;
	}
	.panel-head p {
		margin: 0.2rem 0 0;
		color: var(--text-muted);
		font-size: 0.8rem;
	}
	.steps {
		margin: 0 0.85rem 0.6rem;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius-sm);
		background: var(--bg-panel);
		font-size: 0.85rem;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		padding: 0.4rem 0.85rem;
		border-top: 1px solid var(--border);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
	}
	.word {
		flex-shrink: 0;
		font-weight: 600;
	}
	.sentence {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.detail {
		margin: 0.4rem 0 0.1rem;
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--bg-panel);
		color: var(--text-muted);
		font-size: 0.8rem;
		line-height: 1.45;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.finished {
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	.finished summary {
		padding: 0.6rem 0.85rem;
		font-weight: 600;
		font-size: 0.95rem;
		cursor: pointer;
	}
	.finished .count {
		margin-left: 0.4rem;
		color: var(--text-muted);
		font-size: 0.8rem;
		font-weight: normal;
	}
</style>
