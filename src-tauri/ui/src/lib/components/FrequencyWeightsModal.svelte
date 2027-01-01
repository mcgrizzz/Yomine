<script lang="ts">
	import { untrack } from 'svelte';
	import { settingsDraft } from '$lib/settingsDraft.svelte';
	import Modal from './Modal.svelte';
	import ConfirmButton from './ConfirmButton.svelte';
	import Icon from './Icon.svelte';
	import SettingsFooter from './SettingsFooter.svelte';
	import {
		settings,
		frequencyModalOpen,
		saveDictionaryStates,
		recommendedDicts,
		type DictionaryRow
	} from '$lib/stores';
	import * as ipc from '$lib/ipc';

	const MIN_WEIGHT = 0.1;
	const MAX_WEIGHT = 5.0;

	const form = settingsDraft({ open: frequencyModalOpen, initial: [] as DictionaryRow[] });
	const entries = $derived(form.value);
	let loaded = $state(false);
	let hiddenCollapsed = $state(true);

	let checking = $state(false);
	let opError = $state<string | null>(null);
	let busyTitle = $state<string | null>(null);
	let busyMsg = $state<string | null>(null);

	$effect(() => {
		if ($frequencyModalOpen)
			untrack(() => {
				opError = null;
				hiddenCollapsed = true;
				void hydrate();
			});
	});

	async function checkUpdates() {
		checking = true;
		opError = null;
		try {
			recommendedDicts.set(await ipc.getRecommendedDictionaries());
		} catch (err) {
			opError = String(err);
		} finally {
			checking = false;
		}
	}

	async function importFromFile() {
		busyTitle = '(import)';
		opError = null;
		try {
			const copied = await ipc.loadFrequencyDictionaries((m) => (busyMsg = m.message));
			if (copied > 0) {
				await hydrate(true);
				await checkUpdates();
			}
		} catch (err) {
			opError = String(err);
		} finally {
			busyTitle = null;
			busyMsg = null;
		}
	}

	const badgeText: Record<ipc.RecommendedDictionary['status'], string> = {
		'not-installed': 'Not installed',
		installed: 'Installed',
		'up-to-date': 'Up to date',
		'update-available': 'Update available'
	};

	async function install(title: string) {
		busyTitle = title;
		opError = null;
		try {
			await ipc.installRecommendedDictionary(title, (m) => (busyMsg = m.message));
			await hydrate(true);
			await checkUpdates();
		} catch (err) {
			opError = String(err);
		} finally {
			busyTitle = null;
			busyMsg = null;
		}
	}

	async function removeDict(name: string) {
		busyTitle = name;
		opError = null;
		try {
			await ipc.removeDictionary(name, (m) => (busyMsg = m.message));
			const s = $settings;
			if (s) {
				const frequency_weights = { ...s.frequency_weights };
				delete frequency_weights[name];
				settings.set({ ...s, frequency_weights });
			}
			await hydrate(true);
			await checkUpdates();
		} catch (err) {
			opError = String(err);
		} finally {
			busyTitle = null;
			busyMsg = null;
		}
	}

	async function hydrate(keepEdits = false) {
		const staged = new Map(keepEdits ? form.value.map((row) => [row.name, row]) : []);
		loaded = false;
		form.reset([]);
		const dicts = await ipc.listDictionaries();
		const weights = $settings?.frequency_weights ?? {};
		let list: DictionaryRow[];
		if (dicts.length > 0) {
			list = dicts.map((d) => ({
				name: d.name,
				weight: Math.max(weights[d.name]?.weight ?? d.weight, MIN_WEIGHT),
				enabled: weights[d.name]?.enabled ?? d.enabled,
				hidden: weights[d.name]?.hidden ?? false
			}));
		} else {
			list = Object.entries(weights)
				.map(([name, w]) => ({
					name,
					weight: Math.max(w.weight, MIN_WEIGHT),
					enabled: w.enabled,
					hidden: w.hidden ?? false
				}))
				.sort((a, b) => a.name.localeCompare(b.name));
		}
		form.reset(list);
		if (keepEdits) form.value = list.map((row) => staged.get(row.name) ?? row);
		loaded = true;
	}

	const changedFromOriginal = (e: DictionaryRow, i: number) =>
		e.weight !== form.saved[i]?.weight ||
		e.enabled !== form.saved[i]?.enabled ||
		e.hidden !== form.saved[i]?.hidden;

	const visibleRows = $derived(entries.filter((e) => !e.hidden));
	const hiddenRows = $derived(entries.filter((e) => e.hidden));

	const SLIDER_STEPS = 1000;
	const LOG_SPAN = Math.log(MAX_WEIGHT / MIN_WEIGHT);
	const toSlider = (w: number) => Math.round((Math.log(w / MIN_WEIGHT) / LOG_SPAN) * SLIDER_STEPS);
	const fromSlider = (t: number) =>
		clampWeight(MIN_WEIGHT * Math.exp((t / SLIDER_STEPS) * LOG_SPAN));

	function clampWeight(w: number): number {
		if (!Number.isFinite(w)) return MIN_WEIGHT;
		return Math.round(Math.min(Math.max(w, MIN_WEIGHT), MAX_WEIGHT) * 100) / 100;
	}

	function setEnabled(entry: DictionaryRow, on: boolean) {
		entry.enabled = on;
		if (!on) entry.weight = Math.max(entry.weight, MIN_WEIGHT);
	}

	function setHidden(entry: DictionaryRow, on: boolean) {
		entry.hidden = on;
		if (on) entry.enabled = false;
	}

	async function save() {
		const changed = entries.filter(changedFromOriginal);
		if (await saveDictionaryStates(changed.map((e) => ({ ...e })))) {
			form.commit();
			frequencyModalOpen.set(false);
		}
	}

	function restoreDefault() {
		for (const e of entries) {
			e.enabled = true;
			e.weight = 1.0;
			e.hidden = false;
		}
	}
