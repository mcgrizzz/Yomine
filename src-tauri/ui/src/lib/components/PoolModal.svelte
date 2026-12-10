<script lang="ts">
	import Modal from './Modal.svelte';
	import { termCoversSegment } from './SentenceView.svelte';
	import * as ipc from '$lib/ipc';
	import { DEFAULT_HORIZON, pickPoints } from '$lib/autopick';
	import type { PoolPick } from '$lib/pool';
	import { harmonic, termKey } from '$lib/table';
	import {
		autoModalOpen,
		knowledge,
		lastError,
		mayReplaceLastBatch,
		minePool,
		openBatchHistory,
		poolCheckProgress,
		poolChecking,
		poolEntries,
		poolFolders,
		poolModalOpen,
		poolPicks,
		poolPicking,
		poolReading,
		poolResults,
		poolRunning,
		poolProbing,
		poolScanning,
		poolStopping,
		poolVideos,
		readable,
		readPool,
		scanPool,
		setPoolMine,
		settings,
		showNotice,
		skippedFor,
		stopReading,
		within,
		type PoolEntry
	} from '$lib/stores';

	type View = 'folders' | 'picks' | 'results';
	let view = $state<View>('folders');
	/** Mine as soon as the picks are checked, without stopping to review them. */
	let mineAfterReading = $state(false);
	/** Picks left out of the run, as `file:key`. */
	let unticked = $state(new Set<string>());
	/** Set by the first click of Read while picks exist, which a read replaces. */
	let rereadArmed = $state(false);

	const pool = $derived($settings?.pool);
	const prefs = $derived($settings?.auto_mine);
	const perVideo = $derived(prefs && (prefs.stop === 'count' ? prefs.limit : prefs.max_cards));
	const readableCount = $derived($poolVideos.filter((v) => readable(v.video)).length);
	const horizon = $derived($knowledge?.horizon ?? DEFAULT_HORIZON);

	function save(patch: Partial<ipc.PoolMine>) {
		if (pool) void setPoolMine({ ...pool, ...patch });
	}

	async function addFolder() {
		try {
			const path = await ipc.openFolderDialog();
			if (!path || !pool) return;
			// A folder inside another would be scanned, read and mined twice.
			const overlap = pool.roots.find((r) => within(path, r) || within(r, path));
			if (overlap) {
				showNotice(`Already in the pool through ${overlap}`);
				return;
			}
			save({ roots: [...pool.roots, path] });
			void scanPool([path]);
		} catch (err) {
			lastError.set({ title: 'Pool mining', message: String(err), detail: null });
		}
	}

	function removeFolder(root: string) {
		if (!pool) return;
		save({
			roots: pool.roots.filter((r) => r !== root),
			excluded: pool.excluded.filter((e) => !within(e, root))
		});
		poolFolders.update((f) => f.filter((folder) => !within(folder.path, root)));
	}

	/** Under an excluded folder, so its own box can't bring it back. */
	const underExcluded = (path: string) =>
		pool?.excluded.some((e) => e !== path && within(path, e)) ?? false;
	const included = (path: string) => !(pool?.excluded.some((e) => within(path, e)) ?? false);

	function toggleFolder(path: string, on: boolean) {
		if (!pool) return;
		save({
			excluded: on
				? pool.excluded.filter((e) => e !== path)
				: [...pool.excluded.filter((e) => !within(e, path)), path]
		});
	}

	const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

	/** A folder's path below its show's folder; the show's own name for the show's folder. */
	function seasonLabel(path: string, root: string): string {
		return path.slice(root.replace(/[\\/]$/, '').length).replace(/^[\\/]/, '') || baseName(root);
	}

	/** A folder's path from its show's name down. */
	function folderLabel(path: string): string {
		const root = pool?.roots.find((r) => within(path, r));
		if (!root) return path;
		const season = seasonLabel(path, root);
		return season === baseName(root) ? season : `${baseName(root)} › ${season}`;
	}

	/** The pool's added folders, each with the scanned folders under it. */
	const shows = $derived(
		(pool?.roots ?? []).map((root) => ({
			root,
			name: baseName(root),
			folders: $poolFolders.filter((f) => within(f.path, root))
		}))
	);

	/** Where a folder's videos have their Japanese subtitles: beside them in files (quick to
	 * read), inside them (each read whole the first time), or nowhere. */
	function subtitleBadge(videos: ipc.PoolVideo[]): {
		text: string;
		tone: 'ok' | 'slow' | 'none';
		title?: string;
	} {
		const beside = videos.filter((v) => v.subtitles_beside).length;
		const inside = videos.filter((v) => v.subtitles_inside === true).length;
		const none = videos.filter((v) => v.subtitles_inside === false).length;
		const unknown = videos.length - beside - inside - none;
		if (beside === videos.length) return { text: 'Subtitle files', tone: 'ok' };
		const all = (n: number) => (n === videos.length ? '' : `${n} `);
		const parts = [
			beside && `${beside} with subtitle files`,
			inside && `${all(inside)}inside the videos`,
			none && `${all(none)}without Japanese subtitles`,
			unknown && `${all(unknown)}${$poolProbing ? 'being checked' : 'not checked'}`
		].filter(Boolean);
		return {
			text: parts.join(', '),
			tone: none > 0 ? 'none' : 'slow',
			title: [
				inside &&
					'Subtitles inside a video are read from the whole file the first time, which is slow over a network.',
				none &&
					'Put a Japanese .srt or .ass beside each video, named like it, to mine those videos.',
				unknown &&
					!$poolProbing &&
					'Checking for subtitles inside the videos needs ffmpeg (Settings › Local media).'
			]
				.filter(Boolean)
				.join(' ')
		};
	}

	let scanned = false;
	$effect(() => {
		if ($poolModalOpen && !scanned && (pool?.roots.length ?? 0) > 0) {
			scanned = true;
			void scanPool();
		}
	});

	/** The pool's videos by folder, as read so far. */
	const readGroups = $derived.by(() => {
		const groups = new Map<string, PoolEntry[]>();
		for (const entry of $poolEntries) {
			const group = groups.get(entry.folder);
			if (group) group.push(entry);
			else groups.set(entry.folder, [entry]);
		}
		return [...groups].map(([folder, entries]) => ({ folder, entries }));
	});

	function readSummary(entries: PoolEntry[]): string {
		const waiting = entries.filter((e) => e.status === 'waiting').length;
		if (waiting > 0) return `${entries.length - waiting} of ${entries.length} read`;
		const left = entries.filter(
			(e) => e.status === 'read' && pool && skippedFor(e.file, pool) !== null
		).length;
		const noSubtitles = entries.filter((e) => e.status === 'failed' && e.noSubtitles).length;
		const failed = entries.filter((e) => e.status === 'failed').length - noSubtitles;
		const used = entries.length - left - noSubtitles - failed;
		return [
			`${used} used`,
			left && `${left} left out for their cards`,
			noSubtitles && `${noSubtitles} without Japanese subtitles`,
			failed && `${failed} couldn't be read`
		]
			.filter(Boolean)
			.join(' · ');
	}

	const episodeLabel = (video: ipc.PoolVideo) =>
		video.episode ?? video.path.split(/[\\/]/).pop() ?? video.path;

	/** Bumped by each read, so an earlier one neither picks nor mines. */
	let readRun = 0;
	/** The read that mines once its picks are checked, if any: stopping it early doesn't. */
	let minesAfter = 0;

	async function read() {
		if ($poolPicks && !rereadArmed) {
			rereadArmed = true;
			return;
		}
		rereadArmed = false;
		const run = ++readRun;
		minesAfter = mineAfterReading ? run : 0;
		view = 'picks';
		unticked = new Set();
		await readPool(() => run !== readRun);
		if (run === readRun && minesAfter === run && view === 'picks' && chosen.length > 0) void mine();
	}

	function stopAndPick() {
		minesAfter = 0;
		stopReading();
	}

	const pickId = (p: PoolPick) => `${p.file}:${p.item.key}`;
	const chosen = $derived($poolPicks?.picks.filter((p) => !unticked.has(pickId(p))) ?? []);

	function toggle(p: PoolPick) {
		const next = new Set(unticked);
		if (!next.delete(pickId(p))) next.add(pickId(p));
		unticked = next;
	}

	/** The picks grouped by file, in pool order, each file's in the order they play. */
	const groups = $derived.by(() => {
		const picks = $poolPicks;
		if (!picks) return [];
		return picks.files
			.map((file, f) => ({
				file,
				picks: picks.picks
					.filter((p) => p.file === f)
					.sort(
						(a, b) =>
							(a.item.timestamp?.start_secs ?? Infinity) -
							(b.item.timestamp?.start_secs ?? Infinity)
					)
			}))
			.filter((g) => g.picks.length > 0);
	});

	function sentenceParts(file: ipc.PoolFile, p: PoolPick) {
		const term = file.terms.find((t) => termKey(t) === p.item.key);
		const ref = term?.sentence_references[p.occIdx];
		const sentence = ref && file.sentences[ref[0]];
		if (!term || !ref || !sentence) return [{ text: p.item.sentence, hit: false }];
		return sentence.segments.map((seg) => ({
			text: seg.surface,
			hit: termCoversSegment(term, ref[1], seg)
		}));
	}

	function score(file: ipc.PoolFile, p: PoolPick): number | null {
		const term = file.terms.find((t) => termKey(t) === p.item.key);
		if (!term || !prefs) return null;
		return Math.floor(
			pickPoints(harmonic(term), term.part_of_speech, term.jlpt_level, horizon, prefs)
		);
	}

	async function mine() {
		const picks = $poolPicks;
		if (!picks || !(await mayReplaceLastBatch())) return;
		view = 'results';
		await minePool(picks.files, chosen);
	}

	const counts = $derived.by(() => {
		const all = $poolEntries;
		const read = all.filter((e) => e.status === 'read');
		const left = pool ? read.filter((e) => skippedFor(e.file, pool) !== null).length : 0;
		// Videos known to have no subtitles are never read; they're failed from the start.
		const noSubtitles = all.filter((e) => e.status === 'failed' && e.noSubtitles).length;
		return {
			beside: all.filter((e) => e.video.subtitles_beside).length,
			toRead: all.length - noSubtitles,
			done: all.filter((e) => e.status === 'read' || e.status === 'failed').length - noSubtitles,
			used: read.length - left,
			left,
			noSubtitles,
			failed: all.filter((e) => e.status === 'failed').length - noSubtitles
		};
	});

	const created = (batch: ipc.BatchRecord | null) =>
		batch?.items.filter((i) => i.outcome.status === 'created').length ?? 0;

	// Reading can't be dismissed, and closing keeps the picks for when the dialog reopens.
	function close() {
		poolModalOpen.set(false);
	}

	function done() {
		view = 'folders';
		close();
	}
