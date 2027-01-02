<script lang="ts">
	import { relaunch } from '@tauri-apps/plugin-process';
	import Modal from '$lib/components/shared/Modal.svelte';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import * as ipc from '$lib/ipc';
	import { playerBusy, profilesModalOpen, reportError } from '$lib/stores';

	const RESTART_NOTE =
		'Yomine restarts to switch profiles; the loaded file and any queued mining are lost.';

	type RowEdit = { slug: string; mode: 'rename' | 'copy'; value: string };

	let profiles = $state<ipc.Profile[]>([]);
	let newName = $state('');
	let editing = $state<RowEdit | null>(null);
	let busy = $state(false);
	const locked = $derived(busy || $playerBusy);

	$effect(() => {
		if ($profilesModalOpen) void hydrate();
	});

	async function hydrate() {
		newName = '';
		editing = null;
		profiles = (await ipc.listProfiles()).profiles;
	}

	async function run(action: () => Promise<{ requires_relaunch: boolean } | void>) {
		if ($playerBusy) return;
		busy = true;
		try {
			const result = await action();
			if (result && result.requires_relaunch) {
				await relaunch();
				return;
			}
			await hydrate();
		} catch (err) {
			reportError('Couldn’t change the profiles', err);
			busy = false;
			return;
		}
		busy = false;
	}

	const create = () => run(() => ipc.createProfile(newName));

	function startEdit(p: ipc.Profile, mode: 'rename' | 'copy') {
		editing = {
			slug: p.slug,
			mode,
			value: mode === 'copy' ? `${p.display_name} copy` : p.display_name
		};
	}

	function commitEdit() {
		const edit = editing;
		if (!edit || edit.value.trim() === '') return;
		editing = null;
		void run(() =>
			edit.mode === 'copy'
				? ipc.copyProfile(edit.slug, edit.value)
				: ipc.renameProfile(edit.slug, edit.value)
		);
	}
</script>

<Modal
	open={$profilesModalOpen}
	title="Profiles"
	width="min(520px, 92%)"
	onclose={() => profilesModalOpen.set(false)}
>
	<p class="intro">
		Each profile keeps its own settings, ignore list and mined-card history. Frequency dictionaries
		are shared by all of them.
	</p>

	<div class="list">
		{#each profiles as p (p.slug)}
			<div class="profile-row">
				{#if editing?.slug === p.slug}
					{@const copying = editing.mode === 'copy'}
					<input
						class="rename"
						bind:value={editing.value}
						onkeydown={(e) => e.key === 'Enter' && commitEdit()}
						aria-label={copying
							? `Name for the copy of ${p.display_name}`
							: `New name for ${p.display_name}`}
					/>
					<button
						class={copying ? 'btn-primary' : 'btn-secondary'}
						onclick={commitEdit}
						disabled={$playerBusy || editing.value.trim() === ''}
					>
						{copying ? 'Copy & Restart' : 'Save'}
					</button>
					<button class="btn-icon" aria-label="Cancel" onclick={() => (editing = null)}
						><Icon name="x" /></button
					>
				{:else}
					<span class="name truncate">{p.display_name}</span>
					<span class="state">
						{#if p.active}
							<span class="badge-soft active">active</span>
						{:else}
							<ConfirmButton
								class="btn-secondary btn-sm"
								armedClass="btn-primary btn-sm"
								confirm="Restart now?"
								title={RESTART_NOTE}
								disabled={locked}
								onconfirm={() => run(() => ipc.switchProfile(p.slug))}>Switch</ConfirmButton
							>
						{/if}
					</span>
					<span class="actions">
						<button
							class="btn-icon btn-sm"
							aria-label={`Copy ${p.display_name}`}
							title={`Duplicate ${p.display_name}'s settings, ignore list and mined history`}
							disabled={locked}
							onclick={() => startEdit(p, 'copy')}><Icon name="copy" /></button
						>
						<button
							class="btn-icon btn-sm"
							aria-label={`Rename ${p.display_name}`}
							disabled={locked}
							onclick={() => startEdit(p, 'rename')}><Icon name="edit" /></button
						>
						<ConfirmButton
							class="btn-icon btn-sm"
							armedClass="btn-secondary btn-danger btn-sm"
							confirm="Delete everything?"
							aria-label={`Delete ${p.display_name}`}
							title={profiles.length < 2
								? 'The last profile cannot be deleted'
								: `Permanently deletes ${p.display_name}'s settings, ignore list and mined history`}
							disabled={locked || profiles.length < 2}
							onconfirm={() => run(() => ipc.deleteProfile(p.slug))}
							><Icon name="trash" /></ConfirmButton
						>
					</span>
				{/if}
			</div>
		{/each}
	</div>

	{#snippet footer()}
		<div class="status" class:wait={$playerBusy} role="status">
			{$playerBusy ? 'Wait for mining to finish, or stop it, first.' : RESTART_NOTE}
		</div>
		<footer>
			<input
				bind:value={newName}
				onkeydown={(e) => e.key === 'Enter' && newName.trim() !== '' && create()}
				placeholder="New profile name…"
				aria-label="New profile name"
			/>
			<button class="btn-primary" disabled={locked || newName.trim() === ''} onclick={create}>
				Create &amp; Restart
			</button>
		</footer>
	{/snippet}
</Modal>

<style>
	.intro {
		margin: 0;
		padding: 0 1rem;
		font-size: 0.85rem;
		color: var(--text-muted);
	}
	.list {
		display: flex;
		flex-direction: column;
		padding: 0 1rem;
	}
	.profile-row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 2.5rem;
		border-bottom: 1px solid var(--border);
	}
	.state {
		display: inline-flex;
		align-items: center;
		justify-content: flex-end;
		gap: 0.3rem;
		min-width: 5rem;
	}
	.rename {
		flex: 1;
		min-width: 0;
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}
	.status {
		padding: 0 1rem;
		font-size: 0.85rem;
		color: var(--text-muted);
	}
	.wait {
		color: var(--warning);
	}
	footer {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		padding: 0 1rem;
	}
	footer input {
		flex: 1;
		min-width: 0;
	}
	.name {
		flex: 1;
	}
	.active {
		--tone: var(--success);
	}
</style>
