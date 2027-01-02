<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onEscape } from '$lib/dismiss';
	import { keepClear } from '$lib/placement';
	import Icon from './Icon.svelte';

	interface Props {
		title: string;
		width: string;
		/** Percent, not vh: vh ignores the root `zoom` the Appearance scale applies. */
		maxHeight?: string;
		height?: string;
		hidden?: boolean;
		onclose: () => void;
		open?: boolean;
		flush?: boolean;
		dismissible?: boolean;
		oninteract?: () => void;
		actions?: Snippet;
		footer?: Snippet;
		children: Snippet;
	}

	let {
		title,
		width,
		maxHeight = '85%',
		height,
		hidden = false,
		onclose,
		open = true,
		flush = false,
		dismissible = true,
		oninteract,
		actions,
		footer,
		children
	}: Props = $props();

	const headingId = $props.id();
	const FOCUSABLE =
		'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

	let dialog = $state<HTMLDivElement | null>(null);

	$effect(() => {
		if (!open || hidden) return;
		return onEscape(() => dismissible && onclose());
	});

	$effect(() => {
		if (!open || !dialog || hidden) return;
		const invoker = document.activeElement;
		dialog.focus();
		return () => {
			if (invoker instanceof HTMLElement && invoker.isConnected) invoker.focus();
		};
	});

	// A click fires on the common ancestor of press and release, so a drag that
	// starts inside the dialog and ends on the backdrop would otherwise dismiss it.
	let pressedBackdrop = false;

	function onmousedown(e: MouseEvent) {
		pressedBackdrop = e.target === e.currentTarget;
	}

	function onclick(e: MouseEvent) {
		if (e.target === e.currentTarget && pressedBackdrop) onclose();
		else oninteract?.();
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.key !== 'Tab' || !dialog) return;
		const stops = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
			(el) => el.offsetParent !== null
		);
		if (stops.length === 0) return;
		const first = stops[0];
		const last = stops[stops.length - 1];
		const active = document.activeElement;
		if (e.shiftKey && (active === first || active === dialog)) {
			e.preventDefault();
			last.focus();
		} else if (!e.shiftKey && active === last) {
			e.preventDefault();
			first.focus();
		}
	}
</script>

{#snippet dialogBox()}
	<div
		class="dialog"
		class:flush
		role="dialog"
		aria-modal="true"
		aria-labelledby={headingId}
		tabindex="-1"
		bind:this={dialog}
		style:width
		style:max-height={maxHeight}
		style:height
	>
		<header>
			<h2 id={headingId} {title}>{title}</h2>
			{#if actions}
				<div class="head-actions">{@render actions()}</div>
			{/if}
			{#if dismissible}
				<button
					class="btn-icon"
					aria-label="Close"
					onclick={(e) => {
						e.stopPropagation();
						onclose();
					}}><Icon name="x" /></button
				>
			{/if}
		</header>
		<div class="content">{@render children()}</div>
		{#if footer}<div class="footer" use:keepClear>{@render footer()}</div>{/if}
	</div>
{/snippet}

{#if open}
	{#if dismissible}
		<div
			class="backdrop"
			class:hidden
			role="button"
			tabindex="-1"
			{onmousedown}
			{onclick}
			{onkeydown}
		>
			{@render dialogBox()}
		</div>
	{:else}
		<div class="backdrop" class:hidden>{@render dialogBox()}</div>
	{/if}
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		background: color-mix(in srgb, var(--bg-deep) 70%, transparent);
		z-index: var(--z-modal);
	}
	/* Not display: none, which would drop the content's scroll positions. */
	.backdrop.hidden {
		visibility: hidden;
	}
	.dialog {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		padding-bottom: 0.75rem;
		background: var(--bg-panel);
		border: 1px solid var(--border);
		border-radius: 12px;
		box-shadow: var(--shadow-modal);
	}
	.dialog:focus-visible {
		outline: none;
	}
	.dialog.flush {
		gap: 0;
		padding-bottom: 0;
	}
	.content {
		flex: 1 1 auto;
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		overflow-y: auto;
		min-height: 0;
	}
	.footer {
		display: flex;
		flex-direction: column;
		gap: inherit;
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.6rem;
		min-height: 3.1rem;
		padding: 0.4rem 0.6rem 0.4rem 1rem;
		border-bottom: 1px solid var(--border);
	}
	header h2 {
		margin: 0 auto 0 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 1.05rem;
		color: var(--accent-text);
	}
	.head-actions {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-left: auto;
	}
</style>
