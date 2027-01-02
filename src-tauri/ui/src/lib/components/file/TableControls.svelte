<script lang="ts">
	import { showAutoSkipped, showPossibleKnownMatches } from '$lib/stores/knowledgeView';
	import { setShowAutoSkipped, setShowPossibleKnownMatches } from '$lib/stores/settings';
	import { get } from 'svelte/store';
	import {
		autoSkippedCount,
		tableSearch,
		posEnabled,
		posCatalog,
		freqFilter,
		jlptEnabled,
		visibleTerms,
		fileResult,
		openSettings,
		saveJlptFilters,
		saveFreqFilter
	} from '$lib/stores';
	import { JLPT_CHIPS, type JlptChip } from '$lib/table';
	import DualSlider from './DualSlider.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';

	const posTotal = $derived($posCatalog.length);
	const posOn = $derived($posCatalog.filter((p) => $posEnabled[p.key] !== false).length);

	const hasJlpt = $derived($fileResult?.terms.some((t) => t.jlpt_level) ?? false);
	const jlptChips = $derived(
		JLPT_CHIPS.filter(
			(key) => $fileResult?.terms.some((t) => (t.jlpt_level ?? 'none') === key) ?? false
		)
	);
	const jlptLabel = (key: string) => (key === 'none' ? 'Non-JLPT' : key);

	let jlptAnchor = $state<JlptChip | null>(null);
	function jlptClick(e: MouseEvent, key: JlptChip) {
		const chips = jlptChips;
		if (e.shiftKey) {
			const anchorIdx = jlptAnchor ? chips.indexOf(jlptAnchor) : -1;
			const from = anchorIdx >= 0 ? anchorIdx : chips.indexOf(key);
			const to = chips.indexOf(key);
			const [lo, hi] = from <= to ? [from, to] : [to, from];
			jlptEnabled.set(Object.fromEntries(chips.map((k, i) => [k, i >= lo && i <= hi])));
			void saveJlptFilters(get(jlptEnabled));
			return;
		}
		jlptAnchor = key;
		jlptEnabled.update((m) => {
			if (e.ctrlKey || e.metaKey) return { ...m, [key]: m[key] === false };
			const isSolo = chips.every((k) => (m[k] !== false) === (k === key));
			if (isSolo) return {};
			return Object.fromEntries(chips.map((k) => [k, k === key]));
		});
		void saveJlptFilters(get(jlptEnabled));
	}

	function persistFreq() {
		const f = get(freqFilter);
		if (f) void saveFreqFilter(f);
	}
	function setRange(min: number, max: number) {
		freqFilter.update((f) => (f ? { ...f, min, max } : f));
	}
	function commitMin(v: number) {
		freqFilter.update((f) => {
			if (!f || Number.isNaN(v)) return f;
			const min = Math.min(Math.max(v, f.lo), f.hi);
			return { ...f, min, max: Math.max(f.max, min) };
		});
		persistFreq();
	}
	function commitMax(v: number) {
		freqFilter.update((f) => {
			if (!f || Number.isNaN(v)) return f;
			const max = Math.min(Math.max(v, f.lo), f.hi);
			return { ...f, max, min: Math.min(f.min, max) };
		});
		persistFreq();
	}
	function setUnknown(on: boolean) {
		freqFilter.update((f) => (f ? { ...f, includeUnknown: on } : f));
		persistFreq();
	}
</script>

