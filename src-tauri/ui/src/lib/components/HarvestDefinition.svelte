<script lang="ts">
	import { cachedEntries, fetchEntries } from '$lib/definitions';
	import type { DefinitionEntry } from '$lib/ipc';
	import { defaultEntry, settings } from '$lib/stores';
	import DefinitionPopover from './DefinitionPopover.svelte';
	import EntryDefinition from './EntryDefinition.svelte';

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
	const changed = $derived(
		usual === undefined ? undefined : entryIndex !== null && entryIndex !== usual
	);
</script>

<EntryDefinition
	{lemma}
	{entries}
	{shown}
	{changed}
	changeLabel="Change entry ({entries?.length})"
	onchange={onpick && ((anchor) => (picker = anchor))}
	onretry={() => attempt++}
/>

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
