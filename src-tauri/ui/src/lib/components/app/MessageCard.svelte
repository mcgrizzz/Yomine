<script lang="ts">
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { dismissMessage, type QueuedMessage } from '$lib/stores';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';

	let {
		shown,
		held,
		onfocus
	}: { shown: QueuedMessage; held: boolean; onfocus: (id: number | null) => void } = $props();

	const MARKS = { success: 'check', info: 'info', warning: 'alert', danger: 'x' } as const;
	const { action } = $derived(shown);

	const close = () => dismissMessage(shown.id);

	$effect(() => {
		if (shown.kind === 'danger' || held) return;
		const timer = setTimeout(close, action ? 10_000 : 5_000);
		return () => clearTimeout(timer);
	});

	function act() {
		close();
		void action?.run();
	}
</script>

<div
	class="card on-raised"
	role="group"
	style:--tone="var(--{shown.kind})"
	style:order={shown.id}
	onfocusin={() => onfocus(shown.id)}
	onfocusout={() => onfocus(null)}
	transition:fly={{ y: 12, duration: prefersReducedMotion.current ? 0 : 180 }}
>
	<span class="ring"><span class="mark"><Icon name={MARKS[shown.kind]} size={14} /></span></span>
	<div class="text">
		<strong>{shown.title}</strong>
		<p>{shown.text}</p>
		{#if shown.detail}<p>{shown.detail}</p>{/if}
	</div>
	{#if action?.confirm}
		<ConfirmButton
			class="btn-secondary btn-sm"
			armedClass="btn-secondary btn-sm"
			confirm={action.confirm}
			onconfirm={act}>{action.label}</ConfirmButton
		>
	{:else if action}
		<button class="btn-secondary btn-sm" onclick={act}>{action.label}</button>
	{/if}
	{#if shown.kind === 'danger'}
		<button class="btn-icon btn-sm close" aria-label="Close" onclick={close}
			><Icon name="x" size={13} /></button
		>
	{/if}
</div>

<style>
	.card {
		display: flex;
		align-items: center;
		gap: 13px;
		width: 336px;
		max-width: 100%;
		min-height: 62px;
		padding: 11px 15px 11px 13px;
		background:
			radial-gradient(
				circle at 30px 50%,
				color-mix(in srgb, var(--tone) var(--glow), transparent),
				transparent 190px
			),
			var(--card);
		border-radius: 10px;
		box-shadow: var(--shadow-modal);
	}
	.ring,
	.mark {
		display: grid;
		flex-shrink: 0;
		place-items: center;
		border-radius: 50%;
	}
	.ring {
		width: 36px;
		height: 36px;
		background: color-mix(in srgb, var(--text) 9%, transparent);
	}
	.mark {
		width: 22px;
		height: 22px;
		color: var(--bg-deep);
		background: var(--tone);
	}
	.mark :global(svg) {
		stroke-width: 4;
	}
	.text {
		flex: 1;
		min-width: 0;
		max-height: min(12rem, 45cqh / var(--cards));
		padding-block: 1px;
		overflow-y: auto;
		overflow-wrap: anywhere;
		white-space: pre-line;
	}
	strong {
		display: block;
		font-size: 14px;
		font-weight: 600;
	}
	p {
		margin: 0;
		font-size: 12.5px;
		line-height: 1.4;
		color: var(--quiet);
	}
	p + p {
		margin-top: 4px;
	}
	.card :global(.btn-secondary) {
		font-weight: 600;
	}
	.close {
		align-self: flex-start;
		margin: -4px -8px 0 -6px;
	}
</style>
