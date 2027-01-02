<script lang="ts">
	import type { Snippet } from 'svelte';
	import { libraryLayout, libraryTileSize } from '$lib/stores';

	let { children }: { children: Snippet } = $props();
</script>

<ul class={[$libraryLayout, $libraryTileSize]}>{@render children()}</ul>

<style>
	ul {
		display: grid;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	ul > :global(li) {
		min-width: 0;
	}
	.grid {
		grid-template-columns: repeat(auto-fill, minmax(min(var(--tile), 100%), 1fr));
		gap: 1rem;
	}
	.grid.small {
		--tile: 7rem;
		gap: 0.75rem;
	}
	.medium {
		--tile: 10rem;
	}
	.large {
		--tile: 15rem;
	}
	.list {
		gap: 2px;
	}
</style>
