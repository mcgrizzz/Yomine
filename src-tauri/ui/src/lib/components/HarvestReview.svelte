<script module lang="ts">
	type Sort = 'score' | 'chronological' | 'show' | 'occurrences';
	let sort = $state<Sort>('score');
	let focusedKey = $state<string | null>(null);
</script>

<script lang="ts">
	import { tick } from 'svelte';
	import { DEFAULT_HORIZON, MISSED, POS_ALIASES, scoreParts, type ScoreParts } from '$lib/autopick';
	import { hasOpenLayer } from '$lib/dismiss';
	import type { PoolFile, Term } from '$lib/ipc';
	import { prefetchLineFrames } from '$lib/lineMedia';
	import { plural } from '$lib/plural';
	import { termIn, type PoolNext, type PoolPick } from '$lib/pool';
	import {
		addPick,
		ankiStatus,
		choosePickEntry,
		choosePickSentence,
		harvestFilter,
		harvestRules,
		knowledge,
		mineHarvest,
		normalizeSentence,
		pickSentences,
		playerBusy,
		poolCheckProgress,
		poolChecking,
		poolChoices,
		poolChosen,
		poolEntries,
		poolMinesNext,
		poolPicking,
		poolPicks,
		posCatalog,
		poolRemainder,
		poolUnread,
		settings,
		tickPicks,
		yomitanReachable
	} from '$lib/stores';
	import { harmonic } from '$lib/table';
	import Furigana from './Furigana.svelte';
	import HarvestDefinition from './HarvestDefinition.svelte';
	import HarvestFailures from './HarvestFailures.svelte';
	import HarvestSentence from './HarvestSentence.svelte';
	import Icon from './Icon.svelte';
	import LinePreview from './LinePreview.svelte';
	import Popover from './Popover.svelte';
	import ScoreBreakdown from './ScoreBreakdown.svelte';

	interface Row {
		key: string;
		pick: PoolPick;
		file: PoolFile;
		term: Term;
		show: string;
		episode: string;
		score: ScoreParts | null;
		points: number;
		occurrences: number;
	}

	const prefs = $derived($settings?.auto_mine);
	const horizon = $derived($knowledge?.horizon ?? DEFAULT_HORIZON);
	const videos = $derived(new Map($poolEntries.map((e) => [e.video.path, e])));
	const files = $derived($poolPicks?.files ?? []);

	function scoreOf(term: Term): ScoreParts | null {
		const rank = harmonic(term);
		if (!prefs || rank === Infinity) return null;
		return scoreParts(rank, term.part_of_speech, term.jlpt_level, horizon, prefs);
	}
	const total = (s: ScoreParts | null) =>
		s ? Math.floor(s.frequency + s.wordType + s.jlpt) : -Infinity;

	function rowOf(pick: PoolPick): Row {
		const file = files[pick.file];
		const term = termIn(file, pick.item.key)!;
		const video = videos.get(file.path);
		const score = scoreOf(term);
		return {
			key: pick.item.key,
			pick,
			file,
			term,
			show: video?.video.showTitle ?? file.title,
			episode: video?.video.label ?? file.title,
			score,
			points: total(score),
			occurrences: $poolPicks?.counts.get(pick.item.key) ?? term.sentence_references.length
		};
	}

	const start = (r: Row) => r.pick.item.timestamp?.start_secs ?? Infinity;
	const inOrder = (a: Row, b: Row) => a.pick.file - b.pick.file || start(a) - start(b);
	const SORTS: Record<Sort, { label: string; by: (a: Row, b: Row) => number }> = {
		score: { label: 'Score', by: (a, b) => b.points - a.points },
		chronological: { label: 'Chronological', by: inOrder },
		show: { label: 'Show', by: (a, b) => a.show.localeCompare(b.show) || b.points - a.points },
		occurrences: { label: 'Occurrences', by: (a, b) => b.occurrences - a.occurrences }
	};

	let untickedOnly = $state(false);
	const rows = $derived(($poolPicks?.picks ?? []).map(rowOf).sort(SORTS[sort].by));
	const isTicked = (key: string) => !$poolChoices.unticked.has(key);
	const inStrip = $derived(
		$harvestFilter ? rows.filter((r) => $harvestFilter.paths.has(r.file.path)) : rows
	);
	const unticked = $derived(inStrip.filter((r) => !isTicked(r.key)));
	const shown = $derived(untickedOnly ? unticked : inStrip);

	let lastAt = 0;
	const focused = $derived.by(() => {
		const at = shown.findIndex((r) => r.key === focusedKey);
		if (at >= 0) lastAt = at;
		return shown[at >= 0 ? at : Math.min(lastAt, shown.length - 1)] ?? null;
	});

	const shows = $derived(
		new Set($poolChosen.map((p) => videos.get(files[p.file].path)?.video.show)).size
	);

	const sentences = $derived.by(() => {
		if (!focused) return { all: [], at: 0 };
		const all = pickSentences(focused.key);
		const text = normalizeSentence(focused.pick.item.sentence);
		return { all, at: all.findIndex((p) => normalizeSentence(p.item.sentence) === text) };
	});
	const step = (by: number) =>
		focused && choosePickSentence(focused.key, sentences.all[sentences.at + by]);

	const sharing = $derived.by(() => {
		if (!focused) return [];
		const sentence = normalizeSentence(focused.pick.item.sentence);
		return $poolChosen
			.filter((p) => p.item.key !== focused.key && normalizeSentence(p.item.sentence) === sentence)
			.map((p) => p.item.lemma);
	});

	const max = $derived($harvestRules?.max ?? null);
	const uncarded = $derived.by(() => {
		if ($harvestRules?.mode !== 'per_video' || !max || rows.length < max) return 0;
		const carded = new Set(rows.map((r) => r.pick.file));
		return files.filter((_, f) => f > Math.max(...carded)).length;
	});

	const posLabel = (pos: string) =>
		$posCatalog.find((p) => p.key === (POS_ALIASES[pos] ?? pos))?.display_name ?? pos;

	let list = $state<HTMLElement | null>(null);
	let pane = $state<HTMLElement | null>(null);

	async function focusRow(key: string) {
		focusedKey = key;
		await tick();
		const el = list?.querySelector<HTMLElement>(`[data-row="${CSS.escape(key)}"]`);
		el?.focus();
		el?.scrollIntoView({ block: 'nearest' });
	}

	const USES_ARROWS = 'input:not([type="checkbox"], [type="button"]), textarea, select';

	function onkeydown(e: KeyboardEvent) {
		if (!focused || e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || hasOpenLayer())
			return;
		const target = e.target as HTMLElement;
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			if (target.matches(USES_ARROWS) || target.isContentEditable) return;
			e.preventDefault();
			const at = shown.indexOf(focused) + (e.key === 'ArrowDown' ? 1 : -1);
			void focusRow((shown[at] ?? focused).key);
		} else if (e.key === ' ' && target.tagName !== 'INPUT') {
			if (target !== document.body && !target.closest('[data-rows]')) return;
			e.preventDefault();
			void toggleFocused();
		}
	}

	async function toggleFocused() {
		if (!focused) return;
		tickPicks([focused.key], !isTicked(focused.key));
		await tick();
		if (focused) void focusRow(focused.key);
	}

	const shownKey = $derived(focused?.key);
	$effect(() => {
		void shownKey;
		if (pane) pane.scrollTop = 0;
	});

	const PREFETCHED = 3;
	const upcoming = $derived.by(() => {
		const at = shown.findIndex((r) => r.key === shownKey);
		const rows = at < 0 ? [] : shown.slice(at, at + 1 + PREFETCHED);
		return JSON.stringify(rows.map((r) => ({ video: r.file.path, cue: r.pick.item.timestamp })));
	});
	$effect(() => {
		const lines = JSON.parse(upcoming);
		const wait = setTimeout(() => void prefetchLineFrames(lines), 300);
		return () => clearTimeout(wait);
	});

	async function add(next: PoolNext) {
		addPick(next);
		untickedOnly = false;
		await tick();
		if (shown.some((r) => r.key === next.pick.item.key)) void focusRow(next.pick.item.key);
	}

	const blocked = $derived(
		$poolPicking || $poolChecking
			? 'Checking the picks in Yomitan…'
			: $playerBusy
				? 'Wait for the cards being mined to finish.'
				: !$ankiStatus.connected
					? "Anki isn't connected."
					: !$yomitanReachable
						? "Yomitan isn't connected."
						: null
	);
