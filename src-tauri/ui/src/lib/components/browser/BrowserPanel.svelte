<script lang="ts">
	import { getAsbplayerMedia, type BoundMedia } from '$lib/ipc';
	import {
		asbContext,
		loadFromAsbplayer,
		miningMode,
		openActiveTab,
		openAsbplayerModal,
		openSettings,
		playerStatus,
		settings
	} from '$lib/stores';
	import FollowToggle from './FollowToggle.svelte';

	let { onclose }: { onclose: () => void } = $props();

	let tabs = $state<BoundMedia[] | null>(null);
	let problem = $state<string | null>(null);
	const connected = $derived($playerStatus.ws_clients > 0);
	const several = $derived(tabs?.some((t) => t.loaded_subtitles.length > 1) ?? false);

	const playing = $derived(JSON.stringify([connected, $asbContext]));
	$effect(() => {
		void playing;
		if (!connected) return void (tabs = null);
		let current = true;
		getAsbplayerMedia().then(
			(found) => current && ((tabs = found), (problem = null)),
			(err) => current && ((tabs = []), (problem = String(err)))
		);
		return () => (current = false);
	});

	function open(tab: BoundMedia) {
		onclose();
		const onlyActive = tab.active && tabs?.filter((t) => t.active).length === 1;
		void (onlyActive ? openActiveTab() : loadFromAsbplayer(tab, null));
	}
	function run(action: () => void) {
		onclose();
		action();
	}

	const server = $derived.by(() => {
		const { server_state: state, server_error: error } = $playerStatus;
		if (state === 'error') return `Yomine's WebSocket server failed: ${error ?? 'unknown error'}`;
		if (state === 'running') return 'Waiting for asbplayer to connect';
		return state === 'starting'
			? "Yomine's WebSocket server is starting…"
			: "Yomine's WebSocket server is stopped";
	});
</script>

<div class="browser">
	<p class="state">
		<span class="status-dot" class:on={connected}></span>
		{connected ? 'asbplayer is connected' : server}
	</p>
	{#if !connected}
		<p class="note">
			Set asbplayer's WebSocket server to
			<code>ws://127.0.0.1:{$settings?.websocket_settings.port ?? ''}</code> to mine from browser videos.
		</p>
		<button class="btn-ghost btn-sm" onclick={() => run(() => openSettings('websocket'))}
			>WebSocket settings…</button
		>
	{:else if problem}
		<p class="note bad">{problem}</p>
	{:else if tabs === null}
		<p class="note">Looking for browser videos…</p>
	{:else if tabs.length === 0}
		<p class="note">No browser video yet. Play one in a tab asbplayer is bound to.</p>
	{:else}
		<ul>
			{#each tabs as tab (tab.id)}
				{@const ready = tab.loaded_subtitles.length > 0}
				<li>
					<span class="about">
						<span class="truncate" title={tab.title}>{tab.title?.trim() || 'Untitled video'}</span>
						<span class="note"
							>{tab.active ? 'Active tab' : 'Background tab'}{ready
								? ''
								: ' · no subtitles loaded in asbplayer'}</span
						>
					</span>
					<button
						class="btn-secondary btn-sm"
						disabled={!ready}
						aria-label="Open {tab.title?.trim() || 'Untitled video'}"
						onclick={() => open(tab)}>Open</button
					>
				</li>
			{/each}
		</ul>
		{#if several}
			<button class="btn-ghost btn-sm" onclick={() => run(openAsbplayerModal)}
				>Choose a subtitle track…</button
			>
		{/if}
	{/if}
	<div class="follow">
		<FollowToggle />
		<FollowToggle what="new" />
		{#if connected && $miningMode !== 'asbplayer'}
			<p class="note">These take over once a browser video is open.</p>
		{/if}
	</div>
</div>

<style>
	.browser {
		display: grid;
		justify-items: start;
		gap: 0.5rem;
		width: 21rem;
		font-size: 0.875rem;
	}
	p,
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.state {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-weight: 600;
	}
	.status-dot {
		background: var(--status-warn);
	}
	.status-dot.on {
		background: var(--status-ok);
	}
	.note {
		font-size: 0.8rem;
		color: var(--quiet);
	}
	.bad {
		color: var(--danger);
		overflow-wrap: anywhere;
	}
	.browser > .btn-ghost {
		margin-left: -0.55rem;
	}
	ul {
		display: grid;
		gap: 0.1rem;
		width: 100%;
		max-height: 16rem;
		overflow-y: auto;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.3rem 0;
	}
	.about {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.follow {
		display: grid;
		justify-items: start;
		gap: 0.55rem;
		width: 100%;
		margin-top: 0.15rem;
		padding-top: 0.75rem;
		border-top: 1px solid var(--hairline);
	}
</style>
