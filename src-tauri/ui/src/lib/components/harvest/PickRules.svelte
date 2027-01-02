<script lang="ts">
	import { scoringLimit, singleCap, withSingleCap, type HarvestRules } from '$lib/harvest';
	import { jlptEnabled, openSettings, settings } from '$lib/stores';
	import CapInput from './CapInput.svelte';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	let {
		rules,
		videos,
		onchange
	}: {
		rules: HarvestRules;
		videos: number;
		onchange: (rules: HarvestRules) => void;
	} = $props();

	const id = $props.id();
	let lastSkip = $state(1);
	$effect.pre(() => {
		if (rules.skip !== null) lastSkip = rules.skip;
	});

	function setSkip(input: HTMLInputElement) {
		const n = Math.round(input.valueAsNumber);
		if (n >= 1) onchange({ ...rules, skip: n });
		else input.value = String(rules.skip ?? lastSkip);
	}

	const perVideo = $derived(($settings && scoringLimit($settings.auto_mine)) ?? 10);
	const hiddenLevels = $derived(
		Object.entries($jlptEnabled).flatMap(([level, on]) => (on ? [] : [level]))
	);
</script>

<div class="rules">
	<fieldset>
		<legend>Videos you've already mined</legend>
		<label>
			<input
				type="radio"
				name="{id}-mined"
				checked={rules.skip !== null}
				onchange={() => onchange({ ...rules, skip: lastSkip })}
			/>
			Skip previously mined videos
		</label>
		<span class="threshold" class:off={rules.skip === null}>
			with
			<input
				type="number"
				min="1"
				aria-label="Cards in Anki that leave a video out"
				disabled={rules.skip === null}
				value={rules.skip ?? lastSkip}
				onchange={(e) => setSkip(e.currentTarget)}
			/>
			or more cards in Anki
		</span>
		<label>
			<input
				type="radio"
				name="{id}-mined"
				checked={rules.skip === null}
				onchange={() => onchange({ ...rules, skip: null })}
			/>
			Include previously mined videos
		</label>
	</fieldset>
	{#if videos > 1}
		<span class="name">Pick the best from</span>
		<Segmented
			label="Pick the best from"
			value={rules.mode}
			options={[
				{
					value: 'pool',
					label: 'All videos together',
					title: 'The best words of all the videos together'
				},
				{ value: 'per_video', label: 'Each video', title: "Each video's own best words" }
			]}
			onchange={(mode) => onchange({ ...rules, mode })}
		/>
		<span class="name">Most cards in total</span>
		<CapInput
			label="Most cards in total"
			value={rules.max}
			fallback={30}
			onchange={(max) => onchange({ ...rules, max })}
		/>
		<span class="name">Most per video</span>
		<CapInput
			label="Most per video"
			value={rules.perVideo}
			fallback={perVideo}
			onchange={(cap) => onchange({ ...rules, perVideo: cap })}
		/>
	{:else}
		<span class="name">Most cards</span>
		<CapInput
			label="Most cards"
			value={singleCap(rules)}
			fallback={perVideo}
			onchange={(cap) => onchange(withSingleCap(rules, cap))}
		/>
	{/if}
	{#if hiddenLevels.length > 0}
		<p>
			Your JLPT filter leaves out {hiddenLevels
				.map((l) => (l === 'none' ? 'words with no level' : l))
				.join(', ')}.
		</p>
	{/if}
	<button class="btn-link" onclick={() => openSettings('scoring')}
		>Settings › Scoring & Skip…</button
	>
</div>

<style>
	.rules {
		display: grid;
		grid-template-columns: auto auto;
		align-items: center;
		justify-items: start;
		gap: 0.6rem 1rem;
		font-size: 0.85rem;
		white-space: normal;
	}
	.name {
		color: var(--text-muted);
	}
	fieldset {
		display: grid;
		gap: 0.3rem;
		width: 100%;
		margin: 0;
		padding: 0 0 0.8rem;
		border: none;
		border-bottom: 1px solid var(--border);
	}
	legend {
		padding: 0 0 0.35rem;
		font-weight: 600;
	}
	fieldset label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		width: fit-content;
		font-size: 0.95rem;
		cursor: pointer;
	}
	input[type='radio'] {
		margin: 0;
	}
	.threshold {
		padding-left: 1.5rem;
		color: var(--text-muted);
	}
	.threshold.off {
		opacity: 0.5;
	}
	.threshold input {
		width: 4rem;
		margin: 0 0.2rem;
		padding: 0.1rem 0.4rem;
	}
	fieldset,
	p,
	.btn-link {
		grid-column: 1 / -1;
	}
	p {
		max-width: 22rem;
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
</style>
