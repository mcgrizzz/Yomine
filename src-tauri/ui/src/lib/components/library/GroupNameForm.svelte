<script lang="ts">
	import { onEscape } from '$lib/dismiss';

	let {
		value = '',
		action,
		placeholder = 'New group',
		autofocus = false,
		onsave,
		oncancel
	}: {
		value?: string;
		action: string;
		placeholder?: string;
		autofocus?: boolean;
		onsave: (name: string) => unknown;
		oncancel?: () => void;
	} = $props();

	// svelte-ignore state_referenced_locally -- the form edits its own copy.
	let name = $state(value);

	$effect(() => {
		if (oncancel) return onEscape(oncancel);
	});

	function onsubmit(e: SubmitEvent) {
		e.preventDefault();
		if (!name.trim()) return;
		onsave(name);
		name = '';
	}

	function focusAndSelect(node: HTMLInputElement) {
		if (!autofocus) return;
		node.focus();
		node.select();
	}
</script>

<form {onsubmit}>
	<input
		type="text"
		{placeholder}
		aria-label="Group name"
		maxlength="80"
		bind:value={name}
		use:focusAndSelect
	/>
	<button type="submit" class="btn-secondary btn-sm" disabled={!name.trim()}>{action}</button>
	{#if oncancel}<button type="button" class="btn-ghost btn-sm" onclick={oncancel}>Cancel</button
		>{/if}
</form>

<style>
	form {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
	}
	input {
		flex: 1;
		min-width: 0;
		font-size: 0.875rem;
	}
</style>
