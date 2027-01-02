<script lang="ts">
	import Modal from '$lib/components/shared/Modal.svelte';
	import RecordingSteps from './RecordingSteps.svelte';
	import type { BatchPauseState, PauseChoice } from '$lib/stores/batches';
	import { openAnkiModalAt } from '$lib/stores/modals';

	interface Props {
		pause: BatchPauseState;
		choices: PauseChoice[];
		onchoose: (choice: PauseChoice) => void;
	}

	let { pause, choices, onchoose }: Props = $props();

	const created = $derived(pause.item.outcome.status === 'created');
	const shared = $derived(pause.failure.scope === 'shared');
	const unrecorded = $derived(pause.failure.kind === 'media_unverified');
	const unmapped = $derived(
		pause.failure.kind === 'media_fields_unset' ? (pause.failure.note_type ?? '') : null
	);
	const headline = $derived(
		unmapped !== null
			? `${unmapped} has no fields for audio and screenshots`
			: unrecorded
				? "asbplayer didn't record this card"
				: created
					? "The card's media wasn't added"
					: shared
						? "Cards can't be created right now"
						: "This card wasn't created"
	);

	function describe(choice: PauseChoice): { label: string; detail: string } {
		switch (choice) {
			case 'retry':
				if (created) {
					return {
						label: 'Retry media',
						detail: 'Record audio and a screenshot for this card again.'
					};
				}
				if (shared) {
					return {
						label: 'Retry after fixing',
						detail: 'Try this card again once the problem is fixed.'
					};
				}
				return { label: 'Retry card', detail: 'Try creating this card again.' };
			case 'without_dictionary_media':
				return {
					label: 'Create without dictionary media',
					detail: "Create this card without the Yomitan audio or images Anki couldn't save."
				};
			case 'skip':
				if (created) {
					return {
						label: 'Skip media for this card',
						detail: 'Keep the card as is and record the rest.'
					};
				}
				return {
					label: 'Skip this card',
					detail: 'Leave it uncreated and continue with the next card.'
				};
			case 'stop':
				return { label: 'Stop batch', detail: '' };
		}
	}
</script>

<Modal
	title="Batch paused"
	width="min(34rem, calc(100vw - 2rem))"
	dismissible={false}
	onclose={() => onchoose('stop')}
>
	<div class="body">
		<div class="card">
			<strong class="word" lang="ja">{pause.item.lemma}</strong>
			<span class="badge-soft" class:ok={created}
				>{created ? 'Card created' : 'Card not created'}</span
			>
		</div>
		<p class="sentence truncate" lang="ja">{pause.item.sentence}</p>

		<h3>{headline}</h3>
		{#if unrecorded}
			<RecordingSteps retryLabel="Retry media" />
		{:else if unmapped !== null}
			<p class="message">
				Choose which of its fields get the sentence audio and the screenshot. No cards were created
				without them.
			</p>
			<button
				class="choice advised"
				onclick={() => {
					onchoose('stop');
					openAnkiModalAt(unmapped);
				}}
				><span class="label">Stop and open Anki preferences</span><span class="detail"
					>Save the fields there, then mine the remaining cards from the batch summary.</span
				></button
			>
		{:else}
			<p class="message">{pause.failure.message}</p>
		{/if}
		{#if unmapped === null}
			{#if shared}
				<p class="shared">This affects the remaining cards too, so skipping isn't offered.</p>
			{/if}

			<div class="choices" role="group" aria-label="How to continue">
				{#each choices.filter((c) => c !== 'stop') as choice (choice)}
					{@const option = describe(choice)}
					<button
						class="choice"
						class:advised={choice === 'retry'}
						onclick={() => onchoose(choice)}
					>
						<span class="label">{option.label}</span>
						<span class="detail">{option.detail}</span>
					</button>
				{/each}
			</div>
		{/if}

		<details>
			<summary>Technical details</summary>
			<p class="raw"><strong>{pause.failure.stage}:</strong> {pause.failure.message}</p>
		</details>
	</div>
	{#snippet footer()}
		<div class="dialog-footer">
			<span class="muted note">
				Cards already created are kept. Retry media can add missing recordings later.
			</span>
			<button class="btn-secondary push-right" onclick={() => onchoose('stop')}>Stop batch</button>
		</div>
	{/snippet}
</Modal>

<style>
	.body {
		padding: 0.25rem 1rem 0.5rem;
	}
	.card {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.word {
		font-size: 1.2rem;
	}
	.ok {
		--tone: var(--success);
	}
	.sentence {
		margin: 0.25rem 0 0;
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	h3 {
		margin: 1rem 0 0.4rem;
		font-size: 1.1rem;
	}
	.message {
		margin: 0;
		line-height: 1.5;
		overflow-wrap: anywhere;
	}
	.shared {
		margin: 0.5rem 0 0;
		color: var(--warning);
		font-size: 0.85rem;
	}
	.choices {
		display: grid;
		gap: 0.5rem;
		margin-top: 1rem;
	}
	.choice {
		display: grid;
		gap: 0.2rem;
		padding: 0.6rem 0.8rem;
		text-align: left;
		white-space: normal;
	}
	.choice.advised {
		border-color: color-mix(in srgb, var(--accent) 50%, transparent);
		background: color-mix(in srgb, var(--accent) 12%, var(--bg-raised));
	}
	.choice.advised:hover {
		background: color-mix(in srgb, var(--accent) 20%, var(--bg-raised));
	}
	.label {
		font-weight: 600;
	}
	.detail {
		color: var(--quiet);
		font-size: 0.8rem;
		line-height: 1.4;
	}
	details {
		margin-top: 0.9rem;
		color: var(--text-muted);
		font-size: 0.8rem;
	}
	summary {
		width: fit-content;
		cursor: pointer;
	}
	.raw {
		margin: 0.4rem 0 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.muted {
		color: var(--text-muted);
		font-size: 0.8rem;
	}
	.note {
		flex: 1;
	}
</style>
