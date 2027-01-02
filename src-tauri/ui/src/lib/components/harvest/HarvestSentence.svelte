<script lang="ts">
	import { termParts } from '$lib/highlight';
	import type { PoolFile } from '$lib/ipc';
	import { termIn, type PoolPick } from '$lib/pool';
	import HighlightedText from '$lib/components/shared/HighlightedText.svelte';

	let { file, pick }: { file: PoolFile; pick: PoolPick } = $props();

	const parts = $derived.by(() => {
		const term = termIn(file, pick.item.key);
		const ref = term?.sentence_references[pick.occIdx];
		if (!term || !ref) return [{ text: pick.item.sentence, hit: false }];
		return termParts(term, { sentence: file.sentences[ref[0]], start: ref[1] });
	});
</script>

<span lang="ja"><HighlightedText {parts} /></span>
