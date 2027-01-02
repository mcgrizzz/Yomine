<script lang="ts">
	import { onDestroy } from 'svelte';
	import { listWorkArtwork, type Artwork, type ArtworkChoice, type Media } from '$lib/ipc';
	import { openExternal, setArtwork } from '$lib/stores';
	import Modal from '$lib/components/shared/Modal.svelte';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	let {
		work,
		title,
		onchange,
		onclose
	}: {
		work: Media['work'];
		title: string;
		onchange: (image: string | null, of: Media['work']) => void;
		onclose: () => void;
	} = $props();

	let choices = $state<ArtworkChoice[] | null>(null);
	let error = $state<string | null>(null);
	let kind = $state<Artwork['kind']>('poster');
	let saving = $state<string | null>(null);
	const shown = $derived(choices?.filter((c) => c.kind === kind) ?? []);
	const count = (kind: Artwork['kind']) =>
		choices ? ` (${choices.filter((c) => c.kind === kind).length})` : '';

	async function load() {
		error = null;
		try {
			choices = await listWorkArtwork(work.kind, work.tmdb_id);
			kind = choices.find((c) => c.chosen)?.kind ?? 'poster';
		} catch (e) {
			error = String(e);
		}
	}
	$effect(() => void load());

	let dismissed = false;
	onDestroy(() => (dismissed = true));

	async function choose(artwork: Artwork | null) {
		if (saving !== null) return;
		saving = artwork?.file_path ?? '';
		const of = $state.snapshot(work);
		error = null;
		try {
			onchange(
				await setArtwork(of, artwork && { file_path: artwork.file_path, kind: artwork.kind }),
				of
			);
			// The same picker may be open again by now, and isn't this one's to close.
			if (!dismissed) onclose();
		} catch (e) {
			error = String(e);
		} finally {
			saving = null;
		}
	}
</script>

<Modal title="Artwork for {title}" width="min(56rem, 92%)" height="80%" {onclose}>
	{#snippet actions()}
		<Segmented
			label="Kind of artwork"
			value={kind}
			options={[
				{ value: 'poster', label: `Posters${count('poster')}` },
				{ value: 'backdrop', label: `Backdrops${count('backdrop')}` }
			]}
			onchange={(k) => (kind = k)}
		/>
		<button class="btn-ghost btn-sm" disabled={saving !== null} onclick={() => void choose(null)}
			>Use the default</button
		>
	{/snippet}
	{#if error}
		<p class="error" role="alert">
			{error}
			{#if !choices}<button class="btn-secondary btn-sm" onclick={() => void load()}
					>Try again</button
				>{/if}
		</p>
	{/if}
	{#if choices}
		<ul class={kind}>
			{#each shown as choice (choice.file_path)}
				<li>
					<button
						aria-pressed={choice.chosen}
						aria-label="{kind === 'poster' ? 'Poster' : 'Backdrop'} {shown.indexOf(choice) + 1}"
						disabled={saving !== null}
						class:saving={saving === choice.file_path}
						onclick={() => void choose(choice)}
						><img
							src={choice.preview}
							alt=""
							loading="lazy"
							style:aspect-ratio={choice.aspect_ratio || (kind === 'poster' ? 2 / 3 : 16 / 9)}
						/></button
					>
				</li>
			{:else}
				<li class="none hint">TMDB has no {kind}s for it.</li>
			{/each}
		</ul>
		<p class="hint">
			Artwork comes from <button
				class="btn-link"
				onclick={() => void openExternal(`https://www.themoviedb.org/${work.kind}/${work.tmdb_id}`)}
				>TMDB</button
			>.
		</p>
	{:else if !error}
		<p class="hint">Loading the artwork…</p>
	{/if}
</Modal>

<style>
	ul,
	p {
		margin: 0;
		padding: 0 1rem;
		list-style: none;
	}
	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
		align-items: start;
		gap: 0.75rem;
		padding-top: 3px;
	}
	ul.backdrop {
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
	}
	li button {
		display: block;
		width: 100%;
		overflow: hidden;
		padding: 0;
		background: var(--bg-deep);
		border: 2px solid transparent;
	}
	li button:hover:not(:disabled) {
		border-color: var(--border-control);
	}
	li button[aria-pressed='true'],
	li button.saving {
		border-color: var(--accent);
	}
	li button.saving {
		opacity: 1;
	}
	img {
		display: block;
		width: 100%;
		object-fit: cover;
	}
	.none {
		grid-column: 1 / -1;
		padding: 2rem 0;
		text-align: center;
	}
	.error {
		color: var(--danger);
	}
</style>
