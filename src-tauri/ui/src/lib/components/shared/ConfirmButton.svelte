<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import { onEscape } from '$lib/dismiss';

	let {
		confirm,
		onconfirm,
		class: kind = 'btn-ghost',
		armedClass = 'btn-secondary btn-danger',
		children,
		...rest
	}: HTMLButtonAttributes & {
		/** What the button says after the first click. */
		confirm: string;
		onconfirm: () => void;
		armedClass?: string;
		children: Snippet;
	} = $props();

	let button = $state<HTMLButtonElement | null>(null);
	let armed = $state(false);

	const disarm = () => (armed = false);

	$effect(() => {
		if (armed) return onEscape(disarm);
	});

	function onclick(e: MouseEvent) {
		// The second half of a double click isn't an answer.
		if (e.detail > 1) return;
		if (armed) onconfirm();
		armed = !armed;
	}
</script>

<!-- WebKit doesn't focus a clicked button, so losing focus alone wouldn't disarm it. -->
<svelte:window onpointerdown={(e) => !button?.contains(e.target as Node) && disarm()} />

<button
	type="button"
	{...rest}
	class={armed ? armedClass : kind}
	aria-label={armed ? undefined : rest['aria-label']}
	bind:this={button}
	{onclick}
	onkeydown={(e) => e.repeat && e.key === 'Enter' && e.preventDefault()}
	onblur={disarm}
	>{#if armed}{confirm}{:else}{@render children()}{/if}</button
>
