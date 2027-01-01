<script lang="ts">
	import type { Snippet } from 'svelte';
	import { clickAction, type HarvestVideo } from '$lib/library';
	import { pickedVideos, pickVideos, titleLanguage, tray } from '$lib/stores';
	import Icon from './Icon.svelte';
	import Tick from './Tick.svelte';

	let {
		list,
		title,
		lang = $titleLanguage,
		secondary = null,
		videos,
		progress,
		short = null,
		mined = 0,
		pending = false,
		opens,
		onopen,
		art
	}: {
		list: boolean;
		title: string;
		lang?: string;
		secondary?: string | null;
		videos: HarvestVideo[];
		progress: string;
		/** What a small tile says instead of `progress`. */
		short?: string | null;
		/** The mined part of it, from 0 to 1. */
		mined?: number;
		pending?: boolean;
		opens: string;
		onopen: () => void;
		art: Snippet;
	} = $props();

	const picked = $derived(videos.filter((v) => $pickedVideos.has(v.path)).length);
	const action = $derived(clickAction(videos.length, picked, pending));

	let card = $state<HTMLElement | null>(null);
	let clickedHere = false;
	let before: HarvestVideo[] = [];
	function onclick(e: MouseEvent) {
		if ((e.target as HTMLElement).closest('button, input')) return;
		if (e.detail > 1 || !action) return;
		if (action === 'open') return onopen();
		before = videos.filter((v) => $pickedVideos.has(v.path));
		pickVideos(videos, action === 'select');
	}
	/** The first click of the two changed the selection, unless it closed a menu over this card. */
	function ondblclick(e: MouseEvent) {
		if (!clickedHere || (e.target as HTMLElement).closest('button, input')) return;
		if (action && action !== 'open') {
			pickVideos(videos, false);
			pickVideos(before, true);
		}
		onopen();
	}
	const hint = $derived(
		!action
			? 'Its files are still being listed'
			: action === 'open'
				? 'Nothing in it can be harvested. Click to open it.'
				: 'Click to select it for a harvest, double-click to open it'
	);
</script>