</script>

<svelte:window {onkeydown} />

{#if $poolMinesNext}
	<div class="callout">
		<span>Mining starts by itself once the picks are checked in Yomitan.</span>
		<button class="btn-secondary btn-sm" onclick={() => poolMinesNext.set(false)}
			>Review them first</button
		>
	</div>
{/if}
{#if $poolRemainder}
	<p class="callout">These are the picks the stopped run never started.</p>
{/if}
<HarvestFailures />
{#if uncarded > 0}
	<p class="callout">
		The cap of {max} was used up before the last {plural(uncarded, 'video')}, so {uncarded === 1
			? 'it has'
			: 'they have'} no cards.
	</p>
{/if}

<div class="split">
	<div class="left">
		<div class="tools">
			<div class="filter-pills" role="group" aria-label="Show">
				<button aria-pressed={!untickedOnly} onclick={() => (untickedOnly = false)}
					>All ({inStrip.length})</button
				>
				<button aria-pressed={untickedOnly} onclick={() => (untickedOnly = true)}
					>Unticked ({unticked.length})</button
				>
			</div>
			<Popover label="Sort: {SORTS[sort].label}" kind="btn-ghost btn-sm" menu>
				{#snippet children(close)}
					{#each Object.entries(SORTS) as [value, { label }] (value)}
						<button
							class="pop-item"
							aria-pressed={sort === value}
							onclick={() => ((sort = value as Sort), close())}
							><span class="pop-mark"
								>{#if sort === value}<Icon name="check" size={14} />{/if}</span
							>{label}</button
						>
					{/each}
				{/snippet}
			</Popover>
		</div>
		{#if $harvestFilter}
			<div class="filtered">
				<span
					>{$harvestFilter.label}:
					<strong>{shown.length} shown · {$poolChosen.length} will mine</strong></span
				>
				<button
					class="btn-ghost btn-sm"
					disabled={!shown.some((r) => isTicked(r.key))}
					onclick={() =>
						tickPicks(
							shown.map((r) => r.key),
							false
						)}>Untick shown</button
				>
				<button class="btn-ghost btn-sm" onclick={() => harvestFilter.set(null)}>Show all</button>
			</div>
		{/if}

		<div class="list" bind:this={list}>
			<ul data-rows>
				{#each shown as row (row.key)}
					<li class:focused={focused?.key === row.key} class:off={!isTicked(row.key)}>
						<input
							type="checkbox"
							tabindex="-1"
							checked={isTicked(row.key)}
							aria-label="Mine {row.pick.item.lemma}"
							onchange={(e) => tickPicks([row.key], e.currentTarget.checked)}
						/>
						<button
							class="main"
							data-row={row.key}
							tabindex={focused?.key === row.key ? 0 : -1}
							aria-current={focused?.key === row.key}
							onclick={() => (focusedKey = row.key)}
						>
							<span class="term" lang="ja"
								><Furigana surface={row.term.lemma_form} reading={row.term.lemma_reading} /></span
							>
							<span class="sentence truncate"
								><HarvestSentence file={row.file} pick={row.pick} /></span
							>
							<span class="episode truncate" title={row.file.title}>{row.episode}</span>
							<span class="points" title="Score">{row.score ? row.points : ''}</span>
						</button>
					</li>
				{:else}
					<li class="none">
						{#if rows.length === 0}
							{$poolPicking
								? 'Picking…'
								: files.length === 0
									? 'Nothing to mine: no video was read.'
									: `Nothing to mine${$poolUnread.length > 0 ? ' in the videos that were read' : ''}: every word is known, left out, unranked or past a limit.`}
						{:else if untickedOnly}
							Every card shown is ticked.
						{:else}
							No picks from {$harvestFilter?.label}.
						{/if}
					</li>
				{/each}
			</ul>
			{#if $poolPicks && $poolPicks.next.length > 0}
				<details class="next">
					<summary>Next in line ({$poolPicks.next.length})</summary>
					<p>Ranked just below the picks. An added word is mined too, past any cap.</p>
					<ul>
						{#each $poolPicks.next as next (next.pick.item.key)}
							{@const row = rowOf(next.pick)}
							<li>
								<span class="term" lang="ja"
									><Furigana surface={row.term.lemma_form} reading={row.term.lemma_reading} /></span
								>
								<span class="why">{MISSED[next.reason]}</span>
								<span class="points">{row.score ? row.points : ''}</span>
								<button class="btn-ghost btn-sm" onclick={() => void add(next)}
									>{next.reason === 'limit' || next.reason === 'video_limit'
										? 'Add above limit'
										: 'Add'}</button
								>
							</li>
						{/each}
					</ul>
				</details>
			{/if}
		</div>
	</div>

	<aside bind:this={pane} aria-label="Selected word">
		{#if focused}
			{@const row = focused}
			<header>
				<span class="big" lang="ja"
					><Furigana surface={row.term.lemma_form} reading={row.term.lemma_reading} /></span
				>
				<label class="mine">
					<input
						type="checkbox"
						checked={isTicked(row.key)}
						onchange={(e) => tickPicks([row.key], e.currentTarget.checked)}
					/>
					Mine this
				</label>
			</header>
			<p class="facts">
				{[
					posLabel(row.term.part_of_speech),
					row.term.jlpt_level,
					harmonic(row.term) !== Infinity && `rank #${harmonic(row.term).toLocaleString()}`,
					`${plural(row.occurrences, 'sentence')} in these videos`
				]
					.filter(Boolean)
					.join(' · ')}
			</p>
			<div class="context">
				<LinePreview video={row.file.path} cue={row.pick.item.timestamp} />
				<p class="full"><HarvestSentence file={row.file} pick={row.pick} /></p>
				<div class="where">
					<span title={row.file.title}>{row.show} · {row.episode}</span>
					{#if row.pick.item.timestamp}<span>{row.pick.item.timestamp.start_label}</span>{/if}
					{#if sentences.all.length > 1}
						<span class="stepper">
							<button
								class="btn-icon btn-sm"
								aria-label="Previous sentence"
								disabled={sentences.at <= 0}
								onclick={() => step(-1)}><Icon name="left" size={14} /></button
							>
							<span title="Sentences with this word, across every video picked from"
								>Sentence {sentences.at + 1} of {sentences.all.length}</span
							>
							<button
								class="btn-icon btn-sm"
								aria-label="Next sentence"
								disabled={sentences.at === sentences.all.length - 1}
								onclick={() => step(1)}><Icon name="right" size={14} /></button
							>
						</span>
					{/if}
				</div>
				{#if sharing.length > 0}
					<p class="sharing">Also the sentence for {sharing.join(', ')}.</p>
				{/if}
			</div>
			{#if row.score}
				<details class="score">
					<summary>Why score {row.points}</summary>
					<div><ScoreBreakdown term={row.term} score={row.score} {horizon} /></div>
				</details>
			{/if}
			<HarvestDefinition
				id={row.key}
				lemma={row.pick.item.lemma}
				lexeme={row.term.lexeme ?? null}
				entryIndex={row.pick.entryIndex ?? null}
				onpick={(index) => choosePickEntry(row.key, index)}
			/>
		{:else}
			<p class="facts">Nothing is selected.</p>
		{/if}
	</aside>
</div>

<footer>
	<span class="hint"><kbd>↑</kbd> <kbd>↓</kbd> move · <kbd>Space</kbd> tick or untick</span>
	<span class="hint">Filters only change what you see.</span>
	<span class="spacer"></span>
	{#if $poolCheckProgress}<span class="hint" role="status"
			>Checking in Yomitan: {$poolCheckProgress.done} of {$poolCheckProgress.total}</span
		>{/if}
	{#if blocked && !$poolCheckProgress && $poolChosen.length > 0}<span class="hint">{blocked}</span
		>{/if}
	<button
		class="btn-primary"
		disabled={$poolChosen.length === 0 || blocked !== null || $poolMinesNext}
		onclick={() => void mineHarvest()}
		>{$poolChosen.length === 0
			? 'Nothing to mine'
			: shows > 1
				? `Mine ${$poolChosen.length} across ${shows} shows`
				: `Mine ${plural($poolChosen.length, 'card')}`}</button
	>
</footer>

<style>
	ul,
	p {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.callout {
		justify-content: space-between;
		background: color-mix(in srgb, var(--warning) 12%, transparent);
	}
	.split {
		display: grid;
		grid-template-columns: minmax(0, 46fr) minmax(0, 54fr);
		grid-template-rows: minmax(0, 1fr);
		flex: 1;
		min-height: 0;
		background: color-mix(in srgb, var(--bg-panel) 60%, transparent);
		border-radius: 12px;
		overflow: hidden;
	}
	.left {
		display: flex;
		flex-direction: column;
		min-height: 0;
		border-right: 1px solid var(--hairline);
	}
	.tools,
	.filtered {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.75rem;
		padding: 0.4rem 0.75rem;
		font-size: 0.82rem;
		border-bottom: 1px solid var(--hairline);
	}
	.filtered {
		background: color-mix(in srgb, var(--accent) 8%, transparent);
	}
	.filtered span {
		margin-right: auto;
	}
	.filter-pills {
		margin-right: auto;
	}
	.filter-pills button {
		padding: 0.15rem 0.7rem;
		font-size: 0.82rem;
	}
	.list,
	aside {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
	}
	.list > ul > li {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-items: center;
		gap: 0.6rem;
		padding-left: 0.75rem;
	}
	.list > ul > li.none {
		display: block;
		padding: 2rem 1rem;
		text-align: center;
		color: var(--text-muted);
	}
	li:not(.none):hover {
		background: color-mix(in srgb, var(--bg-hover) 45%, transparent);
	}
	.list > ul > li.focused {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
	}
	li:has(.main:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.off .main {
		opacity: 0.5;
	}
	.main {
		display: grid;
		grid-template-columns: minmax(5rem, auto) minmax(0, 1fr) minmax(0, auto) 2.2rem;
		align-items: baseline;
		gap: 0.7rem;
		padding: 0.4rem 0.75rem 0.4rem 0;
		text-align: left;
		background: none;
		border: none;
		border-radius: 0;
	}
	li .main:hover,
	li .main:focus-visible {
		background: none;
		outline: none;
	}
	.term {
		font-size: 1.05rem;
		color: var(--term);
	}
	.sentence {
		font-size: 0.88rem;
	}
	.episode {
		max-width: 8rem;
		font-size: 0.75rem;
		color: var(--text-muted);
	}
	.points {
		font-size: 0.82rem;
		font-weight: 600;
		text-align: right;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.next {
		padding: 0.75rem;
		font-size: 0.85rem;
	}
	.next summary,
	.score summary {
		width: fit-content;
		cursor: pointer;
	}
	.next p {
		margin: 0.3rem 0;
		color: var(--text-muted);
	}
	.next li {
		display: grid;
		grid-template-columns: minmax(5rem, auto) minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 0.7rem;
		padding: 0.25rem 0;
	}
	.why {
		color: var(--text-muted);
	}
	aside {
		display: flex;
		flex-direction: column;
		gap: 0.8rem;
		padding: 1rem 1.25rem 1.5rem;
	}
	header {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 1rem;
	}
	.big {
		font-size: 1.9rem;
		line-height: 1.2;
		color: var(--term);
	}
	.mine {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		white-space: nowrap;
		cursor: pointer;
	}
	.facts,
	.where {
		font-size: 0.85rem;
		color: var(--text-muted);
	}
	.context {
		display: grid;
		gap: 0.35rem;
	}
	.full {
		font-size: 1.1rem;
		line-height: 1.7;
	}
	.where {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 1rem;
		font-variant-numeric: tabular-nums;
	}
	.stepper {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}
	.sharing {
		font-size: 0.82rem;
		color: var(--warning);
	}
	.score {
		font-size: 0.85rem;
	}
	.score div {
		display: grid;
		gap: 0.5rem;
		margin-top: 0.5rem;
		padding: 0.7rem 0.85rem;
		background: color-mix(in srgb, var(--bg-raised) 60%, transparent);
		border-radius: var(--radius-soft);
	}
	footer {
		display: flex;
		flex-shrink: 0;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 1.25rem;
	}
	kbd {
		padding: 0 0.3rem;
		font: inherit;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.spacer {
		flex: 1;
	}
	@media (max-width: 52rem) {
		.split {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
		}
		.left {
			border-right: none;
			border-bottom: 1px solid var(--hairline);
		}
	}
</style>
