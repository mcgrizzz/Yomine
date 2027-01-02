<script lang="ts">
	import type { TextPart } from '$lib/highlight';

	let { parts }: { parts: TextPart[] } = $props();
</script>

{#each parts as part, i (i)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}

<style>
	mark {
		color: var(--term);
		background: none;
	}
</style>
