<script lang="ts">
	import { bottomAbove, keptClear } from '$lib/placement';
	import { initProgress, message, overlay } from '$lib/stores';
	import MessageCard from './MessageCard.svelte';

	let width = $state(0);
	let height = $state(0);
	let windowHeight = $state(0);
	const bottom = $derived.by(() => {
		void windowHeight;
		return bottomAbove($keptClear, { width, height });
	});
</script>

<svelte:window bind:innerHeight={windowHeight} />

<div class="corner" style:bottom="{bottom}px" bind:offsetWidth={width} bind:offsetHeight={height}>
	<div class="cards" role={$message?.kind === 'danger' ? 'alert' : 'status'}>
		{#each $message ? [$message] : [] as shown (shown)}
			<MessageCard {shown} />
		{/each}
	</div>
	{#if $initProgress && !$overlay}
		<div class="init-pill" role="status">{$initProgress}</div>
	{/if}
</div>

<style>
	.corner {
		position: fixed;
		left: 14px;
		z-index: var(--z-toast);
		display: grid;
		justify-items: start;
		gap: 0.5rem;
		max-width: calc(100% - 28px);
	}
	.cards {
		display: grid;
		min-width: 0;
	}
	.cards > :global(*) {
		grid-area: 1 / 1;
		align-self: end;
	}
	.init-pill {
		max-width: min(24rem, 100%);
		padding: 0.35rem 0.8rem;
		background: var(--bg-raised);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		color: var(--text-muted);
		font-size: 0.8rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		box-shadow: var(--shadow-overlay);
	}
</style>
