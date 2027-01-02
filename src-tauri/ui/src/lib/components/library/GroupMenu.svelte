<script lang="ts">
	import { tick } from 'svelte';
	import { createGroup, setInGroup, settings } from '$lib/stores';
	import GroupNameForm from './GroupNameForm.svelte';
	import Icon from '$lib/components/shared/Icon.svelte';
	import Popover from '$lib/components/shared/Popover.svelte';
	import Tick from '$lib/components/shared/Tick.svelte';

	let {
		keys,
		what,
		selection = false,
		compact = false
	}: {
		keys: string[];
		what: string;
		/** Offers only to add, for a selection that groups can hold part of. */
		selection?: boolean;
		compact?: boolean;
	} = $props();

	const groups = $derived(
		($settings?.library_groups ?? []).map(({ id, name, items }) => ({
			id,
			name,
			held: keys.filter((key) => items.includes(key)).length
		}))
	);
	const inAny = $derived(groups.some((g) => g.held > 0));
	const noun = $derived(keys.length === 1 ? 'item' : 'items');

	let list = $state<HTMLElement | null>(null);

	async function createFromSelection(name: string) {
		await createGroup(name, keys);
		await tick();
		list?.lastElementChild?.scrollIntoView({ block: 'nearest' });
	}
</script>

{#snippet icon()}<span class="icon" class:on={inAny}><Icon name="groups" /></span>{/snippet}

<Popover
	label={selection ? 'Add to group' : compact ? `Groups for ${what}` : 'Groups'}
	title="Add {what} to a group"
	icon="groups"
	kind={`${compact ? 'btn-icon' : 'btn-ghost'} ${selection ? '' : 'btn-sm'}`}
	trigger={compact ? icon : undefined}
>
	{#snippet children()}
		<div class="menu">
			{#if selection}
				<span class="pop-label">New group with {keys.length} selected {noun}</span>
				<GroupNameForm action="Create" placeholder="Group name" onsave={createFromSelection} />
				{#if groups.length > 0}
					<div class="pop-sep"></div>
					<ul bind:this={list}>
						{#each groups as { id, name, held } (id)}
							{@const all = held === keys.length}
							<li>
								<button
									class="pop-item"
									class:all
									aria-disabled={all}
									title={all ? `Everything selected is in ${name}` : `Add ${what} to ${name}`}
									onclick={() => !all && void setInGroup(id, keys, true)}
								>
									<span class="sign"><Icon name={all ? 'check' : 'plus'} size={14} /></span>
									<span class="truncate">{name}</span>
									{#if held > 0}
										<span class="held">{all ? 'All in' : `${held}/${keys.length} in`}</span>
									{/if}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			{:else}
				{#if groups.length > 0}
					<ul>
						{#each groups as { id, name, held } (id)}
							<li>
								<label>
									<Tick
										label={name}
										on={held}
										of={keys.length}
										onchange={(on) => void setInGroup(id, keys, on)}
									/>
									<span class="truncate" title={name}>{name}</span>
								</label>
							</li>
						{/each}
					</ul>
				{/if}
				<GroupNameForm action="Create" onsave={(name) => createGroup(name, keys)} />
			{/if}
		</div>
	{/snippet}
</Popover>

<style>
	.menu {
		display: grid;
		gap: 0.6rem;
		width: 15rem;
	}
	ul {
		max-height: 14rem;
		overflow-y: auto;
		margin: -0.3rem -0.4rem 0;
		padding: 0;
		list-style: none;
	}
	label {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 2rem;
		padding: 0 0.4rem;
		font-size: 0.875rem;
		border-radius: var(--radius);
		cursor: pointer;
	}
	label:hover {
		background: var(--hover);
	}
	.pop-sep {
		margin: 0;
	}
	.pop-item {
		padding-inline: 0.4rem;
	}
	.pop-item.all {
		color: var(--quiet);
		cursor: default;
	}
	.pop-item.all:hover {
		background: none;
	}
	.sign {
		color: var(--quiet);
	}
	.all .sign {
		color: var(--accent);
	}
	.held {
		flex-shrink: 0;
		margin-left: auto;
		font-size: 0.75rem;
		color: var(--quiet);
		font-variant-numeric: tabular-nums;
	}
	.icon {
		display: grid;
	}
	.icon.on {
		color: var(--accent);
	}
</style>
