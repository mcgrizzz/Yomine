<script lang="ts">
	import Modal from '$lib/components/shared/Modal.svelte';
	import BatchPauseDialog from './BatchPauseDialog.svelte';
	import BatchProgressDialog from './BatchProgressDialog.svelte';
	import BatchSummary from './BatchSummary.svelte';
	import {
		batchPause,
		batchPreviews,
		batchReplace,
		batchTarget,
		confirmReplaceBatch,
		lastBatch,
		mineQueueState,
		pauseChoices,
		resumeBatch,
		selectBatchTarget
	} from '$lib/stores/batches';
	import { batchSummaryOpen } from '$lib/stores/modals';
	import { poolRunning } from '$lib/stores/mining';
	import { countBuckets } from '$lib/batch';
	import { plural } from '$lib/plural';

	const NARROW = 'min(30rem, calc(100vw - 2rem))';
</script>

{#if $batchTarget}
	{@const choice = $batchTarget}
	<Modal
		title="Choose the recording tab"
		width={NARROW}
		dismissible={false}
		onclose={() => selectBatchTarget(null)}
	>
		<div class="body">
			<p>
				These subtitles were opened from a file. Choose the asbplayer video that should supply the
				audio and screenshots.
			</p>
			{#each choice.media as target (target.id)}
				{@const usable = target.active && target.loaded_subtitles.length > 0}
				<button
					class="target"
					disabled={!usable}
					onclick={() => selectBatchTarget({ target: target.id, record: true })}
				>
					{target.title ?? target.id}
					{#if !target.active}
						<span class="muted">— activate this tab first</span>
					{:else if target.loaded_subtitles.length === 0}
						<span class="muted">— load subtitles first</span>
					{/if}
				</button>
			{:else}
				<p class="muted">No video is available in asbplayer.</p>
			{/each}
		</div>
		{#snippet footer()}
			<div class="dialog-footer">
				{#if !choice.mediaRun}
					<button
						class="btn-secondary"
						onclick={() => selectBatchTarget({ target: null, record: false })}
					>
						Mine without recording
					</button>
				{/if}
				<button class="btn-ghost push-right" onclick={() => selectBatchTarget(null)}>Cancel</button>
			</div>
		{/snippet}
	</Modal>
{:else if $batchReplace}
	{@const previous = $batchReplace}
	{@const counts = countBuckets(previous.items)}
	{@const notCreated = counts.failed + counts.unattempted}
	<Modal
		title="Start a new batch?"
		width={NARROW}
		dismissible={false}
		onclose={() => confirmReplaceBatch(false)}
	>
		<div class="body">
			<p class="source" title={previous.source.title}>Last batch: {previous.source.title}</p>
			<ul>
				{#if previous.finished_at === null}<li>It stopped before finishing.</li>{/if}
				{#if notCreated > 0}<li>{plural(notCreated, 'card')} weren't created.</li>{/if}
				{#if counts.unconfirmed > 0}
					<li>
						{plural(counts.unconfirmed, 'card')} may or may not be in Anki; check before mining again.
					</li>
				{/if}
			</ul>
			<p>
				After you start a new one, you can still retry or undo the last batch under History in the
				top bar.
			</p>
		</div>
		{#snippet footer()}
			<div class="dialog-footer">
				<button class="btn-secondary" onclick={() => confirmReplaceBatch(false)}
					>Review last batch</button
				>
				<button class="btn-primary push-right" onclick={() => confirmReplaceBatch(true)}>
					Start new batch
				</button>
			</div>
		{/snippet}
	</Modal>
{:else if $batchPause}
	<BatchPauseDialog
		pause={$batchPause}
		choices={pauseChoices($batchPause)}
		onchoose={resumeBatch}
	/>
{:else if $mineQueueState && !$poolRunning}
	<BatchProgressDialog progress={$mineQueueState} previews={$batchPreviews} />
{:else if $batchSummaryOpen && $lastBatch}
	<BatchSummary batch={$lastBatch} onclose={() => batchSummaryOpen.set(false)} />
{/if}

<style>
	.body {
		padding: 0 1rem 0.5rem;
	}
	p {
		margin: 0.6rem 0;
	}
	ul {
		margin: 0.4rem 0;
		padding-left: 1.2rem;
	}
	.source {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.muted {
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.target {
		display: block;
		width: 100%;
		margin: 0.5rem 0;
		padding: 0.5rem 0.75rem;
		text-align: left;
	}
</style>