{#snippet tick()}
	<Tick
		label={pending
			? 'Its files are still being listed'
			: videos.length === 0
				? 'Nothing in it can be harvested'
				: `Harvest ${title}`}
		on={picked}
		of={videos.length}
		onchange={(on) => pickVideos(videos, on)}
	/>
{/snippet}

{#snippet name()}
	<button
		class="title truncate"
		title={[title, secondary].filter(Boolean).join('\n')}
		onclick={onopen}><span {lang}>{title}</span></button
	>
{/snippet}
{#snippet opener()}
	<button class="btn-ghost btn-sm open" title={opens} aria-label="Open {title}" onclick={onopen}
		><span class="word">{opens}</span><Icon name="right" size={14} /></button
	>
{/snippet}

<svelte:window
	onclickcapture={(e) => e.detail === 1 && (clickedHere = !!card?.contains(e.target as Node))}
/>

<!-- svelte-ignore a11y_click_events_have_key_events -- its checkbox and buttons do the same. -->
{#if list}
	<div
		class="row"
		class:picked={picked > 0}
		class:pending
		role="presentation"
		bind:this={card}
		title={hint}
		{onclick}
		{ondblclick}
	>
		{@render tick()}
		{@render name()}
		<span class="secondary truncate">{secondary ?? ''}</span>
		<span class="progress truncate">{progress}</span>
		{@render opener()}
	</div>
{:else}
	<div
		class="tile"
		class:picked={picked > 0}
		class:choosing={$tray.length > 0}
		class:pending
		role="presentation"
		bind:this={card}
		{onclick}
		{ondblclick}
	>
		<span class="art" title={hint}>
			{@render art()}
			{#if mined > 0}
				<span class="bar" aria-hidden="true"><span style:width="{mined * 100}%"></span></span>
			{/if}
		</span>
		{@render name()}
		<span class="foot">
			<span class="progress truncate" title={progress}
				>{#if short}<span class="short">{short}</span>{/if}<span class:full={short}>{progress}</span
				></span
			>
			{@render opener()}
		</span>
		{#if videos.length > 0}<span class="tick">{@render tick()}</span>{/if}
	</div>
{/if}

<style>
	.tile,
	.row {
		min-width: 0;
		cursor: pointer;
		user-select: none;
	}
	.pending {
		cursor: progress;
	}
	.title {
		padding: 0;
		font-size: 0.9rem;
		font-weight: 600;
		text-align: left;
		background: none;
		border: none;
		border-radius: var(--radius-sm);
	}
	.title:hover:not(:disabled) {
		color: var(--accent-text);
		background: none;
	}
	.progress,
	.secondary {
		font-size: 0.75rem;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
	}
	.pending .progress {
		animation: breathe 1.4s ease-in-out infinite;
	}
	.tile {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-content: start;
		container-type: inline-size;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		min-width: 0;
	}
	.foot .progress {
		flex: 1;
	}
	.open {
		padding-inline: 0.15rem;
	}
	.tile .word,
	.short {
		display: none;
	}
	@container (max-width: 9.5rem) {
		.short {
			display: inline;
		}
		.full {
			display: none;
		}
	}
	@container (min-width: 13.5rem) {
		.tile .word {
			display: inline;
		}
		.tile .open {
			padding-inline: 0.55rem 0.3rem;
		}
	}
	.tile .title {
		margin-right: var(--beside-title, 0);
	}
	.art {
		position: relative;
		display: block;
		width: 100%;
		aspect-ratio: 2 / 3;
		overflow: hidden;
		margin-bottom: 0.5rem;
		background: linear-gradient(
			155deg,
			color-mix(in srgb, var(--accent) 16%, var(--bg-raised)),
			var(--bg-panel)
		);
		border-radius: 10px;
		transition:
			box-shadow 0.15s,
			transform 0.15s;
	}
	.tile:hover .art {
		box-shadow:
			0 0 0 2px color-mix(in srgb, var(--text) 28%, transparent),
			0 8px 20px rgba(0, 0, 0, 0.28);
		transform: translateY(-2px);
	}
	.tile.picked .art {
		box-shadow:
			0 0 0 2px var(--bg),
			0 0 0 4px var(--accent-fill);
	}
	.bar {
		position: absolute;
		inset: auto 0 0;
		height: 4px;
		background: rgba(0, 0, 0, 0.45);
	}
	.bar span {
		display: block;
		height: 100%;
		background: var(--success);
	}
	.tick {
		position: absolute;
		top: 0.5rem;
		left: 0.5rem;
		display: grid;
		padding: 0.3rem;
		background: color-mix(in srgb, var(--bg-panel) 88%, transparent);
		border-radius: var(--radius-soft);
		opacity: 0;
		transition: opacity 0.12s;
	}
	.tile:hover .tick,
	.tile:focus-within .tick,
	.choosing .tick,
	.picked .tick {
		opacity: 1;
	}
	.row {
		display: grid;
		grid-template-columns: 1.1rem minmax(0, 3fr) minmax(0, 2fr) 11rem 6rem;
		align-items: center;
		gap: 1rem;
		padding: 0.3rem 0.6rem;
		border-radius: var(--radius-soft);
	}
	.row:hover {
		background: color-mix(in srgb, var(--hover) 60%, transparent);
	}
	.row.picked {
		background: color-mix(in srgb, var(--accent) 12%, transparent);
	}
	.row .title {
		justify-self: start;
		max-width: 100%;
	}
	.row .progress {
		text-align: right;
	}
	.row .open {
		justify-self: end;
		padding-inline: 0.55rem;
	}
	@keyframes breathe {
		50% {
			opacity: 0.45;
		}
	}
</style>
