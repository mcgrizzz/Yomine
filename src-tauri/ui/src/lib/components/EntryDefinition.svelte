<script lang="ts">
	import { entryLabel } from '$lib/definitions';
	import type { DefinitionEntry } from '$lib/ipc';
	import Glossary from './Glossary.svelte';

	let {
		lemma,
		entries,
		shown,
		changed,
		changeLabel,
		disabled = false,
		onchange,
		onretry
	}: {
		lemma: string;
		entries: DefinitionEntry[] | null | undefined;
		shown: DefinitionEntry | null | undefined;
		changed: boolean | undefined;
		changeLabel: string;
		disabled?: boolean;
		onchange?: (anchor: DOMRect) => void;
		onretry: () => void;
	} = $props();
</script>

<section>
	<div class="head">
		{#if shown}
			<span class="entry" lang="ja">{entryLabel(shown, lemma)}</span>
			{#if changed !== undefined}
				<span class="state" class:changed>{changed ? 'Changed' : 'Default entry'}</span>
			{/if}
		{/if}
		{#if onchange && entries && entries.length > 1}
			<button
				class="btn-link"
				{disabled}
				onclick={(e) => {
					e.stopPropagation();
					onchange(e.currentTarget.getBoundingClientRect());
				}}>{changeLabel}</button
			>
		{/if}
	</div>
	{#if entries === null}
		<p>Yomitan didn't answer. <button class="btn-link" onclick={onretry}>Try again</button></p>
	{:else if shown === undefined}
		<p>Looking up the definition…</p>
	{:else if shown === null}
		<p>Yomitan has no entry for this word.</p>
	{:else}
		<div class="glossary"><Glossary html={shown.glossary_html} /></div>
	{/if}
</section>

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
		font-size: var(--entry-name-size, inherit);
		font-weight: 600;
	}
	.state,
	.btn-link {
		font-size: var(--entry-controls-size, 0.82rem);
	}
	.state,
	p {
		margin: 0;
		color: var(--text-muted);
	}
	p {
		font-size: var(--entry-message-size, 0.82rem);
	}
	.state.changed {
		color: var(--warning);
	}
	.glossary {
		font-size: 0.95rem;
		line-height: 1.55;
	}
</style>
