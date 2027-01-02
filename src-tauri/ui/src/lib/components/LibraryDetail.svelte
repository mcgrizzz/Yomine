<script lang="ts">
	import {
		describeMined,
		firstUnmined,
		groupSuggestions,
		harvestable,
		isPending,
		lacksSubtitles,
		rowsBetween,
		rowsOf,
		type LibraryItem,
		type LibraryRow
	} from '$lib/library';
	import { baseName } from '$lib/paths';
	import { plural } from '$lib/plural';
	import { knownEpisodes } from '$lib/shows';
	import {
		confirming,
		confirmSuggestions,
		groups,
		libraryFinding,
		libraryListing,
		loadAndStore,
		matchingResult,
		mediaSuggestions,
		openedGroup,
		openedItem,
		pickedVideos,
		pickVideos,
		posterOf,
		titleLanguage
	} from '$lib/stores';
	import ArtworkPicker from './ArtworkPicker.svelte';
	import GroupMenu from './GroupMenu.svelte';
	import Icon from './Icon.svelte';
	import MediaMatchChip from './MediaMatchChip.svelte';
	import Tick from './Tick.svelte';

	let { item }: { item: LibraryItem } = $props();

	const rows = $derived(rowsOf(item));
	const first = $derived(firstUnmined(item));
	const pending = $derived(isPending(item, $libraryListing, $libraryFinding));
	const unmined = $derived(
		harvestable(rows).filter((v) => v.cards === 0 && !$pickedVideos.has(v.path))
	);
	const guessed = $derived(
		groupSuggestions(
			rows.flatMap((r) => r.unmatched ?? []),
			$mediaSuggestions
		).suggested
	);
	const guesses = $derived(guessed.reduce((n, s) => n + s.files.length, 0));
	const from = $derived($groups.find((g) => g.id === $openedGroup)?.name);
	const facts = $derived([item.secondary, describeMined(item)].filter(Boolean));

	function noteOf(row: LibraryRow): { text: string; tip: string; tone?: string } | null {
		if (lacksSubtitles(row))
			return {
				text: 'No JP subs',
				tip: 'It has no Japanese subtitles to read or harvest',
				tone: 'var(--warning)'
			};
		if (row.video?.subtitles === 'inside')
			return { text: 'Embedded', tip: 'Its subtitles are inside the video, which reads slower' };
		if (row.video) return null;
		if (row.open?.mode === 'asbplayer')
			return {
				text: 'Browser',
				tip: 'You watched it in the browser, so there is no file to harvest'
			};
		return row.open
			? { text: 'Subtitles only', tip: 'Its video is not on this computer' }
			: { text: 'Missing', tip: 'Its file is not on this computer' };
	}

	const count = (videos: { path: string }[]) =>
		videos.filter((v) => $pickedVideos.has(v.path)).length;
	const open = ({ open }: LibraryRow) => open && void loadAndStore(open.path, open.mode);

	const episode = (n: number) => `E${String(n).padStart(2, '0')}`;

	const isPicked = (row: LibraryRow) => !!row.video && $pickedVideos.has(row.video.path);

	let lastTicked: string | null = null;
	function tickRow(row: LibraryRow, on: boolean, shift: boolean) {
		const range = shift && lastTicked ? rowsBetween(rows, lastTicked, row.key) : [];
		pickVideos(harvestable(range.length > 0 ? range : [row]), on);
		lastTicked = row.key;
	}

	function onrowclick(e: MouseEvent, row: LibraryRow) {
		if ((e.target as HTMLElement).closest('button, input, .pop-surface')) return;
		tickRow(row, !isPicked(row), e.shiftKey);
	}

	const workId = $derived(item.work && JSON.stringify(item.work));
	let art = $state<string | null>(null);
	let wide = $state(false);
	let choosing = $state(false);
	$effect(() => {
		art = null;
		choosing = false;
		if (!workId) return;
		let current = true;
		void posterOf(JSON.parse(workId)).then((image) => current && (art = image));
		return () => (current = false);
	});

	let names = $state<Record<string, string>>({});
	const seasonsKey = $derived(
		item.work?.kind === 'tv'
			? JSON.stringify([item.work.tmdb_id, item.sections.flatMap((s) => s.season ?? [])])
			: null
	);
	$effect(() => {
		names = {};
		if (!seasonsKey) return;
		const [show, seasons] = JSON.parse(seasonsKey) as [number, number[]];
		let current = true;
		for (const season of seasons)
			void knownEpisodes(show, season).then((episodes) => {
				if (!current) return;
				for (const e of episodes ?? []) if (e.name) names[`${season}:${e.number}`] = e.name;
			});
		return () => (current = false);
	});
	const describe = (row: LibraryRow) =>
		row.name ?? (row.number === null ? null : names[`${row.season}:${row.number}`]) ?? null;
