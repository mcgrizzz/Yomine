<script lang="ts">
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import Modal from './Modal.svelte';
	import { poolPicks, poolResults, queuedCount } from '$lib/stores';

	let asking = $state(false);
	const poolUnmined = $derived(($poolPicks?.picks.length ?? 0) > 0 && $poolResults.length === 0);
	const lost = $derived(
		[
			$queuedCount > 0 && `${$queuedCount} selected term${$queuedCount === 1 ? '' : 's'}`,
			poolUnmined && "Pool Mining's picks"
		].filter(Boolean)
	);

	$effect(() => {
		const unlisten = getCurrentWindow().onCloseRequested((e) => {
			if (lost.length === 0) return;
			e.preventDefault();
			asking = true;
		});
		return () => void unlisten.then((stop) => stop());
	});
</script>

{#if asking}
	<Modal
		title="Close Yomine?"
		width="min(26rem, calc(100vw - 2rem))"
		onclose={() => (asking = false)}
	>
		<p class="body">{lost.join(' and ')} will be lost.</p>
		{#snippet footer()}
			<footer>
				<button class="danger" onclick={() => void getCurrentWindow().destroy()}
					>Close anyway</button
				>
				<button class="primary" onclick={() => (asking = false)}>Keep working</button>
			</footer>
		{/snippet}
	</Modal>
{/if}

<style>
	.body {
		margin: 0;
		padding: 0.25rem 1rem 0.75rem;
	}
	footer {
		display: flex;
		gap: 0.75rem;
		padding: 0.75rem 1rem 0;
		border-top: 1px solid var(--border);
	}
	.danger {
		margin-right: auto;
	}
	footer .primary {
		font-weight: 600;
		color: var(--bg-deep);
		background: var(--accent);
		border-color: var(--accent);
	}
</style>