</script>

<Modal
	open={$poolModalOpen}
	hidden={$poolRunning}
	title="Pool Mining"
	width="min(760px, 94%)"
	dismissible={!$poolReading && !$poolRunning}
	onback={view === 'picks' && !$poolReading
		? () => {
				rereadArmed = false;
				view = 'folders';
			}
		: undefined}
	onclose={close}
>
	<div class="body">
		{#if view === 'folders'}
			<p class="intro">
				Picks cards across many videos at once, each word on its best sentence in any of them. Among
				words that score the same, one that comes up more often ranks higher, and the cards spread
				loosely over the shows. Cards come from the videos in Local mode.
			</p>
			<section>
				<div class="section-head">
					<h3>Shows</h3>
					<span class="hint">Videos at any depth below each folder.</span>
					<span class="spacer"></span>
					<button onclick={addFolder}>Add folder…</button>
					<button disabled={!pool?.roots.length || $poolScanning} onclick={() => void scanPool()}
						>{$poolScanning ? 'Scanning…' : 'Rescan'}</button
					>
				</div>
				{#if shows.length === 0}
					<p class="hint">Add the folder of each show to mine, such as one holding its seasons.</p>
				{/if}
				<div class="shows">
					{#each shows as show (show.root)}
						{@const videos = show.folders.flatMap((f) => f.videos)}
						<div class="show" class:out={!included(show.root)}>
							<label class="check-row">
								<input
									type="checkbox"
									checked={included(show.root)}
									onchange={(e) => toggleFolder(show.root, e.currentTarget.checked)}
								/>
								<span class="name" title={show.root}>{show.name}</span>
							</label>
							<span class="hint">
								{#if show.folders.length === 0}
									{$poolScanning ? 'Scanning…' : 'No videos found'}
								{:else}
									{videos.length} videos
								{/if}
							</span>
							<button
								class="remove"
								title="Remove {show.root}"
								onclick={() => removeFolder(show.root)}>✕</button
							>
						</div>
						{#each show.folders as folder (folder.path)}
							{@const badge = subtitleBadge(folder.videos)}
							<div class="season" class:out={!included(folder.path)}>
								<label class="check-row">
									<input
										type="checkbox"
										checked={included(folder.path)}
										disabled={underExcluded(folder.path)}
										onchange={(e) => toggleFolder(folder.path, e.currentTarget.checked)}
									/>
									<span class="name" title={folder.path}>{seasonLabel(folder.path, show.root)}</span
									>
								</label>
								<span class="hint">{folder.videos.length} videos</span>
								<span class="badge {badge.tone}" title={badge.title}>{badge.text}</span>
							</div>
						{/each}
					{/each}
				</div>
				{#if $poolVideos.length > 0}
					{@const inside = $poolVideos.filter((v) => v.video.subtitles_inside === true).length}
					{@const none = $poolVideos.filter((v) => v.video.subtitles_inside === false).length}
					<p class="hint">
						{[
							`${$poolVideos.length} videos in the pool`,
							inside && `${inside} with subtitles only inside, slow to read the first time`,
							none && `${none} without Japanese subtitles, which won't be read`
						]
							.filter(Boolean)
							.join(' · ')}
					</p>
				{/if}
			</section>

			{#if pool}
				<section>
					<h3>Cards</h3>
					<div class="row">
						{perVideo === null
							? 'No card budget per video'
							: `${perVideo} cards for each video read, shared across the pool`}, set in
						<button class="link" onclick={() => autoModalOpen.set(true)}>Auto Mode</button>, and at
						most
						<input
							type="number"
							min="1"
							aria-label="Most cards in all"
							disabled={pool.max_cards === null}
							value={pool.max_cards ?? ''}
							onchange={(e) => save({ max_cards: e.currentTarget.valueAsNumber })}
						/>
						in all
						<label class="check">
							<input
								type="checkbox"
								checked={pool.max_cards === null}
								onchange={(e) => save({ max_cards: e.currentTarget.checked ? null : 100 })}
							/>
							No cap
						</label>
					</div>
					<div class="row">
						Leave out a video with
						<input
							type="number"
							min="1"
							aria-label="Cards already mined"
							disabled={pool.skip_mined_cards === null}
							value={pool.skip_mined_cards ?? ''}
							onchange={(e) => save({ skip_mined_cards: e.currentTarget.valueAsNumber })}
						/>
						or more cards in Anki
						<label class="check">
							<input
								type="checkbox"
								checked={pool.skip_mined_cards === null}
								onchange={(e) => save({ skip_mined_cards: e.currentTarget.checked ? null : 1 })}
							/>
							Keep them all
						</label>
					</div>
					{#if prefs?.stop === 'min_score'}
						<p class="row">
							Only terms scoring at least {prefs.min_score} points, also set in Auto Mode.
						</p>
					{/if}
					<label class="check flush">
						<input type="checkbox" bind:checked={mineAfterReading} />
						Mine right after reading, without reviewing the picks
					</label>
				</section>
			{/if}
		{:else if view === 'picks'}
			<section>
				<div class="section-head">
					<h3>Videos</h3>
					<span class="hint">
						{#if $poolStopping}
							Stopping once the video being read is done…
						{:else if $poolReading}
							Reading {counts.done + 1} of {counts.toRead}{counts.done >= counts.beside
								? ': extracting subtitles from inside each video, which reads the whole file'
								: ''}…
						{:else}
							{counts.used} used{counts.left
								? `, ${counts.left} left out for their cards`
								: ''}{counts.noSubtitles
								? `, ${counts.noSubtitles} without Japanese subtitles`
								: ''}{counts.failed ? `, ${counts.failed} couldn't be read` : ''}
						{/if}
					</span>
				</div>
				<div class="read-groups">
					{#each readGroups as group (group.folder)}
						<details class="read-group">
							<summary>
								<span class="name" title={group.folder}>{folderLabel(group.folder)}</span>
								<span class="hint">{readSummary(group.entries)}</span>
							</summary>
							{#each group.entries as entry (entry.video.path)}
								{@const skipped =
									entry.status === 'read' && pool ? skippedFor(entry.file, pool) : null}
								<div class="video" class:out={skipped !== null || entry.status === 'failed'}>
									<span class="name" title={entry.video.path}>{episodeLabel(entry.video)}</span>
									<span class="hint">
										{#if entry.status === 'waiting'}
											Waiting
										{:else if entry.status === 'failed'}
											<span title={entry.message}
												>{entry.noSubtitles ? 'No Japanese subtitles' : "Couldn't be read"}</span
											>
										{:else if skipped !== null}
											Left out: {skipped} cards in Anki
										{:else}
											{entry.file.terms.length} new terms{entry.file.mined_before
												? `, ${entry.file.mined_before.notes} cards in Anki`
												: ''}
										{/if}
									</span>
								</div>
							{/each}
						</details>
					{/each}
				</div>
			</section>

			{#if $poolPicking}
				<p class="hint">Picking from {counts.used} videos…</p>
			{/if}
			{#if $poolPicks}
				<section>
					<div class="section-head">
						<h3>Picks</h3>
						<span class="hint">
							{#if $poolCheckProgress}
								Checking the picks in Yomitan: {$poolCheckProgress.done} of {$poolCheckProgress.total}…
							{:else}
								{chosen.length} of {$poolPicks.picks.length} from {groups.length} videos
							{/if}
						</span>
					</div>
					{#each groups as group (group.file.path)}
						<div class="group-head">{group.file.title}</div>
						{#each group.picks as p (pickId(p))}
							<label class="pick" class:out={unticked.has(pickId(p))}>
								<input
									type="checkbox"
									checked={!unticked.has(pickId(p))}
									onchange={() => toggle(p)}
								/>
								<span class="lemma">{p.item.lemma}</span>
								<span class="sentence"
									>{#each sentenceParts(group.file, p) as part, i (i)}{#if part.hit}<mark
												>{part.text}</mark
											>{:else}{part.text}{/if}{/each}</span
								>
								<span class="hint score">{score(group.file, p) ?? ''}</span>
							</label>
						{/each}
					{/each}
					{#if $poolPicks.picks.length === 0 && !$poolReading}
						<p class="hint">Nothing to mine: every term is known, left out or unranked.</p>
					{/if}
				</section>
			{/if}
		{:else}
			<section>
				<h3>{$poolRunning ? 'Mining…' : 'Mined'}</h3>
				{#each $poolResults as result, i (i)}
					<div class="video">
						<span class="name">{result.title}</span>
						<span class="hint">
							{#if result.problem}
								{result.problem}
							{:else}
								{created(result.batch)} of {result.picked} cards
							{/if}
						</span>
					</div>
				{/each}
			</section>
		{/if}
	</div>

	{#snippet footer()}
		<footer>
			{#if view === 'folders'}
				{#if rereadArmed}
					<span class="hint">Reading again replaces the {$poolPicks?.picks.length} picks.</span>
				{/if}
				<span class="spacer"></span>
				{#if $poolPicks}
					<button onclick={() => ((rereadArmed = false), (view = 'picks'))}>Back to picks</button>
				{/if}
				<button
					class="primary"
					disabled={readableCount === 0 || $poolScanning}
					onclick={() => void read()}
					>{rereadArmed ? 'Read again' : mineAfterReading ? 'Read and mine' : 'Read and pick'}
					{readableCount} videos</button
				>
			{:else if view === 'picks'}
				{#if $poolReading}
					<button disabled={$poolStopping} onclick={stopAndPick}
						>{$poolStopping ? 'Stopping…' : `Stop and pick from the ${counts.done} read`}</button
					>
				{/if}
				<span class="spacer"></span>
				<button
					class="primary"
					disabled={$poolReading || $poolChecking || chosen.length === 0}
					onclick={() => void mine()}>Mine {chosen.length} cards</button
				>
			{:else}
				<button disabled={$poolRunning} onclick={openBatchHistory}>Batch History…</button>
				<span class="spacer"></span>
				<button class="primary" disabled={$poolRunning} onclick={done}>Done</button>
			{/if}
		</footer>
	{/snippet}
</Modal>

<style>
	.body {
		display: flex;
		flex-direction: column;
		gap: 1rem;
		padding: 0 1rem 0.5rem;
	}
	p {
		margin: 0;
	}
	.intro {
		font-size: 0.9rem;
	}
	section {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}
	h3 {
		margin: 0;
		font-size: 0.9rem;
		font-weight: 600;
	}
	.section-head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: 0.75rem;
	}
	.hint {
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.875rem;
	}
	.section-head .spacer {
		flex: 1;
	}
	.shows,
	.read-groups {
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
	}
	.show,
	.season,
	.video,
	summary {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		font-size: 0.875rem;
	}
	.show {
		margin-top: 0.35rem;
		padding-top: 0.35rem;
		border-top: 1px solid var(--border);
		font-weight: 600;
	}
	.show:first-child {
		margin-top: 0;
		border-top: none;
	}
	.season,
	.read-group .video {
		padding-left: 1.6rem;
	}
	.check-row {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
		cursor: pointer;
	}
	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.badge {
		flex-shrink: 0;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
		font-size: 0.75rem;
		border: 1px solid currentColor;
	}
	.badge.ok {
		color: var(--success);
	}
	.badge.slow {
		color: var(--warning);
		cursor: help;
	}
	.badge.none {
		color: var(--danger);
		cursor: help;
	}
	summary {
		cursor: pointer;
		padding: 0.15rem 0;
	}
	summary .name {
		font-weight: 600;
	}
	.out {
		color: var(--text-muted);
	}
	.check {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		margin-left: 0.4rem;
		font-size: 0.875rem;
		cursor: pointer;
	}
	.check.flush {
		margin-left: 0;
	}
	.remove {
		padding: 0 0.4rem;
	}
	.link {
		padding: 0;
		border: none;
		background: none;
		color: var(--accent);
		cursor: pointer;
	}
	input[type='number'] {
		width: 4.25rem;
		padding: 0.2rem 0.45rem;
		background: var(--bg-raised);
		color: var(--text);
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	.group-head {
		margin-top: 0.4rem;
		font-size: 0.8rem;
		font-weight: 600;
		color: var(--text-muted);
	}
	.pick {
		display: grid;
		grid-template-columns: auto 7rem 1fr auto;
		align-items: baseline;
		gap: 0.5rem;
		font-size: 0.875rem;
		cursor: pointer;
	}
	.lemma {
		font-weight: 600;
	}
	.sentence mark {
		background: none;
		color: var(--accent);
		font-weight: 600;
	}
	.pick.out .lemma,
	.pick.out .sentence {
		text-decoration: line-through;
	}
	footer {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.75rem 1rem 0;
		border-top: 1px solid var(--border);
	}
	.spacer {
		flex: 1;
	}
	footer .primary {
		font-weight: 600;
		color: var(--bg-deep);
		background: var(--accent);
		border-color: var(--accent);
	}
</style>
