<script lang="ts">
	import { frequencyPoints, POS_ALIASES, type ScoreParts } from '$lib/autopick';
	import type { Term } from '$lib/ipc';
	import { posCatalog } from '$lib/stores';
	import { harmonic } from '$lib/table';

	let { term, score, horizon }: { term: Term; score: ScoreParts; horizon: number } = $props();

	const pos = $derived(
		$posCatalog.find((p) => p.key === (POS_ALIASES[term.part_of_speech] ?? term.part_of_speech))
			?.display_name ?? term.part_of_speech
	);
	const total = $derived(Math.floor(score.frequency + score.wordType + score.jlpt));
	const signed = (n: number) => (n < 0 ? `−${Math.abs(Math.round(n))}` : `+${Math.round(n)}`);

	function frequencyNote(rank: number, points: number): string {
		const top = `the top ${horizon.toLocaleString()}`;
		return rank <= horizon
			? `#${rank.toLocaleString()} in the frequency lists, within ${top} your cards already cover, so it gets the full amount.`
			: `#${rank.toLocaleString()} in the frequency lists, past ${top} your cards cover. Rarer words get less, here ${Math.round(points)} of ${Math.round(frequencyPoints(1, horizon))}.`;
	}
</script>

<dl>
	<div>
		<dt>{signed(score.frequency)}</dt>
		<dd><strong>Frequency.</strong> {frequencyNote(harmonic(term), score.frequency)}</dd>
	</div>
	<div>
		<dt>{signed(score.wordType)}</dt>
		<dd>
			<strong>Word type.</strong> It's a {pos.toLowerCase()}, which your settings give {signed(
				score.wordType
			)}.
		</dd>
	</div>
	<div>
		<dt>{signed(score.jlpt)}</dt>
		<dd>
			<strong>JLPT.</strong>
			{term.jlpt_level
				? `It's on the ${term.jlpt_level} list, which your settings give ${signed(score.jlpt)}.`
				: "It isn't on any JLPT list, so this adds nothing."}
		</dd>
	</div>
	<div class="sum">
		<dt>{total}</dt>
		<dd><strong>Score</strong></dd>
	</div>
</dl>
<p>Word type and JLPT points are set in Settings › Scoring &amp; Skip.</p>

<style>
	dl {
		display: grid;
		gap: 0.45rem;
		margin: 0;
	}
	dl div {
		display: grid;
		grid-template-columns: 2.5rem minmax(0, 1fr);
		gap: 0.6rem;
		align-items: baseline;
	}
	dt {
		text-align: right;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	dd {
		margin: 0;
		font-size: 0.85rem;
		line-height: 1.45;
		color: var(--text-muted);
	}
	strong {
		color: var(--text);
		font-weight: 600;
	}
	.sum {
		padding-top: 0.4rem;
		border-top: 1px solid var(--border);
	}
	.sum dt {
		color: var(--accent-text);
	}
	p {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
</style>
