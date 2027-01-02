<script lang="ts">
	import { get } from 'svelte/store';
	import {
		clearMediaMatch,
		getMediaDetails,
		getMediaMatch,
		getUnmatchedReason,
		rematchWork,
		searchMedia,
		setMediaMatch,
		type Media,
		type MediaCandidate,
		type MediaMatch
	} from '$lib/ipc';
	import { onEscape } from '$lib/dismiss';
	import { mediaTitle } from '$lib/media';
	import { fileResult, matchProblem, mediaMatch, openExternal, refreshLibrary } from '$lib/stores';
	import Icon from './Icon.svelte';
	import Popover from './Popover.svelte';
	import Segmented from './Segmented.svelte';

	type Kind = 'tv' | 'movie';
	interface Picked {
		kind: Kind;
		id: number;
		title: string;
		original_title: string;
		about: string;
	}

	let {
		fingerprint = '',
		match = null,
		fileTitle,
		work = null,
		right = work !== null
	}: {
		fingerprint?: string;
		match?: MediaMatch | null;
		fileTitle: string;
		work?: Media['work'] | null;
		right?: boolean;
	} = $props();

	const isOpenFile = $derived($fileResult?.batch_source.fingerprint === fingerprint);
	let otherProblem = $state<string | null>(null);
	const problem = $derived(isOpenFile ? $matchProblem : otherProblem);

	const MATCHED_BY = {
		name: 'Matched by its file name',
		content: 'Matched by another file with the same subtitles',
		user: 'Matched by you',
		suggested: 'A guess from its file name'
	};

	let open = $state(false);
	let picked = $state<Picked | null>(null);
	let season = $state<number | null>(null);
	let episode = $state<number | null>(null);
	let searching = $state(false);
	let kind = $state<Kind>('tv');
	let query = $state('');
	let results = $state<MediaCandidate[]>([]);
	let loading = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let current = $state('');
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let latestSearch = 0;

	const unchanged = $derived(
		!!match &&
			!!picked &&
			picked.kind === match.work.kind &&
			picked.id === match.work.tmdb_id &&
			(picked.kind === 'movie' || (season === match.season && episode === match.episode))
	);

	function tmdbUrl(p: Picked): string {
		const work = `https://www.themoviedb.org/${p.kind}/${p.id}`;
		return p.kind === 'tv' && season !== null && episode !== null
			? `${work}/season/${season}/episode/${episode}`
			: work;
	}

	function start() {
		picked = match && {
			kind: match.work.kind,
			id: match.work.tmdb_id,
			title: match.work.title,
			original_title: match.work.original_title,
			about: ''
		};
		current = '';
		const now = work ?? match?.work;
		if (now) {
			void getMediaDetails(now.kind, now.tmdb_id)
				.then((details) => {
					if (!details || (work ?? match?.work)?.tmdb_id !== details.id) return;
					current = about(details);
					if (picked?.id === details.id && picked.kind === now.kind) picked.about = current;
				})
				.catch(() => {});
		}
		season = match?.season ?? null;
		episode = match?.episode ?? null;
		error = null;
		if (!work && !isOpenFile)
			void getUnmatchedReason(fingerprint).then((reason) => (otherProblem = reason));
		if (!picked || work) startSearch();
	}

	function startSearch() {
		searching = true;
		kind = picked?.kind ?? work?.kind ?? 'tv';
		query = fileTitle.replace(/ - (S\d+E\d+|Episode [\d.]+)$/, '');
		results = [];
		search();
	}

	function search() {
		clearTimeout(searchTimer);
		const id = ++latestSearch;
		loading = !!query.trim();
		searchTimer = setTimeout(async () => {
			const text = query.trim();
			if (!text) return void (results = []);
			try {
				const found = await searchMedia(text, kind);
				if (id !== latestSearch) return;
				kind = found.kind;
				results = found.results;
				season = found.season ?? season;
				episode = found.episode ?? episode;
				error = null;
			} catch (e) {
				error = String(e);
			} finally {
				if (id === latestSearch) loading = false;
			}
		}, 350);
	}

	function pick(result: MediaCandidate) {
		picked = {
			kind,
			id: result.id,
			title: result.title,
			original_title: result.original_title,
			about: about(result)
		};
		searching = false;
	}

	async function save() {
		if (!picked) return;
		const tv = picked.kind === 'tv';
		busy = true;
		try {
			if (work) {
				const to = { kind: picked.kind, tmdb_id: picked.id, season: null, episode: null };
				await rematchWork(work.kind, work.tmdb_id, to);
				await afterRematch();
				return;
			}
			const saved = await setMediaMatch(fingerprint, {
				kind: picked.kind,
				tmdb_id: picked.id,
				season: tv ? season : null,
				episode: tv ? episode : null
			});
			if (isOpenFile) {
				mediaMatch.set(saved);
				matchProblem.set(null);
			}
			open = false;
			void refreshLibrary();
		} catch (e) {
			error = String(e);
		} finally {
			busy = false;
		}
	}

	async function notAShow() {
		busy = true;
		try {
			if (work) {
				await rematchWork(work.kind, work.tmdb_id, null);
				await afterRematch();
				return;
			}
			await clearMediaMatch(fingerprint);
			const reason = await getUnmatchedReason(fingerprint);
			if (isOpenFile) {
				mediaMatch.set(null);
				matchProblem.set(reason);
			}
			open = false;
			void refreshLibrary();
		} catch (e) {
			error = String(e);
		} finally {
			busy = false;
		}
	}

	async function afterRematch() {
		open = false;
		void refreshLibrary();
		const loaded = get(fileResult)?.batch_source.fingerprint;
		if (!loaded) return;
		mediaMatch.set(await getMediaMatch(loaded));
		matchProblem.set(await getUnmatchedReason(loaded));
	}

	$effect(() => {
		if (open && searching && picked) return onEscape(() => (searching = false));
	});

	function focusAndSelect(node: HTMLInputElement) {
		node.focus();
		node.select();
	}

	const about = (c: MediaCandidate) =>
		[c.genres.slice(0, 2).join(', '), c.release_date.slice(0, 4)].filter(Boolean).join(' · ');