</script>

{#snippet delCell(entry: DictionaryRow)}
	<ConfirmButton
		class="btn-icon btn-sm"
		armedClass="btn-secondary btn-danger btn-sm"
		confirm="Delete for all profiles?"
		aria-label={`Remove ${entry.name}`}
		title={`Remove ${entry.name}`}
		disabled={busyTitle !== null}
		onconfirm={() => removeDict(entry.name)}><Icon name="trash" /></ConfirmButton
	>
{/snippet}

<Modal
	open={$frequencyModalOpen}
	title="Frequency Dictionaries"
	width="min(620px, 92%)"
	onclose={form.request}
	oninteract={form.disarm}
>
	<section class="recommended">
		<div class="rec-head">
			<h3>Recommended</h3>
			<button
				class="btn-ghost btn-sm"
				disabled={checking || busyTitle !== null}
				onclick={checkUpdates}
			>
				<Icon name="refresh" size={13} />{checking ? 'Checking…' : 'Check for updates'}
			</button>
		</div>
		{#if $recommendedDicts === null}
			<p class="hint">Updates not checked yet.</p>
		{:else}
			{#each $recommendedDicts as r (r.title)}
				<div class="rec-row">
					<div class="rec-text">
						<span class="rec-name">
							{r.name}
							{#if r.status === 'update-available'}
								<span class="rev">{r.installed_revision} → {r.latest_revision}</span>
							{:else if r.installed_revision ?? r.latest_revision}
								<span class="rev">({r.installed_revision ?? r.latest_revision})</span>
							{/if}
						</span>
						<span class="rec-desc">{r.description}</span>
					</div>
					<span class="badge-soft {r.status}">{badgeText[r.status]}</span>
					{#if r.status === 'not-installed' || r.status === 'update-available'}
						<button
							class="btn-secondary btn-sm"
							disabled={busyTitle !== null}
							onclick={() => install(r.title)}
						>
							{busyTitle === r.title
								? 'Working…'
								: r.status === 'not-installed'
									? 'Download'
									: 'Update'}
						</button>
					{/if}
				</div>
			{/each}
		{/if}
		{#if busyMsg}<p class="hint">{busyMsg}</p>{/if}
		{#if opError}<p class="op-error">{opError}</p>{/if}
	</section>

	<hr />

	{#if loaded && entries.length === 0}
		<p class="empty">No frequency dictionaries loaded.</p>
	{:else if loaded}
		<div class="table">
			<div class="thead">
				<span></span>
				<span>Dictionary</span>
				<span>Weight</span>
				<span>Value</span>
				<span></span>
			</div>
			{#each visibleRows as entry (entry.name)}
				<div class="row">
					<input
						type="checkbox"
						checked={entry.enabled}
						onchange={(e) => setEnabled(entry, e.currentTarget.checked)}
						aria-label={`Enable ${entry.name}`}
					/>
					<span class="name" class:off={!entry.enabled}>{entry.name}</span>
					<input
						type="range"
						min="0"
						max={SLIDER_STEPS}
						value={toSlider(entry.weight)}
						disabled={!entry.enabled}
						oninput={(e) => (entry.weight = fromSlider(e.currentTarget.valueAsNumber))}
						aria-label={`${entry.name} weight`}
					/>
					<span class="value">
						×<input
							type="number"
							min={MIN_WEIGHT}
							max={MAX_WEIGHT}
							step="0.05"
							value={entry.weight}
							disabled={!entry.enabled}
							onchange={(e) => (entry.weight = clampWeight(e.currentTarget.valueAsNumber))}
						/>
					</span>
					<span class="del">
						<button
							class="btn-icon btn-sm"
							aria-label={`Hide ${entry.name}`}
							title={`Hide ${entry.name}`}
							disabled={busyTitle !== null}
							onclick={() => setHidden(entry, true)}><Icon name="eye" /></button
						>
						{@render delCell(entry)}
					</span>
				</div>
			{/each}
			{#if visibleRows.length === 0}
				<p class="empty">Every dictionary is hidden.</p>
			{/if}
		</div>

		{#if hiddenRows.length > 0}
			<div class="hidden-section">
				<button
					class="hidden-head"
					aria-expanded={!hiddenCollapsed}
					onclick={() => (hiddenCollapsed = !hiddenCollapsed)}
				>
					<Icon name={hiddenCollapsed ? 'right' : 'down'} size={13} />
					Hidden ({hiddenRows.length})
				</button>
				{#if !hiddenCollapsed}
					{#each hiddenRows as entry (entry.name)}
						<div class="hidden-row">
							<button
								class="btn-icon btn-sm"
								aria-label={`Show ${entry.name}`}
								title={`Show ${entry.name}`}
								disabled={busyTitle !== null}
								onclick={() => setHidden(entry, false)}><Icon name="eye-off" /></button
							>
							<span class="name off">{entry.name}</span>
							<span class="del">{@render delCell(entry)}</span>
						</div>
					{/each}
				{/if}
			</div>
		{/if}
	{/if}

	{#snippet footer()}
		<SettingsFooter
			{form}
			onsave={save}
			oncancel={form.revert}
			restore={{
				label: 'Reset Dictionary Settings',
				title:
					'Turn every dictionary on, set every weight to 1 and unhide hidden dictionaries. Installed dictionaries are kept.',
				run: restoreDefault
			}}
		>
			<button class="btn-secondary" disabled={busyTitle !== null} onclick={importFromFile}>
				{busyTitle === '(import)' ? 'Importing…' : 'Import from file…'}
			</button>
		</SettingsFooter>
	{/snippet}
</Modal>

<style>
	.empty {
		margin: 0;
		padding: 0 1rem;
		color: var(--text-muted);
	}
	.recommended {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		padding: 0 1rem;
	}
	.rec-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	.recommended h3 {
		margin: 0;
		font-size: 0.85rem;
		font-weight: 600;
	}
	.rec-row {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.rec-text {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}
	.rec-name {
		font-weight: 600;
	}
	.rev {
		font-weight: 400;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.rec-desc {
		font-size: 0.8rem;
		color: var(--text-muted);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.hint {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.op-error {
		margin: 0;
		font-size: 0.8rem;
		color: var(--danger);
	}
	.del {
		display: inline-flex;
		justify-content: flex-end;
		gap: 0.25rem;
	}
	.table {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		max-height: 260px;
		overflow-y: auto;
		padding: 0 1rem;
	}
	.thead,
	.row {
		display: grid;
		grid-template-columns: 1.4rem minmax(9rem, auto) 1fr 5.6rem minmax(2rem, auto);
		align-items: center;
		gap: 0.5rem;
	}
	.thead {
		font-weight: 600;
		font-size: 0.85rem;
		padding-bottom: 0.2rem;
		border-bottom: 1px solid var(--border);
	}
	.row:nth-child(even) {
		background: color-mix(in srgb, var(--bg-raised) 45%, transparent);
	}
	.name {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name.off {
		color: var(--text-muted);
	}
	.hidden-section {
		padding: 0 1rem;
		margin-top: 0.5rem;
	}
	.hidden-head {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		width: 100%;
		padding: 0.2rem 0;
		background: none;
		border: none;
		color: var(--text-muted);
		font-size: 0.85rem;
	}
	.hidden-head:hover {
		color: var(--text);
	}
	.hidden-row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 1.9rem;
	}
	.hidden-row .name {
		flex: 1;
	}
	.row input[type='range'] {
		width: 100%;
	}
	.value {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		font-variant-numeric: tabular-nums;
	}
	.value input {
		width: 4.4rem;
	}
	input:disabled {
		opacity: 0.5;
	}
	hr {
		border: none;
		border-top: 1px solid var(--border);
		margin: 0 1rem;
	}
	.up-to-date {
		--tone: var(--success);
	}
	.update-available {
		--tone: var(--warning);
	}
</style>
