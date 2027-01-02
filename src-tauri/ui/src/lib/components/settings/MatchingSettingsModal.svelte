<script lang="ts">
	import { untrack } from 'svelte';
	import { settingsDraft } from '$lib/settingsDraft.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import SettingsPage from './SettingsPage.svelte';
	import SettingsSection from './SettingsSection.svelte';
	import { hasBuiltinTmdbKey } from '$lib/ipc';
	import { defaultSettings, openExternal, saveShowMatching, settings } from '$lib/stores';

	let builtin = $state(true);
	void hasBuiltinTmdbKey().then((has) => (builtin = has));

	const form = settingsDraft({
		page: 'matching',
		initial: { key: '', matching: true },
		load: () =>
			$settings ? { key: $settings.tmdb_api_key, matching: $settings.tmdb_matching } : undefined
	});
	const draft = $derived(form.value);

	const personal = $derived(!!$settings?.tmdb_api_key);
	const removing = $derived(personal && !draft.key.trim());

	let editing = $state(false);
	let keyShown = $state(false);
	$effect(() => {
		if (!form.open) return;
		editing = !builtin && !untrack(() => personal);
		keyShown = false;
	});

	async function save() {
		if (!(await saveShowMatching(draft.key, draft.matching))) return;
		form.close();
	}

	function restoreDefault() {
		const d = $defaultSettings;
		if (d) form.value = { key: d.tmdb_api_key, matching: d.tmdb_matching };
	}
</script>

<SettingsPage
	title="Show matching"
	{form}
	onsave={save}
	restore={{
		label: 'Reset Show Matching Settings',
		title: 'Turn automatic matching back on and clear your personal API key.',
		run: restoreDefault
	}}
>
	<div class="body">
		<div class="matching">
			<label class="toggle-switch">
				Automatically match shows and films
				<input
					type="checkbox"
					role="switch"
					bind:checked={draft.matching}
					aria-describedby="matching-about matching-sent"
				/>
			</label>
			<div id="matching-about" class="hint">
				<p>Yomine uses TMDB to identify shows, episodes and films from file names.</p>
				<p>
					It checks files you open, unmatched files at startup and other episodes in the same
					folders.
				</p>
			</div>
		</div>

		<div class="callout shared">
			<span class="shield"><Icon name="shield" size={22} /></span>
			<SettingsSection title="What's shared with TMDB">
				<div id="matching-sent" class="hint">
					<p>
						Automatic matching sends only the title and year from a file's name or its show's
						folder, never the full file name or folder path.
					</p>
					<p>Manual searches send what you type, even when automatic matching is off.</p>
				</div>
			</SettingsSection>
		</div>

		<hr />

		<SettingsSection title="TMDB access">
			<div class="source">
				{#if personal || builtin}
					<span class="ok"><Icon name="check-circle" size={18} /></span>
					{personal ? 'Using your personal API key' : "Using Yomine's built-in API key"}
				{:else}
					<span class="missing">
						⚠ This build has no built-in API key. Add your own to match shows and films.
					</span>
				{/if}
				{#if personal && builtin}
					<button
						type="button"
						class="btn-secondary btn-sm push-right"
						onclick={() => (draft.key = removing ? form.saved.key : '')}
						>{removing ? 'Keep personal key' : 'Use built-in key'}</button
					>
				{/if}
			</div>
			<p class="hint" role="status" hidden={!removing}>
				{#if removing}
					{builtin
						? "Yomine's built-in key takes over when you save settings."
						: 'Your personal key is removed when you save settings.'}
				{/if}
			</p>
			<details bind:open={editing}>
				<summary>
					<Icon name={editing ? 'down' : 'right'} />
					{personal ? 'Edit personal API key' : 'Use a personal API key'}
				</summary>
				<div class="key">
					<div class="key-input">
						<input
							type={keyShown ? 'text' : 'password'}
							aria-label="Personal TMDB API key"
							placeholder="Enter your TMDB API key"
							autocomplete="off"
							spellcheck="false"
							aria-describedby="tmdb-key-help"
							bind:value={draft.key}
						/>
						<button
							type="button"
							class="btn-icon btn-sm"
							aria-label={keyShown ? 'Hide key' : 'Show key'}
							title={keyShown ? 'Hide key' : 'Show key'}
							onclick={() => (keyShown = !keyShown)}
							><Icon name={keyShown ? 'eye-off' : 'eye'} /></button
						>
					</div>
					<div id="tmdb-key-help" class="hint">
						{#if !removing}
							<p>
								{personal ? 'Changes take' : 'Your personal key takes'} effect when you save settings.
							</p>
						{/if}
						<p>
							<button
								type="button"
								class="btn-link"
								onclick={() => openExternal('https://www.themoviedb.org/settings/api')}
								>Get a key on TMDB ↗</button
							>. Use the API Key, not the Read Access Token.
						</p>
					</div>
				</div>
			</details>
		</SettingsSection>
	</div>
</SettingsPage>

<style>
	.body {
		display: grid;
		gap: 1rem;
		padding: 0.25rem 1rem;
	}
	p {
		margin: 0;
	}
	.hint p + p {
		margin-top: 0.2rem;
	}
	.matching {
		display: grid;
		gap: 0.3rem;
	}
	.matching .toggle-switch {
		justify-content: space-between;
		gap: 1rem;
		font-weight: 600;
		white-space: normal;
	}
	.shared {
		align-items: flex-start;
		padding: 0.75rem 0.9rem;
		background: color-mix(in srgb, var(--accent) 7%, transparent);
		border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
	}
	.shield {
		color: var(--accent-text);
	}
	hr {
		width: 100%;
		margin: 0;
		border: none;
		border-top: 1px solid var(--hairline);
	}
	.source {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		min-height: 1.6rem;
		font-size: 0.875rem;
	}
	.ok {
		color: var(--status-ok);
	}
	.missing {
		color: var(--warning);
	}
	summary {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		width: fit-content;
		font-size: 0.875rem;
		color: var(--accent-text);
		list-style: none;
		cursor: pointer;
	}
	summary:hover {
		text-decoration: underline;
	}
	.key {
		display: grid;
		gap: 0.4rem;
		padding-top: 0.5rem;
	}
	.key-input {
		position: relative;
	}
	.key-input input {
		width: 100%;
		padding-right: 2.4rem;
	}
	/* WebView2 adds its own reveal button to password fields. */
	.key-input input::-ms-reveal {
		display: none;
	}
	.key-input button {
		position: absolute;
		top: 50%;
		right: 0.3rem;
		transform: translateY(-50%);
	}
</style>
