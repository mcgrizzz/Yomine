<script lang="ts">
	import { getAsbplayerMedia, type BoundMedia } from '$lib/ipc';
	import {
		asbContext,
		loadFromAsbplayer,
		miningMode,
		openActiveTab,
		openSettings,
		playerStatus,
		settings
	} from '$lib/stores';
	import FollowToggle from './FollowToggle.svelte';
	import Icon from './Icon.svelte';

	let { onclose }: { onclose: () => void } = $props();

	let tabs = $state<BoundMedia[] | null>(null);
	let problem = $state<string | null>(null);
	const connected = $derived($playerStatus.ws_clients > 0);
	let looking = $state(false);
	let refreshes = $state(0);
	let opening = $state<string | null>(null);

	const playing = $derived(JSON.stringify([connected, $asbContext]));
	$effect(() => {
		void [playing, refreshes];
		if (!connected) return void (tabs = null);
		let current = true;
		looking = true;
		getAsbplayerMedia()
			.then(
				(found) => current && ((tabs = found), (problem = null)),
				(err) => current && ((tabs = []), (problem = String(err)))
			)
			.finally(() => current && (looking = false));
		return () => (current = false);
	});

	const nameOf = (tab: BoundMedia) => tab.title?.trim() || 'Untitled video';

	async function open(tab: BoundMedia, load: () => Promise<boolean>) {
		if (opening) return;
		opening = tab.id;
		const opened = await load();
		opening = null;
		if (opened) onclose();
		else refreshes++;
	}
	function openTab(tab: BoundMedia) {
		const onlyActive = tab.active && tabs?.filter((t) => t.active).length === 1;
		void open(tab, () => (onlyActive ? openActiveTab() : loadFromAsbplayer(tab, null)));
	}
	const openTracks = (tab: BoundMedia, tracks: number[] | null) =>
		void open(tab, () => loadFromAsbplayer(tab, tracks));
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
		{#if connected}
			<button
				class="btn-icon btn-sm refresh"
				class:looking
				title="Refresh the list"
				aria-label="Refresh the list"
				onclick={() => refreshes++}><Icon name="refresh" size={13} /></button
			>
		{/if}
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
				{@const tracks = tab.loaded_subtitles}
				{@const ready = tracks.length > 0}
				<li>
					{#if tab.favicon_url}
						<img src={tab.favicon_url} alt="" />
					{:else}
						<Icon name="browser" size={16} />
					{/if}
					<span class="about">
						<span class="name" title={tab.title}>{nameOf(tab)}</span>
						<span class="note"
							>{tab.active ? 'Active tab' : 'Background tab'}{ready
								? ''
								: ' · no subtitles loaded in asbplayer'}</span
						>
					</span>
					<button
						class="btn-secondary btn-sm"
						disabled={!ready}
						title={tracks.length > 1 ? 'Opens all its subtitle tracks' : tracks[0]?.file_name}
						aria-label="Open {nameOf(tab)}"
						onclick={() => openTab(tab)}>{opening === tab.id ? 'Opening…' : 'Open'}</button
					>
					{#if tracks.length > 1}
						<details ontoggle={(e) => e.currentTarget.scrollIntoView({ block: 'nearest' })}>
							<summary class="note">{tracks.length} subtitle tracks</summary>
							{#each tracks as track (track.track_number)}
								<button class="pop-item" onclick={() => openTracks(tab, [track.track_number])}
									>{track.file_name || `Track ${track.track_number}`}</button
								>
							{/each}
							<button class="pop-item" onclick={() => openTracks(tab, null)}>All tracks</button>
						</details>
					{/if}
				</li>
			{/each}
		</ul>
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
		width: 100%;
		min-height: 1.75rem;
		font-weight: 600;
	}
	.refresh {
		margin-left: auto;
	}
	.looking > :global(svg) {
		animation: turn 1.6s linear infinite;
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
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
	}
	li {
		display: grid;
		grid-template-columns: 16px minmax(0, 1fr) auto;
		align-items: center;
		column-gap: 0.6rem;
		padding: 0.3rem 0;
	}
	img {
		width: 16px;
		height: 16px;
	}
	.about {
		display: grid;
	}
	.name {
		display: -webkit-box;
		overflow: hidden;
		overflow-wrap: anywhere;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
	}
	details {
		grid-column: 2 / -1;
	}
	summary {
		width: fit-content;
		cursor: pointer;
	}
	summary:hover {
		color: var(--text);
	}
	.pop-item {
		font-size: 0.8rem;
		white-space: normal;
		overflow-wrap: anywhere;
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