</script>

<header>
	<div class="banner" class:pictured={art}>
		{#if art}
			<img class="behind" class:wide src={art} alt="" />
			<img
				class="beside"
				class:wide
				src={art}
				alt=""
				onload={(e) => {
					const { naturalWidth, naturalHeight } = e.currentTarget as HTMLImageElement;
					wide = naturalWidth > naturalHeight;
				}}
			/>
		{/if}
		<div class="about">
			<div class="detail-top">
				<div class="detail-names">
					{#if from}
						<button
							class="btn-ghost btn-sm back"
							title="Back to {from}"
							onclick={() => openedItem.set(null)}
							><Icon name="left" size={14} /><span class="truncate">{from}</span></button
						>
					{/if}
					<h1 class="truncate" lang={$titleLanguage} title={item.title}>{item.title}</h1>
					<p class="detail-facts truncate" title={item.secondary}>{facts.join(' · ')}</p>
				</div>
				<span class="detail-actions">
					<GroupMenu keys={[item.key]} what={item.title} />
					{#if item.work}
						<button class="btn-ghost btn-sm" onclick={() => (choosing = true)}
							><Icon name="image" />Change artwork</button
						>
						<MediaMatchChip fileTitle={item.title} work={item.work} />
					{/if}
				</span>
			</div>
			<div class="detail-line">
				<button
					class="btn-secondary"
					disabled={unmined.length === 0}
					title={pending
						? 'Its files are still being listed'
						: "Selects what you haven't mined yet"}
					onclick={() => pickVideos(unmined, true)}>Select unmined</button
				>
				{#if first}
					<button class="btn-ghost" onclick={() => open(first)}
						>First unmined: {first.label}<Icon name="right" size={14} /></button
					>
				{/if}
				{#if guesses > 1}
					<button
						class="btn-secondary"
						disabled={$confirming !== null}
						title="Links each file to the show and episode guessed for it below"
						onclick={() => void confirmSuggestions(guessed)}
						><Icon name="check" size={14} />Confirm {guesses} suggested</button
					>
				{/if}
				<span class="hint" role="status"
					>{pending
						? 'Listing its files…'
						: $confirming
							? `Confirming ${$confirming.done} of ${$confirming.total}…`
							: ($matchingResult ??
								(harvestable(rows).length > 1
									? 'Click to select, Shift+click for a range'
									: ''))}</span
				>
			</div>
		</div>
	</div>
</header>

{#if choosing && item.work}
	<ArtworkPicker
		work={item.work}
		title={item.title}
		onchange={(image, of) => {
			if (JSON.stringify(of) === workId) art = image;
		}}
		onclose={() => (choosing = false)}
	/>
{/if}

<div class="scroll">
	{#each item.sections as section (section.key)}
		{@const videos = harvestable(section.rows)}
		<section>
			<div class="head">
				<Tick
					label={pending ? 'Its files are still being listed' : `Harvest ${section.label}`}
					on={count(videos)}
					of={videos.length}
					onchange={(on) => pickVideos(videos, on)}
				/>
				<h2 class="truncate">{section.label}</h2>
			</div>
			<ul>
				{#each section.rows as row (row.key)}
					{@const file = row.video?.path ?? row.open?.path}
					{@const note = noteOf(row)}
					{@const selectable = harvestable([row]).length > 0}
					<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -- its checkbox does the same. -->
					<li
						class:gone={!row.open}
						class:selectable
						class:picked={selectable && isPicked(row)}
						onmousedown={selectable ? (e) => e.shiftKey && e.preventDefault() : undefined}
						onclick={selectable ? (e) => onrowclick(e, row) : undefined}
					>
						{#if selectable}
							<Tick
								label="Harvest {row.label}"
								on={isPicked(row) ? 1 : 0}
								of={1}
								onchange={(on, shift) => tickRow(row, on, shift)}
							/>
						{:else}
							<span></span>
						{/if}
						<span class="number">{row.number === null ? '' : episode(row.number)}</span>
						<span class="what" title={file}>
							{#if describe(row)}<span class="truncate" lang="ja">{describe(row)}</span>{/if}
							{#if file && row.open?.mode === 'local' && (row.number === null || row.twin || !describe(row))}
								<span class="truncate" class:file={describe(row)}>{baseName(file)}</span>
							{/if}
						</span>
						<span class="marks">
							{#if row.unmatched?.fingerprint}
								{@const { fingerprint, title } = row.unmatched}
								{@const guess = $mediaSuggestions[fingerprint]}
								<MediaMatchChip
									{fingerprint}
									match={guess ? { ...guess, fingerprint, matched_by: 'suggested' } : null}
									fileTitle={title || baseName(row.unmatched.file_path)}
									right
								/>
							{/if}
							{#if note}
								<span class="badge-soft" style:--tone={note.tone} title={note.tip}>{note.text}</span
								>
							{/if}
							{#if row.cards > 0}
								<span class="badge-soft mined" title="In Anki">{plural(row.cards, 'card')}</span>
							{/if}
						</span>
						{#if row.open && !lacksSubtitles(row)}
							<button
								class="btn-ghost btn-sm"
								aria-label="Open {row.label}"
								onclick={() => open(row)}>Open<Icon name="right" size={14} /></button
							>
						{:else}
							<span></span>
						{/if}
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</div>

<style>
	header {
		flex-shrink: 0;
		padding-bottom: 0.75rem;
	}
	.banner {
		position: relative;
		display: flex;
		gap: 1.25rem;
		padding: 1rem 1.1rem;
		background: var(--bg-panel);
		border-radius: 12px;
	}
	.behind {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center 25%;
		border-radius: inherit;
		opacity: 0.28;
		filter: blur(14px);
		clip-path: inset(0 round 12px);
	}
	.behind.wide {
		opacity: 0.4;
		filter: blur(3px);
		mask-image: linear-gradient(to right, transparent, black 70%);
	}
	.beside {
		position: relative;
		flex-shrink: 0;
		align-self: center;
		height: 9rem;
		aspect-ratio: 2 / 3;
		object-fit: cover;
		border-radius: var(--radius-soft);
		box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
	}
	.beside.wide {
		aspect-ratio: 16 / 9;
	}
	.about {
		position: relative;
		display: flex;
		flex: 1;
		flex-direction: column;
		justify-content: space-between;
		gap: 0.6rem;
		min-width: 0;
	}
	.back {
		margin: 0 0 0.3rem -0.55rem;
	}
	.back span {
		max-width: 14rem;
	}
	.pictured .btn-ghost,
	.pictured .detail-actions :global(.btn-ghost),
	.pictured .detail-facts,
	.pictured .hint {
		color: var(--text);
	}
	.hint {
		margin-left: auto;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		margin-right: -0.75rem;
		padding-right: 0.75rem;
	}
	section {
		margin-bottom: 1.5rem;
	}
	.head {
		position: sticky;
		top: 0;
		z-index: var(--z-sticky);
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.4rem 0.6rem;
		background: var(--bg);
	}
	h2 {
		margin: 0 auto 0 0;
		font-size: 1rem;
		font-weight: 600;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: grid;
		grid-template-columns: 1.1rem 2.6rem minmax(0, 1fr) auto 4.4rem;
		align-items: center;
		gap: 0.75rem;
		min-height: 2.35rem;
		padding: 0.15rem 0.6rem;
		border-radius: var(--radius-soft);
	}
	li > .btn-ghost {
		justify-self: end;
	}
	.selectable {
		cursor: pointer;
		user-select: none;
	}
	.selectable:hover {
		background: color-mix(in srgb, var(--hover) 60%, transparent);
	}
	li.picked {
		background: color-mix(in srgb, var(--accent) 9%, transparent);
	}
	li.picked:hover {
		background: color-mix(in srgb, var(--accent) 15%, transparent);
	}
	li.picked + li.picked {
		border-top-left-radius: 0;
		border-top-right-radius: 0;
	}
	li.picked:has(+ li.picked) {
		border-bottom-left-radius: 0;
		border-bottom-right-radius: 0;
	}
	li:hover .btn-ghost {
		color: var(--text);
	}
	.number {
		font-size: 0.85rem;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
	}
	.what {
		display: flex;
		align-items: baseline;
		gap: 0.75rem;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
	}
	.what .file {
		flex-shrink: 5;
		font-size: 0.8rem;
		color: var(--quiet);
	}
	.marks {
		display: inline-flex;
		gap: 0.4rem;
	}
	.mined {
		--tone: var(--success);
	}
	.gone .what {
		opacity: 0.55;
	}
</style>
