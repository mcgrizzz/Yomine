<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		form: { dirty: boolean; armed: boolean };
		onsave?: () => void;
		submits?: string;
		oncancel: () => void;
		restore?: { label: string; title: string; run: () => void };
		invalid?: boolean;
		problem?: string | null;
		busy?: boolean;
		saveLabel?: string;
		children?: Snippet;
	}

	let {
		form,
		onsave,
		submits,
		oncancel,
		restore,
		invalid = false,
		problem = null,
		busy = false,
		saveLabel = 'Save Settings',
		children
	}: Props = $props();
</script>

<hr />
<div class="status" role="status">
	{#if form.armed}⚠ Unsaved changes — dismiss again to discard{:else if problem}⚠ {problem}{:else if form.dirty}⚠
		Settings have been modified{/if}
</div>
<footer>
	<button
		class="btn-primary"
		type={submits ? 'submit' : 'button'}
		form={submits}
		disabled={!form.dirty || invalid || busy}
		onclick={submits ? undefined : onsave}>{saveLabel}</button
	>
	<button class="btn-ghost" disabled={!form.dirty || busy} onclick={oncancel}
		>Discard Changes</button
	>
	<div class="end">
		{@render children?.()}
		{#if restore}
			<button class="btn-ghost" disabled={busy} title={restore.title} onclick={restore.run}
				>{restore.label}</button
			>
		{/if}
	</div>
</footer>

<style>
	hr {
		border: none;
		border-top: 1px solid var(--border);
		margin: 0 1rem;
	}
	.status {
		min-height: 1.2rem;
		padding: 0 1rem;
		font-size: 0.85rem;
		color: var(--warning);
	}
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		padding: 0 1rem;
	}
	.end {
		display: flex;
		gap: 0.5rem;
		margin-left: auto;
	}
</style>
