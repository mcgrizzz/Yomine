<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { SettingsForm } from '$lib/settingsDraft.svelte';
	import { keepClear } from '$lib/placement';
	import { setSettingsClose } from '$lib/stores/modals';
	import Icon from '$lib/components/shared/Icon.svelte';

	interface Props {
		title: string;
		form: SettingsForm;
		onback?: () => void;
		onsave?: () => void;
		submits?: string;
		oncancel?: () => void;
		restore?: { label: string; title: string; run: () => void };
		invalid?: boolean;
		problem?: string | null;
		busy?: boolean;
		saveLabel?: string;
		note?: Snippet;
		buttons?: Snippet;
		children: Snippet;
	}

	let {
		title,
		form,
		onback,
		onsave,
		submits,
		oncancel = form.revert,
		restore,
		invalid = false,
		problem = null,
		busy = false,
		saveLabel = 'Save Settings',
		note,
		buttons,
		children
	}: Props = $props();

	const headingId = $props.id();

	$effect(() => {
		if (form.open) return setSettingsClose(() => busy || form.request());
	});
</script>

{#if form.open}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
	<section aria-labelledby={headingId} onclick={form.disarm}>
		<header>
			{#if onback}
				<button class="btn-ghost btn-sm" onclick={onback}><Icon name="left" />Back</button>
			{/if}
			<h2 id={headingId} {title}>{title}</h2>
		</header>
		<div class="content">{@render children()}</div>
		{@render note?.()}
		<hr />
		<div class="status" role="status">
			{#if form.armed}⚠ Unsaved changes — dismiss again to discard{:else if problem}⚠ {problem}{:else if form.dirty}⚠
				Settings have been modified{/if}
		</div>
		<footer use:keepClear>
			<button
				class="btn-primary"
				type={submits ? 'submit' : 'button'}
				form={submits}
				disabled={!form.dirty || invalid || busy}
				onclick={submits ? undefined : onsave}>{saveLabel}</button
			>
			<button class="btn-ghost" disabled={!form.dirty || busy} onclick={oncancel}
				>Discard Changes</button
			>
			<div class="end">
				{@render buttons?.()}
				{#if restore}
					<button class="btn-ghost" disabled={busy} title={restore.title} onclick={restore.run}
						>{restore.label}</button
					>
				{/if}
			</div>
		</footer>
	</section>
{/if}

<style>
	section {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 0.6rem;
		min-height: 0;
		padding-bottom: 0.75rem;
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 3.1rem;
		padding: 0.4rem 0.6rem 0.4rem 1rem;
		border-bottom: 1px solid var(--border);
	}
	h2 {
		margin: 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.95rem;
		color: var(--text);
	}
	.content {
		flex: 1 1 auto;
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		overflow-y: auto;
		min-height: 0;
	}
	hr {
		border: none;
		border-top: 1px solid var(--border);
		margin: 0 1rem;
	}
	.status {
		min-height: 1.2rem;
		padding: 0 1rem;
		font-size: 0.85rem;
		color: var(--warning);
	}
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		padding: 0 1rem;
	}
	.end {
		display: flex;
		gap: 0.5rem;
		margin-left: auto;
	}
</style>
