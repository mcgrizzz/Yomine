<script lang="ts">
	import { autoAvailable, autoMode, setAutoMode, settings, type AutoMode } from '$lib/stores';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	let { video = null }: { video?: string | null } = $props();

	const NEW = 'When asbplayer opens a new video';
	const amount = $derived.by(() => {
		const prefs = $settings?.auto_mine;
		if (prefs?.stop !== 'min_score') return `up to ${prefs?.limit ?? 10} cards`;
		return `every term scoring at least ${prefs.min_score}`;
	});
	const options = $derived<{ value: AutoMode; label: string; title: string }[]>([
		{ value: 'off', label: 'Off', title: `${NEW}, nothing is picked or mined.` },
		{
			value: 'review',
			label: 'Review',
			title: `${NEW}, select ${amount} and show them for you to check before mining.`
		},
		{
			value: 'mine',
			label: 'Mine',
			title: `${NEW}, mine ${amount} after a short countdown, without asking. Turns back into Review when Yomine restarts.`
		}
	]);
	const usable = $derived($autoAvailable || $autoMode !== 'off');
</script>

<span class="auto" title={usable ? undefined : 'Auto mode needs Anki and Yomitan to be connected'}>
	<span class="name">Auto mode</span>
	<Segmented
		label="Auto mode"
		value={$autoMode}
		{options}
		disabled={!usable}
		onchange={(mode) => void setAutoMode(mode, video)}
	/>
</span>

<style>
	.auto {
		display: inline-flex;
		flex-shrink: 0;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.875rem;
	}
	.name {
		white-space: nowrap;
		color: var(--quiet);
	}
</style>
