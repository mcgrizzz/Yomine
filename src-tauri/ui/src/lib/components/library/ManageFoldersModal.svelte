<script lang="ts">
	import { addFolder, removeFolder, settings } from '$lib/stores';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import Modal from '$lib/components/shared/Modal.svelte';

	let { onclose }: { onclose: () => void } = $props();

	const roots = $derived($settings?.pool.roots ?? []);
	let addButton = $state<HTMLButtonElement | null>(null);

	async function remove(root: string) {
		await removeFolder(root);
		addButton?.focus();
	}
</script>

<Modal title="Library folders" width="min(40rem, 92%)" {onclose}>
	{#if roots.length > 0}
		<ul>
			{#each roots as root (root)}
				<li>
					<Icon name="folder" />
					<span class="path truncate" title={root}>{root}</span>
					<ConfirmButton
						class="btn-ghost btn-sm"
						armedClass="btn-secondary btn-sm btn-danger"
						confirm="Remove from Library?"
						onconfirm={() => void remove(root)}>Remove</ConfirmButton
					>
				</li>
			{/each}
		</ul>
		<p class="hint">
			Removing a folder only takes it out of the Library. Your files stay where they are.
		</p>
	{:else}
		<p class="hint">
			No folders saved yet. Add the folder your shows are in, and they appear in the Library.
		</p>
	{/if}

	{#snippet footer()}
		<div class="dialog-footer">
			<button class="btn-secondary" bind:this={addButton} onclick={() => void addFolder()}
				><Icon name="folder-add" /> Add folder…</button
			>
			<button class="btn-ghost push-right" onclick={onclose}>Done</button>
		</div>
	{/snippet}
</Modal>

<style>
	ul,
	p {
		margin: 0;
		padding: 0 1rem;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 2.4rem;
		color: var(--quiet);
	}
	.path {
		flex: 1;
		color: var(--text);
	}
</style>
