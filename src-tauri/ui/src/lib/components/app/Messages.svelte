<script lang="ts">
	import { bottomAbove, keptClear } from '$lib/placement';
	import {
		dismissMessage,
		initProgress,
		messages,
		overlay,
		shownMessages,
		type QueuedMessage
	} from '$lib/stores';
	import MessageCard from './MessageCard.svelte';

	let width = $state(0);
	let height = $state(0);
	let windowHeight = $state(0);
	const bottom = $derived.by(() => {
		void windowHeight;
		return bottomAbove($keptClear, { width, height });
	});

	let pointed = $state(false);
	let focused = $state<number | null>(null);

	let visible: QueuedMessage[] = [];
	const cards = $derived.by(() => {
		const staying = pointed ? $shownMessages.filter((m) => visible.includes(m)) : [];
		return (visible = staying.length > 0 ? staying : $shownMessages);
	});
	const held = $derived(pointed || cards.some((m) => m.id === focused));

	$effect(() => {
		const stops = $messages.map(({ id, validWhile }) =>
			validWhile?.subscribe((valid) => valid || dismissMessage(id))
		);
		return () => stops.forEach((stop) => stop?.());
	});
</script>

<svelte:window bind:innerHeight={windowHeight} />

<div class="room">
	<div class="corner" style:bottom="{bottom}px" bind:offsetWidth={width} bind:offsetHeight={height}>
		<div
			class="cards"
			role="group"
			aria-label="Messages"
			style:--cards={cards.length}
			onmousemove={() => (pointed = true)}
			onmouseleave={() => (pointed = false)}
		>
			{#each ['status', 'alert'] as role (role)}
				<div class="live" {role} aria-atomic="false">
					{#each cards.filter((m) => (m.kind === 'danger') === (role === 'alert')) as shown (shown.id)}
						<MessageCard {shown} {held} onfocus={(id) => (focused = id)} />
					{/each}
				</div>
			{/each}
		</div>
		{#if $initProgress && !$overlay}
			<div class="init-pill" role="status">{$initProgress}</div>
		{/if}
	</div>
</div>

<style>
	.room {
		position: fixed;
		inset: 0;
		z-index: var(--z-toast);
		container-type: size;
		pointer-events: none;
	}
	.corner {
		position: absolute;
		left: 14px;
		display: grid;
		justify-items: start;
		gap: 0.5rem;
		max-width: calc(100% - 28px);
		pointer-events: auto;
	}
	.cards {
		display: grid;
		gap: 0.5rem;
		min-width: 0;
	}
	.live {
		display: contents;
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
