<script lang="ts">
	import {
		asbContext,
		autoCountdown,
		autoMode,
		autoMinedBefore,
		autoReview,
		miningMode,
		openActiveTab,
		playerBusy,
		playerStatus,
		queuedCount,
		settings
	} from '$lib/stores';
	import AutoModeControl from '$lib/components/auto/AutoModeControl.svelte';
	import FollowToggle from './FollowToggle.svelte';

	const following = $derived($settings?.asbplayer_follow_active_tab ?? true);
	const opensItself = $derived($miningMode === 'asbplayer' && following);
	const waiting = $derived(
		opensItself
			? 'Waiting for a browser video with subtitles…'
			: 'Play a video in the browser to mine from it here'
	);
	const note = $derived.by(() => {
		if (!$asbContext.active_has_subtitles) return 'No subtitles in asbplayer yet';
		if (!$asbContext.loaded_is_active) {
			if ($autoMode === 'off') return '';
			if ($playerBusy) return 'Not opened while cards are being mined';
			if ($queuedCount > 0) return 'Not opened: your picks in the open file aren’t mined yet';
			return opensItself ? '' : "Not open in Yomine, so auto mode won't touch it";
		}
		if ($autoCountdown !== null)
			return `Mining it in ${$autoCountdown}… Pick Off or Review to stop.`;
		if ($autoReview) return 'Its picks are ready to review';
		return $autoMinedBefore !== null ? 'You mined it before. Open it to decide.' : '';
	});
</script>

{#if $playerStatus.ws_clients > 0}
	{#if $asbContext.has_active_tab}
		<div class="callout live" role="region" aria-label="Browser video">
			<span class="status-dot"></span>
			<span class="lead">Playing in browser</span>
			<span class="what truncate" title={$asbContext.active_title}
				>{$asbContext.active_title?.trim() || 'Untitled video'}</span
			>
			<span class="note truncate" role="status" title={note}>{note}</span>
			<button class="btn-secondary btn-sm" onclick={() => void openActiveTab()}>Open</button>
			<AutoModeControl video={$asbContext.active_media_id} />
			<FollowToggle />
		</div>
	{:else}
		<div class="idle" role="region" aria-label="Browser video">
			<span class="status-dot"></span>
			<span>asbplayer connected</span>
			<span class="what truncate">{waiting}</span>
			<FollowToggle />
		</div>
	{/if}
{/if}

<style>
	.live {
		flex-shrink: 0;
		margin-bottom: 0.75rem;
		padding-right: 0.9rem;
		background: color-mix(in srgb, var(--success) 9%, var(--bg));
	}
	.idle {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		gap: 0.75rem;
		margin-bottom: 0.6rem;
		padding: 0 0.9rem;
		font-size: 0.8rem;
		color: var(--quiet);
	}
	.idle :global(.toggle-switch) {
		font-size: inherit;
	}
	.status-dot {
		background: var(--status-ok);
	}
	.live .status-dot {
		animation: pulse 2s ease-in-out infinite;
	}
	.lead {
		flex-shrink: 0;
		font-weight: 600;
	}
	.what {
		flex: 1;
		min-width: 4rem;
	}
	.note {
		font-size: 0.8rem;
		color: var(--quiet);
	}
	@keyframes pulse {
		50% {
			box-shadow: 0 0 0 4px color-mix(in srgb, var(--status-ok) 25%, transparent);
		}
	}
</style>
