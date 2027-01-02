<script lang="ts">
	import Icon from '$lib/components/shared/Icon.svelte';

	let {
		at,
		total,
		title,
		disabled = false,
		onstep
	}: {
		at: number;
		total: number;
		title?: string;
		disabled?: boolean;
		onstep: (at: number) => void;
	} = $props();
</script>

{#if total > 1}
	<span class="stepper">
		<button
			class="btn-icon btn-sm"
			aria-label="Previous sentence"
			disabled={disabled || at <= 0}
			onclick={() => onstep(at - 1)}><Icon name="left" size={14} /></button
		>
		<span {title}>Sentence {at + 1} of {total}</span>
		<button
			class="btn-icon btn-sm"
			aria-label="Next sentence"
			disabled={disabled || at === total - 1}
			onclick={() => onstep(at + 1)}><Icon name="right" size={14} /></button
		>
	</span>
{/if}

<style>
	.stepper {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}
</style>
