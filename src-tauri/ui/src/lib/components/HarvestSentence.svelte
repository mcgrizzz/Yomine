<script lang="ts">
	import { termCoversSegment } from '$lib/highlight';
	import type { PoolFile } from '$lib/ipc';
	import { termIn, type PoolPick } from '$lib/pool';

	let { file, pick }: { file: PoolFile; pick: PoolPick } = $props();

	const parts = $derived.by(() => {
		const term = termIn(file, pick.item.key);
		const ref = term?.sentence_references[pick.occIdx];
		if (!term || !ref) return [{ text: pick.item.sentence, hit: false }];
		return file.sentences[ref[0]].segments.map((seg) => ({
			text: seg.surface,
			hit: termCoversSegment(term, ref[1], seg)
		}));
	});
</script>

<span lang="ja"
	>{#each parts as part, i (i)}{#if part.hit}<mark>{part.text}</mark
			>{:else}{part.text}{/if}{/each}</span
>

<style>
	mark {
		color: var(--term);
		background: none;
	}
</style>
