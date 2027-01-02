<script lang="ts">
	import type { RecentFileEntry } from '$lib/ipc';
	import { baseName } from '$lib/paths';
	import { mediaSuggestions } from '$lib/stores';
	import MediaMatchChip from '$lib/components/shared/MediaMatchChip.svelte';

	let { entry }: { entry: RecentFileEntry } = $props();

	const fingerprint = $derived(entry.fingerprint);
	const guess = $derived(fingerprint ? $mediaSuggestions[fingerprint] : undefined);
</script>

{#if fingerprint}
	<MediaMatchChip
		{fingerprint}
		match={guess ? { ...guess, fingerprint, matched_by: 'suggested' } : null}
		fileTitle={entry.title || baseName(entry.file_path)}
		right
	/>
{/if}
