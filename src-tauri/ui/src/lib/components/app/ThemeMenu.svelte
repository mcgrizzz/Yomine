<script lang="ts">
	import { openThemes, setDarkMode, setPreferredTheme, settings, userThemes } from '$lib/stores';
	import { allThemes, resolveTheme, type TokenName } from '$lib/themes';
	import Icon from '$lib/components/shared/Icon.svelte';
	import Popover from '$lib/components/shared/Popover.svelte';
	import Segmented from '$lib/components/shared/Segmented.svelte';

	const SWATCHES: TokenName[] = ['bg', 'accent', 'text'];

	const isDark = $derived($settings?.dark_mode ?? true);
	const themes = $derived(allThemes($userThemes).filter((t) => t.dark === isDark));
	const active = $derived(resolveTheme($settings, $userThemes).id);
</script>

<Popover label="Theme" title="Theme" kind="btn-icon" menu>
	{#snippet trigger()}<Icon name={isDark ? 'moon' : 'sun'} size={16} />{/snippet}
	{#snippet children(close)}
		<div class="mode">
			<Segmented
				label="Mode"
				value={isDark ? 'dark' : 'light'}
				options={[
					{ value: 'dark', label: 'Dark' },
					{ value: 'light', label: 'Light' }
				]}
				onchange={(mode) => void setDarkMode(mode === 'dark')}
			/>
		</div>
		<div class="themes" role="group" aria-label={isDark ? 'Dark themes' : 'Light themes'}>
			{#each themes as theme (theme.id)}
				<button
					class="pop-item"
					aria-pressed={theme.id === active}
					onclick={() => void setPreferredTheme(isDark ? 'dark' : 'light', theme.id)}
				>
					<span class="swatches" aria-hidden="true">
						{#each SWATCHES as token (token)}<span style:background={theme.colors[token]}
							></span>{/each}
					</span>
					<span class="truncate">{theme.label}</span>
					{#if theme.id === active}<span class="mark"><Icon name="check" size={14} /></span>{/if}
				</button>
			{/each}
		</div>
		<div class="pop-sep"></div>
		<button class="pop-item customize" onclick={() => (close(), void openThemes())}
			>Customize themes…</button
		>
	{/snippet}
</Popover>

<style>
	.mode {
		display: grid;
		padding: 0.25rem 0.25rem 0.5rem;
	}
	.mode > :global([role='radiogroup']) {
		display: grid;
		grid-template-columns: 1fr 1fr;
	}
	.themes {
		width: 15rem;
		max-height: 19rem;
		overflow-y: auto;
	}
	.swatches {
		display: inline-flex;
		flex-shrink: 0;
		gap: 3px;
	}
	.swatches span {
		width: 0.7rem;
		height: 0.7rem;
		border-radius: 50%;
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text) 30%, transparent);
	}
	.mark {
		margin-left: auto;
		color: var(--accent-text);
	}
	.customize {
		color: var(--quiet);
	}
</style>
