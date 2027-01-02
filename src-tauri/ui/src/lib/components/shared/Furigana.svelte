<script lang="ts">
	import { furiganaParts } from '$lib/furigana';

	let {
		surface,
		reading,
		given = false
	}: { surface: string; reading: string; given?: boolean } = $props();
	const parts = $derived(furiganaParts(surface, reading, given));
	const hasRuby = $derived(parts.some((p) => p.rt !== null));
</script>

<!-- Compact markup: no whitespace inside the ruby (it would add empty bases). -->
<span class="word"
	>{#if hasRuby}<ruby
			>{#each parts as p, i (i)}{p.text}<rt>{p.rt ?? ''}</rt>{/each}</ruby
		>{:else}{surface}{/if}</span
>

<style>
	.word {
		display: inline-block;
		vertical-align: baseline;
	}
	ruby {
		ruby-align: space-around;
	}
	rt {
		font-size: 0.5em;
		line-height: 1;
		font-weight: 400;
		color: var(--text-muted);
		user-select: none;
		-webkit-user-select: none;
	}
</style>
