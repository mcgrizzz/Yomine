<script lang="ts" generics="T extends string">
	import Icon, { type IconName } from './Icon.svelte';

	let {
		label,
		options,
		value,
		disabled = false,
		onchange
	}: {
		label: string;
		options: {
			value: T;
			label: string;
			icon?: IconName;
			title?: string;
			disabled?: boolean;
		}[];
		value: T;
		disabled?: boolean;
		onchange: (value: T) => void;
	} = $props();
</script>

<div role="radiogroup" aria-label={label}>
	{#each options as option (option.value)}
		<button
			type="button"
			role="radio"
			aria-checked={option.value === value}
			class:icon={option.icon}
			aria-label={option.icon && option.label}
			title={option.title ?? (option.icon && option.label)}
			disabled={disabled || option.disabled}
			onclick={() => option.value !== value && onchange(option.value)}
			>{#if option.icon}<Icon name={option.icon} size={16} />{:else}{option.label}{/if}</button
		>
	{/each}
</div>

<style>
	div {
		display: inline-flex;
		flex-shrink: 0;
		gap: 2px;
		padding: 3px;
		background: var(--bg-deep);
		border-radius: var(--radius-soft);
	}
	button {
		padding: 0.15rem 0.7rem;
		font-size: 0.8rem;
		white-space: nowrap;
		color: var(--quiet);
		background: none;
		border: none;
		border-radius: 6px;
		transition:
			background-color 0.12s,
			color 0.12s;
	}
	.icon {
		display: grid;
		place-items: center;
		height: calc(2rem - 6px);
	}
	button:hover:not(:disabled) {
		color: var(--text);
		background: color-mix(in srgb, var(--bg-raised) 45%, transparent);
	}
	button[aria-checked='true'],
	button[aria-checked='true']:hover:not(:disabled) {
		font-weight: 600;
		color: var(--text);
		background: var(--bg-raised);
		box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
	}
</style>
