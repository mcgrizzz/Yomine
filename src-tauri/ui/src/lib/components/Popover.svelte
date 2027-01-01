<script lang="ts">
	import { tick, type Snippet } from 'svelte';
	import { onEscape } from '$lib/dismiss';
	import { place } from '$lib/placement';
	import Icon, { type IconName } from './Icon.svelte';

	let {
		label,
		icon,
		trigger,
		title,
		kind = 'btn-ghost',
		align = 'right',
		menu = false,
		disabled = false,
		open = $bindable(false),
		children
	}: {
		label: string;
		icon?: IconName;
		/** What the button shows, when the label alone won't do. */
		trigger?: Snippet;
		title?: string;
		kind?: string;
		align?: 'left' | 'right';
		/** A list of `.pop-item`s, which the arrow keys move through. */
		menu?: boolean;
		disabled?: boolean;
		open?: boolean;
		children: Snippet<[close: () => void]>;
	} = $props();

	let root = $state<HTMLElement | null>(null);
	let button = $state<HTMLButtonElement | null>(null);
	let panel = $state<HTMLElement | null>(null);
	let width = $state(0);
	let height = $state(0);

	const at = $derived(
		open && button && width
			? place(button.getBoundingClientRect(), { width, height }, align)
			: undefined
	);

	function close() {
		open = false;
	}

	function closeFromInside() {
		if (panel?.contains(document.activeElement)) button?.focus();
		close();
	}

	$effect(() => {
		if (!open) return;
		return onEscape(() => {
			close();
			button?.focus();
		});
	});

	const outside = (target: EventTarget | null) => !root?.contains(target as Node);

	const controls = () => [
		...(panel?.querySelectorAll<HTMLElement>(
			'button:not(:disabled), input:not(:disabled), select:not(:disabled)'
		) ?? [])
	];

	export async function openFocused(): Promise<void> {
		open = true;
		await tick();
		controls()[0]?.focus();
	}

	function onclick(e: MouseEvent) {
		// A click from Enter or Space has no mouse detail; the keyboard moves into the panel.
		if (!open && e.detail === 0) void openFocused();
		else open = !open;
	}

	function onpanelkeydown(e: KeyboardEvent) {
		if (!menu) return;
		const list = controls();
		const now = list.indexOf(document.activeElement as HTMLElement);
		const to = { ArrowDown: now + 1, ArrowUp: now < 0 ? -1 : now - 1, Home: 0, End: -1 }[e.key];
		if (to === undefined) return;
		e.preventDefault();
		list[(to + list.length) % list.length]?.focus();
	}
</script>

<svelte:window
	onpointerdown={(e) => open && outside(e.target) && close()}
	onscrollcapture={(e) => open && !panel?.contains(e.target as Node) && close()}
	onresize={close}
/>

<span
	class="root"
	bind:this={root}
	onfocusout={(e) => e.relatedTarget && outside(e.relatedTarget) && close()}
>
	<button
		type="button"
		class={kind}
		bind:this={button}
		{disabled}
		{title}
		aria-label={trigger ? label : undefined}
		aria-expanded={open}
		{onclick}
		onkeydown={(e) => {
			if (e.key !== 'ArrowDown') return;
			e.preventDefault();
			void openFocused();
		}}
		>{#if trigger}{@render trigger()}{:else}
			{#if icon}<Icon name={icon} />{/if}{label}
			<span class="caret"><Icon name="down" size={13} /></span>
		{/if}</button
	>
	{#if open}
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -- keys move between its items. -->
		<div
			class="pop-surface panel"
			class:roomy={!menu}
			role="group"
			aria-label={label}
			bind:this={panel}
			bind:offsetWidth={width}
			bind:offsetHeight={height}
			style:left="{at?.left ?? 0}px"
			style:top={at?.top === undefined ? undefined : `${at.top}px`}
			style:bottom={at?.bottom === undefined ? undefined : `${at.bottom}px`}
			style:max-height={at && `${at.maxHeight}px`}
			onkeydown={onpanelkeydown}
		>
			{@render children(closeFromInside)}
		</div>
	{/if}
</span>

<style>
	.root {
		display: inline-flex;
		flex-shrink: 0;
	}
	.caret {
		opacity: 0.7;
	}
	.panel {
		position: fixed;
		z-index: var(--z-popover);
		width: max-content;
		min-width: 10rem;
		max-width: min(26rem, calc(100% - 1rem));
		overflow-y: auto;
		overscroll-behavior: contain;
		animation: appear 0.12s ease-out;
	}
	.roomy {
		padding: 0.9rem 1rem;
	}
	@keyframes appear {
		from {
			opacity: 0;
		}
	}
</style>