{#snippet toggle(label: string, title: string, on: boolean, set: (on: boolean) => unknown)}
	<label class="toggle-switch" {title}>
		<input
			type="checkbox"
			role="switch"
			checked={on}
			onchange={(e) => void set(e.currentTarget.checked)}
		/>
		{label}
	</label>
{/snippet}

<div class="controls">
	<label class="search-field search">
		<Icon name="search" />
		<input
			type="search"
			aria-label="Search terms or sentences"
			bind:value={$tableSearch}
			placeholder="Search terms or sentences…"
		/>
	</label>

	<button
		class="btn-secondary"
		onclick={() => openSettings('pos')}
		title="Edit part-of-speech filters"
	>
		POS ({posOn}/{posTotal})
	</button>

	<div class="switches">
		{@render toggle(
			'Show uncertain matches',
			'Include words with an uncertain Anki match in the table',
			$showPossibleKnownMatches,
			setShowPossibleKnownMatches
		)}
		{@render toggle(
			`Show auto mode skips (${$autoSkippedCount})`,
			'Include the kinds of words auto mode skips, such as grammar and names. Choose them in Settings › Scoring & Skip.',
			$showAutoSkipped,
			setShowAutoSkipped
		)}
	</div>
	<div class="filters">
		{#if hasJlpt}
			<div class="group">
				<span class="lbl">JLPT</span>
				<div class="filter-pills">
					{#each jlptChips as key (key)}
						<button
							aria-pressed={$jlptEnabled[key] !== false}
							title={`Show only ${jlptLabel(key)} — Ctrl+Click to combine, Shift+Click for a range`}
							onclick={(e) => jlptClick(e, key)}
						>
							{jlptLabel(key)}
						</button>
					{/each}
				</div>
			</div>
		{/if}

		{#if $freqFilter && $freqFilter.hi > $freqFilter.lo}
			<div class="group freq">
				<span class="lbl">Freq</span>
				<DualSlider
					lo={$freqFilter.lo}
					hi={$freqFilter.hi}
					min={$freqFilter.min}
					max={$freqFilter.max}
					onchange={setRange}
					oncommit={persistFreq}
				/>
				<input
					class="bound"
					type="number"
					min={$freqFilter.lo}
					max={$freqFilter.hi}
					value={$freqFilter.min}
					onchange={(e) => commitMin(e.currentTarget.valueAsNumber)}
					aria-label="Minimum frequency"
				/>
				<span class="dash">–</span>
				<input
					class="bound"
					type="number"
					min={$freqFilter.lo}
					max={$freqFilter.hi}
					value={$freqFilter.max}
					onchange={(e) => commitMax(e.currentTarget.valueAsNumber)}
					aria-label="Maximum frequency"
				/>
				<label class="unknown" title="Include entries without frequency data">
					<input
						type="checkbox"
						checked={$freqFilter.includeUnknown}
						onchange={(e) => setUnknown(e.currentTarget.checked)}
					/>
					Unranked
				</label>
			</div>
		{:else if $freqFilter}
			<span class="no-freq">No frequency data</span>
		{/if}
	</div>

	<span class="count">{$visibleTerms.length} / {$fileResult?.terms.length ?? 0} shown</span>
</div>

<style>
	.controls {
		display: grid;
		grid-template-columns: minmax(12rem, 1fr) auto auto auto;
		align-items: center;
		gap: 0.6rem 0.9rem;
		margin-bottom: 0.75rem;
		font-size: 0.85rem;
	}
	.search {
		min-width: 12rem;
	}
	.group {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}
	.lbl {
		color: var(--text-muted);
		text-transform: uppercase;
		font-size: 0.7rem;
		letter-spacing: 0.03em;
	}
	.bound {
		width: 5.5rem;
		padding: 0.2rem 0.35rem;
		font-variant-numeric: tabular-nums;
	}
	.dash {
		color: var(--text-muted);
	}
	.unknown {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		color: var(--text-muted);
		cursor: pointer;
	}
	.no-freq {
		color: var(--danger);
	}
	.filters {
		grid-column: 1 / -1;
		grid-row: 2;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem 1.25rem;
	}
	.switches {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.1rem;
	}
	@media (max-width: 720px) {
		.controls {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.search {
			grid-column: 1 / -1;
		}
		.filters {
			grid-row: auto;
		}
		.count {
			grid-column: 1 / -1;
		}
	}
	.count {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.toggle-switch {
		font-size: 0.8rem;
	}
	.filter-pills button {
		padding: 0.15rem 0.6rem;
		font-size: 0.8rem;
	}
</style>
