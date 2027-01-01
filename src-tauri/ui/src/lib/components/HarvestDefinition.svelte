<script lang="ts">
	import { cachedEntries, entryLabel, fetchEntries } from '$lib/definitions';
	import type { DefinitionEntry } from '$lib/ipc';
	import { defaultEntry, settings } from '$lib/stores';
	import DefinitionPopover from './DefinitionPopover.svelte';
	import Glossary from './Glossary.svelte';

	let {
		id,
		lemma,
		lexeme,
		entryIndex,
		onpick
	}: {
		id: string;
		lemma: string;
		lexeme: string | null;
		entryIndex: number | null;
		onpick?: (index: number) => void;
	} = $props();

	let entries = $state<DefinitionEntry[] | null | undefined>();
	let usual = $state<number | null | undefined>();
	let picker = $state<DOMRect | null>(null);
	let attempt = $state(0);

	// The parent rebuilds its row on every pick; only a different word needs another lookup.
	const word = $derived(JSON.stringify([id, lemma, lexeme]));

	$effect(() => {
		void attempt;
		const [term, text, sense] = JSON.parse(word) as [string, string, string | null];
		let current = true;
		picker = null;
		usual = undefined;
		entries = cachedEntries(text);
		const wait = setTimeout(() => {
			if (!entries)
				fetchEntries(text, true).then(
					(list) => current && (entries = list),
					() => current && (entries = null)
				);
			void defaultEntry(term, text, null, sense).then((d) => current && (usual = d ? d.index : 0));
		}, 120);
		return () => {
			current = false;
			clearTimeout(wait);
		};
	});

	const index = $derived(entryIndex ?? usual);
	const shown = $derived(
		!entries || index === undefined ? undefined : (entries.find((e) => e.index === index) ?? null)
	);
	const changed = $derived(entryIndex !== null && usual !== undefined && entryIndex !== usual);
</script>

<section>
	<div class="head">
		{#if shown}
			<span class="entry" lang="ja">{entryLabel(shown, lemma)}</span>
			{#if usual !== undefined}
				<span class="state" class:changed>{changed ? 'Changed' : 'Default entry'}</span>
			{/if}
		{/if}
		{#if onpick && entries && entries.length > 1}
			<button
				class="btn-link"
				onclick={(e) => {
					e.stopPropagation();
					picker = e.currentTarget.getBoundingClientRect();
				}}>Change entry ({entries.length})</button
			>
		{/if}
	</div>
	{#if entries === null}
		<p>
			Yomitan didn't answer. <button class="btn-link" onclick={() => attempt++}>Try again</button>
		</p>
	{:else if shown === undefined}
		<p>Looking up the definition…</p>
	{:else if shown === null}
		<p>Yomitan has no entry for this word.</p>
	{:else}
		<div class="glossary"><Glossary html={shown.glossary_html} /></div>
	{/if}
</section>

{#if picker && onpick}
	<DefinitionPopover
		text={lemma}
		anchor={picker}
		scale={$settings?.definition_scale ?? 1}
		pickedIndex={index ?? undefined}
		onpick={(entry) => onpick(entry.index)}
		onclose={() => (picker = null)}
	/>
{/if}

<style>
	section {
		display: grid;
		gap: 0.5rem;
		padding-top: 0.9rem;
		border-top: 1px solid var(--border);
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.3rem 0.75rem;
	}
	.entry {
		font-weight: 600;
	}
	.state,
	p,
	.btn-link {
		font-size: 0.82rem;
	}
	.state,
	p {
		margin: 0;
		color: var(--text-muted);
	}
	.state.changed {
		color: var(--warning);
	}
	.glossary {
		font-size: 0.95rem;
		line-height: 1.55;
	}
</style>
