<script lang="ts">
	import { untrack } from 'svelte';
	import { settingsDraft } from '$lib/settingsDraft.svelte';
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

	let ownKey = $state(false);
	$effect(() => {
		if (form.open) untrack(() => (ownKey = !!$settings?.tmdb_api_key));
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
		title: 'Turn automatic matching back on and clear your own API key.',
		run: restoreDefault
	}}
>
	<div class="body">
		<SettingsSection title="Automatic matching">
			<label class="check">
				<input type="checkbox" bind:checked={draft.matching} aria-describedby="matching-sent" />
				Automatically match shows and films
			</label>
			<p class="hint">
				Yomine reads the title from a file's name and looks it up on TMDB, to name its show or film
				and episode.
			</p>
			<p id="matching-sent" class="hint">
				Only that title, and a year from the file's name or its show's folder, is sent to TMDB, not
				the whole file name or folder. This covers files you open, earlier files not matched yet
				when Yomine starts, and other episodes found in the same folders. Searching for a match
				yourself sends what you type, even with this off.
			</p>
		</SettingsSection>

		<SettingsSection title="TMDB access">
			<p class="hint">
				{#if $settings?.tmdb_api_key}
					Using your own API key.
				{:else if builtin}
					Using Yomine's built-in API key.
				{:else}
					This build has no built-in API key. Add your own to match shows and films.
				{/if}
			</p>
			<details bind:open={ownKey}>
				<summary>Use your own API key</summary>
				<div class="own-key">
					<label for="tmdb-key">API key</label>
					<input
						id="tmdb-key"
						type="password"
						autocomplete="off"
						spellcheck="false"
						aria-describedby="tmdb-key-help"
						bind:value={draft.key}
					/>
					<div id="tmdb-key-help" class="hint help">
						<p>
							<button
								type="button"
								class="btn-link"
								onclick={() => openExternal('https://www.themoviedb.org/settings/api')}
								>Get a key on TMDB ↗</button
							>. Use the API Key, not the Read Access Token.
						</p>
						{#if builtin}
							<p>Clear the field and save to go back to the built-in key.</p>
						{/if}
					</div>
				</div>
			</details>
		</SettingsSection>
	</div>
</SettingsPage>

<style>
	.body {
		display: grid;
		gap: 1.25rem;
		padding: 0 1rem;
	}
	p {
		margin: 0;
	}
	.check {
		justify-self: start;
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}
	summary {
		cursor: pointer;
		font-size: 0.85rem;
	}
	.own-key {
		display: grid;
		grid-template-columns: 5rem minmax(0, 22rem);
		align-items: center;
		gap: 0.4rem 0.9rem;
		margin-top: 0.6rem;
		padding-left: 1rem;
	}
	.own-key .help {
		display: grid;
		gap: 0.2rem;
		grid-column: 2;
	}
	@media (max-width: 640px) {
		.own-key {
			grid-template-columns: minmax(0, 1fr);
		}
		.own-key .help {
			grid-column: 1;
		}
	}
</style>
