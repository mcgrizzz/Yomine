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
		minePool,
		openBatchHistory,
		poolChecking,
		poolEntries,
		poolFolders,
		poolModalOpen,
		poolPicks,
		poolReading,
		poolResults,
		poolRunning,
		poolScanning,
		poolVideos,
		readPool,
		scanPool,
		setPoolMine,
		settings,
		showNotice,
		skippedFor,
		stopReading,
		within
	} from '$lib/stores';

	type View = 'folders' | 'picks' | 'results';
	let view = $state<View>('folders');
	/** Mine as soon as the picks are checked, without stopping to review them. */
	let mineAfterReading = $state(false);
	/** Picks left out of the run, as `file:key`. */
	let unticked = $state(new Set<string>());

	const pool = $derived($settings?.pool);
	const prefs = $derived($settings?.auto_mine);
	const perVideo = $derived(prefs && (prefs.stop === 'count' ? prefs.limit : prefs.max_cards));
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
			if (overlap) showNotice(`Already in the pool through ${overlap}`);
			else save({ roots: [...pool.roots, path] });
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

	/** A folder's path from its root's own name down. */
	function folderLabel(path: string): string {
		const root = pool?.roots.find((r) => within(path, r));
		if (!root) return path;
		const name = root.split(/[\\/]/).filter(Boolean).pop() ?? root;
		return name + path.slice(root.replace(/[\\/]$/, '').length);
	}

	/** Bumped when a read is stopped or left, so it doesn't go on to mine. */
	let readRun = 0;

	async function read() {
		const run = ++readRun;
		view = 'picks';
		unticked = new Set();
		await readPool();
		if (run === readRun && view === 'picks' && mineAfterReading && chosen.length > 0) void mine();
	}

	function stopRead() {
		readRun++;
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
		return Math.round(
			pickPoints(harmonic(term), term.part_of_speech, term.jlpt_level, horizon, prefs)
		);
	}

	async function mine() {
		const picks = $poolPicks;
		if (!picks) return;
		view = 'results';
		await minePool(picks.files, chosen);
	}

	const counts = $derived.by(() => {
		const all = $poolEntries;
		const read = all.filter((e) => e.status === 'read');
		const left = pool ? read.filter((e) => skippedFor(e.file, pool) !== null).length : 0;
		return {
			total: all.length,
			done: all.filter((e) => e.status === 'read' || e.status === 'failed').length,
			used: read.length - left,
			left,
			failed: all.filter((e) => e.status === 'failed').length
		};
	});

	const created = (batch: ipc.BatchRecord | null) =>
		batch?.items.filter((i) => i.outcome.status === 'created').length ?? 0;

	function close() {
		stopRead();
		poolModalOpen.set(false);
		view = 'folders';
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
				readRun++;
				view = 'folders';
			}
		: undefined}
	onclose={close}
>
	<div class="body">
		{#if view === 'folders'}
			<p class="intro">
				Picks cards across many videos at once: a word that comes up in several episodes outranks
				one that comes up once, and each pick takes its best sentence from any of them. Cards come
				from the videos in Local mode.
			</p>
			<section>
				<div class="section-head">
					<h3>Folders</h3>
					<span class="hint">Videos at any depth below each folder.</span>
				</div>
				{#each pool?.roots ?? [] as root (root)}
					<div class="root">
						<span class="path" title={root}>{root}</span>
						<button class="remove" title="Remove {root}" onclick={() => removeFolder(root)}
							>✕</button
						>
					</div>
				{/each}
				<div class="row">
					<button onclick={addFolder}>Add folder…</button>
					<button disabled={!pool?.roots.length || $poolScanning} onclick={() => void scanPool()}
						>{$poolScanning ? 'Finding videos…' : 'Find videos'}</button
					>
				</div>
				{#if $poolFolders.length > 0}
					<div class="folders">
						{#each $poolFolders as folder (folder.path)}
							<label class="folder" class:out={!included(folder.path)}>
								<input
									type="checkbox"
									checked={included(folder.path)}
									disabled={underExcluded(folder.path)}
									onchange={(e) => toggleFolder(folder.path, e.currentTarget.checked)}
								/>
								<span class="path" title={folder.path}>{folderLabel(folder.path)}</span>
								<span class="hint">{folder.videos.length} videos</span>
							</label>
						{/each}
					</div>
					<p class="hint">{$poolVideos.length} videos in the pool</p>
				{/if}
			</section>

			{#if pool}
				<section>
					<h3>Cards</h3>
					<div class="row">
						{perVideo === null ? 'No cap per video' : `Up to ${perVideo} cards per video`}, set in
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
						{#if $poolReading}
							Reading {counts.done + 1} of {counts.total}…
						{:else}
							{counts.used} used{counts.left
								? `, ${counts.left} left out for their cards`
								: ''}{counts.failed ? `, ${counts.failed} couldn't be read` : ''}
						{/if}
					</span>
				</div>
				<div class="videos">
					{#each $poolEntries as entry (entry.video.path)}
						{@const skipped = entry.status === 'read' && pool ? skippedFor(entry.file, pool) : null}
						<div class="video" class:out={skipped !== null || entry.status === 'failed'}>
							<span class="path" title={entry.video.path}
								>{entry.video.show
									? `${entry.video.show} ${entry.video.episode ?? ''}`
									: entry.video.path.split(/[\\/]/).pop()}</span
							>
							<span class="hint">
								{#if entry.status === 'waiting'}
									Waiting
								{:else if entry.status === 'failed'}
									<span title={entry.message}>Couldn't be read</span>
								{:else if skipped !== null}
									Left out: {skipped} cards in Anki
								{:else}
									{entry.file.terms.length} terms{entry.file.mined_before
										? `, ${entry.file.mined_before.notes} cards in Anki`
										: ''}
								{/if}
							</span>
						</div>
					{/each}
				</div>
			</section>

			{#if $poolPicks}
				<section>
					<div class="section-head">
						<h3>Picks</h3>
						<span class="hint">
							{#if $poolChecking}
								Checking the picks in Yomitan…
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
						<span class="path">{result.title}</span>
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
				<span class="spacer"></span>
				<button
					class="primary"
					disabled={$poolVideos.length === 0 || $poolScanning}
					onclick={() => void read()}
					>{mineAfterReading ? 'Read and mine' : 'Read and pick'}
					{$poolVideos.length} videos</button
				>
			{:else if view === 'picks'}
				{#if $poolReading}
					<button onclick={stopRead}>Stop reading</button>
				{/if}
				<span class="spacer"></span>
				<button
					class="primary"
					disabled={$poolReading || $poolChecking || chosen.length === 0}
					onclick={() => void mine()}>Mine {chosen.length} cards</button
				>
			{:else}
				<button disabled={$poolRunning} onclick={openBatchHistory}>Batches…</button>
				<span class="spacer"></span>
				<button class="primary" disabled={$poolRunning} onclick={close}>Done</button>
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
	.root,
	.folder,
	.video {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.875rem;
	}
	.path {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.folders,
	.videos {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		max-height: 16rem;
		overflow-y: auto;
		padding: 0.4rem 0.5rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	.folder {
		cursor: pointer;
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