</script>

{#snippet chip()}
	{#if work}Wrong {work.kind === 'tv' ? 'show' : 'film'}?
	{:else if match?.matched_by === 'suggested'}{mediaTitle(match)}?
	{:else if match}<Icon name="check" size={12} />Matched
	{:else}Match…{/if}
{/snippet}

<Popover
	label={work
		? `Wrong ${work.kind === 'tv' ? 'show' : 'film'}? Match it to another`
		: match
			? `Matched to ${mediaTitle(match)}. Change it`
			: 'Match to a show or film'}
	title={work
		? `Match every file of this ${work.kind === 'tv' ? 'show' : 'film'} to another`
		: match?.matched_by === 'suggested'
			? `${MATCHED_BY.suggested}: ${match.work.title}. Click to confirm or change it.`
			: match
				? `${MATCHED_BY[match.matched_by]}. Click to change it.`
				: (problem ?? 'Not matched to a show or film')}
	kind={work ? 'btn-ghost btn-sm' : 'badge-soft'}
	align={right ? 'right' : 'left'}
	trigger={chip}
	bind:open={
		() => open,
		(value) => {
			if (value && !open) start();
			open = value;
		}
	}
>
	<div class="panel">
		{#if work}
			<p class="muted">
				Moves every file matched to {work.original_title || work.title}{current
					? ` (${current})`
					: ''}.
			</p>
		{:else if !match && problem}
			<p class="muted">{problem}</p>
		{/if}
		{#if searching}
			<div class="row">
				<Segmented
					label="Kind"
					options={[
						{ value: 'tv', label: 'TV' },
						{ value: 'movie', label: 'Film' }
					]}
					value={kind}
					onchange={(value) => {
						kind = value;
						search();
					}}
				/>
				<input
					class="search"
					type="search"
					placeholder="Title, or a TMDB link or ID"
					bind:value={query}
					oninput={search}
					use:focusAndSelect
				/>
			</div>
			{#if results.length}
				<ul class="results">
					{#each results as result (result.id)}
						<li>
							<button class="pop-item" onclick={() => pick(result)}>
								<span lang="ja">{result.original_title || result.title}</span>
								{#if result.original_title !== result.title}
									<span class="muted">{result.title}</span>
								{/if}
								<span class="muted year">{about(result)}</span>
							</button>
						</li>
					{/each}
				</ul>
			{:else if loading}
				<p class="muted">Searching…</p>
			{:else if query.trim()}
				<p class="muted">No results.</p>
			{/if}
		{:else if picked}
			<p class="status">
				{unchanged && match ? MATCHED_BY[match.matched_by] : 'Not saved yet'}
			</p>
			<div class="picked">
				<div class="titles">
					<strong lang="ja">{picked.original_title || picked.title}</strong>
					<span class="muted">
						{#if picked.original_title && picked.original_title !== picked.title}
							{picked.title} ·
						{/if}
						{#if picked.about}{picked.about} ·{/if}
						<button class="btn-link" onclick={() => picked && openExternal(tmdbUrl(picked))}
							>TMDB ↗</button
						>
					</span>
				</div>
				<button class="btn-secondary btn-sm" onclick={startSearch}>Change</button>
			</div>
			{#if picked.kind === 'tv' && !work}
				<div class="numbers">
					<label>Season <input type="number" min="0" bind:value={season} /></label>
					<label>Episode <input type="number" min="1" bind:value={episode} /></label>
				</div>
				{#if unchanged && match?.episode_title}
					<p class="muted">{match.episode_title}</p>
				{/if}
			{/if}
		{/if}

		{#if error}<p class="error">{error}</p>{/if}

		<div class="actions">
			<button class="btn-ghost btn-sm" disabled={busy} onclick={notAShow}
				>Not a show or film?</button
			>
			{#if searching}
				{#if picked}
					<button class="btn-ghost btn-sm" onclick={() => (searching = false)}>Cancel</button>
				{/if}
			{:else if !(unchanged && match?.matched_by === 'user')}
				<button class="btn-primary btn-sm" disabled={busy} onclick={save}
					>{unchanged ? 'Confirm' : 'Save'}</button
				>
			{/if}
		</div>
	</div>
</Popover>

<style>
	.panel {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		width: 23.75rem;
		max-width: 100%;
		font-size: 0.85rem;
	}
	p {
		margin: 0;
	}
	.muted {
		color: var(--quiet);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.search {
		flex: 1;
		min-width: 0;
	}
	.status {
		font-size: 0.75rem;
		color: var(--quiet);
	}
	.picked {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.45rem 0.6rem;
		background: color-mix(in srgb, var(--text) 5%, transparent);
		border-radius: var(--radius-soft);
	}
	.titles {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}
	.titles > * {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.numbers {
		display: flex;
		gap: 1rem;
	}
	.numbers label {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}
	.numbers input {
		width: 3.5rem;
	}
	.results {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: 12rem;
		overflow-y: auto;
	}
	.year {
		flex-shrink: 0;
		margin-left: auto;
		white-space: nowrap;
	}
	.error {
		color: var(--danger);
	}
	.actions {
		display: flex;
		justify-content: space-between;
		align-items: center;
		min-height: 2rem;
		padding-top: 0.6rem;
		border-top: 1px solid var(--border);
	}
</style>
