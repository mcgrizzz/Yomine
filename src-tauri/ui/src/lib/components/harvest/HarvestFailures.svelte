<script lang="ts">
	import { plural } from '$lib/plural';
	import {
		harvestStage,
		harvestUnmined,
		playerBusy,
		poolRemainder,
		poolUnread,
		retryUnread
	} from '$lib/stores';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';

	const count = $derived($poolUnread.length);
	const discardsPicks = $derived(
		($harvestStage !== 'review' || $poolRemainder) && $harvestUnmined > 0
	);
	const again = $derived(count === 1 ? 'Try it again' : 'Try them again');
</script>

{#if count > 0}
	<section aria-label="Videos not read">
		<div class="line">
			<strong>{count === 1 ? "1 video wasn't read" : `${count} videos weren't read`}</strong>
			{#if discardsPicks}
				<ConfirmButton
					class="btn-secondary btn-sm"
					armedClass="btn-secondary btn-sm btn-danger"
					disabled={$playerBusy}
					title="Starts a new harvest of {count === 1
						? 'it'
						: 'them'} and discards the picks not mined yet"
					confirm="Discard {plural($harvestUnmined, 'other pick')}?"
					onconfirm={() => void retryUnread()}>{again}</ConfirmButton
				>
			{:else}
				<button
					class="btn-secondary btn-sm"
					disabled={$playerBusy}
					onclick={() => void retryUnread()}>{again}</button
				>
			{/if}
		</div>
		<ul>
			{#each $poolUnread as { video, message } (video.path)}
				<li title={video.path}>
					<span lang="ja">{video.showTitle}</span>
					{video.label}: <span class="why">{message}</span>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	section {
		flex-shrink: 0;
		padding: 0.5rem 0.9rem;
		font-size: 0.85rem;
		background: color-mix(in srgb, var(--danger) 10%, transparent);
		border-radius: 12px;
	}
	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
	}
	ul {
		max-height: 6rem;
		overflow-y: auto;
		margin: 0.25rem 0 0;
		padding: 0;
		list-style: none;
	}
	li {
		overflow-wrap: anywhere;
	}
	.why {
		color: var(--danger);
	}
</style>
