<script lang="ts">
	import Modal from '$lib/components/shared/Modal.svelte';
	import type { MinedBefore } from '$lib/ipc';
	import {
		answerMinedBefore,
		autoMineBlocked,
		autoMinedBefore,
		autoMode,
		fileResult,
		minedBeforeSummary,
		playerBusy
	} from '$lib/stores';

	let { found }: { found: MinedBefore } = $props();

	let always = $state(false);
	const verb = $derived($autoMode === 'review' ? 'Review' : 'Mine');
</script>

<Modal
	title="Already mined this file"
	width="min(30rem, calc(100vw - 2rem))"
	dismissible={false}
	onclose={() => autoMinedBefore.set(null)}
>
	<div class="body">
		<strong class="title">{$fileResult?.source_file.title}</strong>
		<p class="muted">{minedBeforeSummary(found)}.</p>
		<p>{verb} it again anyway?</p>
		<label class="always">
			<input type="checkbox" bind:checked={always} />
			Do the same for the rest of this session
		</label>
	</div>
	{#snippet footer()}
		<div class="dialog-footer">
			{#if $autoMineBlocked}<p class="hint">{$autoMineBlocked}</p>{/if}
			<button
				class="btn-primary"
				disabled={$playerBusy || $autoMineBlocked !== null}
				onclick={() => void answerMinedBefore(true, always)}>{verb} anyway</button
			>
			<button class="btn-ghost push-right" onclick={() => void answerMinedBefore(false, always)}
				>Skip</button
			>
		</div>
	{/snippet}
</Modal>

<style>
	.body {
		display: grid;
		gap: 0.4rem;
		padding: 0.25rem 1rem 0.75rem;
	}
	.body p {
		margin: 0;
	}
	.title {
		overflow-wrap: anywhere;
	}
	.muted {
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.always {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		margin-top: 0.3rem;
		font-size: 0.85rem;
	}
</style>
