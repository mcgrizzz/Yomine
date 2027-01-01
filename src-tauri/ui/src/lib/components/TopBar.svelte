<script lang="ts">
	import { relaunch } from '@tauri-apps/plugin-process';
	import {
		activeView,
		ankiStatus,
		asbContext,
		autoReview,
		browserPanelAsked,
		closeFile,
		fileResult,
		groups,
		harvestStage,
		harvestUnmined,
		languageToolsStatus,
		lastError,
		library,
		mediaMatch,
		miningMode,
		openAboutModal,
		openAnalyzerModal,
		openAndProcessFile,
		openBrowserPanel,
		openDataFolder,
		openedGroup,
		openedItem,
		openExternal,
		openFolder,
		openProfilesModal,
		openSettings,
		openSetupModal,
		playerBusy,
		playerStatus,
		poolChosen,
		poolEntries,
		poolFeed,
		poolRun,
		poolRunning,
		poolUntouched,
		profilesModalOpen,
		queuedCount,
		shownView,
		updateInfo,
		yomitanReachable
	} from '$lib/stores';
	import { listProfiles, switchProfile, type Profile } from '$lib/ipc';
	import { mediaTitle } from '$lib/media';
	import { plural } from '$lib/plural';
	import BrowserPanel from './BrowserPanel.svelte';
	import ConfirmButton from './ConfirmButton.svelte';
	import Icon, { type IconName } from './Icon.svelte';
	import Popover from './Popover.svelte';
	import ThemeMenu from './ThemeMenu.svelte';

	const ROOM_FOR_WORDS = 1088;
	let width = $state(0);
	const narrow = $derived(width < ROOM_FOR_WORDS);

	let profiles = $state<Profile[]>([]);
	const activeProfile = $derived(profiles.find((p) => p.active)?.display_name ?? '');
	let switching = $state(false);
	const unsaved = $derived($queuedCount + $harvestUnmined);
	$effect(() => {
		if (!$profilesModalOpen) void listProfiles().then((list) => (profiles = list.profiles));
	});

	async function restartInto(profile: Profile) {
		switching = true;
		try {
			if ((await switchProfile(profile.slug)).requires_relaunch) await relaunch();
		} catch (err) {
			lastError.set({ title: 'Profiles', message: String(err), detail: null });
		} finally {
			switching = false;
		}
	}

	const toolsReady = $derived($languageToolsStatus === 'ready');
	const toolsError = $derived(typeof $languageToolsStatus === 'object');

	const fileTitle = $derived(
		$mediaMatch && $mediaMatch.matched_by !== 'suggested'
			? mediaTitle($mediaMatch)
			: ($fileResult?.source_file.title ?? '')
	);

	const fileIcon = $derived.by((): IconName => {
		const type = $fileResult?.source_file.file_type;
		if (type === 'EPUB' || type === 'TXT') return 'book';
		return $miningMode === 'asbplayer' ? 'browser' : 'file';
	});

	const insideLibrary = $derived(
		$shownView === 'library' &&
			($library.items.some((i) => i.key === $openedItem) ||
				$groups.some((g) => g.id === $openedGroup))
	);
	function showLibrary() {
		openedItem.set(null);
		openedGroup.set(null);
		activeView.set('library');
	}

	const harvest = $derived.by(() => {
		switch ($harvestStage) {
			case 'idle':
				return null;
			case 'read': {
				const read = $poolEntries.filter((e) => e.status !== 'waiting').length;
				return `Reading ${read}/${$poolEntries.length}`;
			}
			case 'review':
				return `Review ${$poolChosen.length}`;
			case 'mine':
				return `Mining ${$poolFeed.length}/${$poolRun?.picks.length ?? 0}`;
			case 'done':
				return $poolUntouched.length > 0 ? `${$poolUntouched.length} not mined` : 'Done';
		}
	});

	let browserMenu = $state<Popover | null>(null);
	$effect(() => {
		if (!$browserPanelAsked) return;
		browserPanelAsked.set(false);
		void browserMenu?.openFocused();
	});

	type StatusKind = 'ok' | 'warn' | 'error' | 'busy' | 'off';

	const STATUS: Record<StatusKind, { glyph: string; color: string }> = {
		ok: { glyph: '●', color: 'var(--status-ok)' },
		warn: { glyph: '▲', color: 'var(--status-warn)' },
		error: { glyph: '✕', color: 'var(--status-error)' },
		busy: { glyph: '◐', color: 'var(--status-busy)' },
		off: { glyph: '○', color: 'var(--status-off)' }
	};

	const asbplayer = $derived.by((): { kind: StatusKind; tip: string; background?: true } => {
		const s = $playerStatus;
		if (s.server_state === 'running' && s.ws_clients > 0) {
			if ($asbContext.loaded_from_asbplayer && !$asbContext.loaded_is_active)
				return {
					kind: 'warn',
					background: true,
					tip: 'The loaded video is in a background tab. Switch to it before mining, or its cards get no audio or screenshot.'
				};
			return { kind: 'ok', tip: 'asbplayer is connected' };
		}
		if (s.server_state === 'running')
			return { kind: 'warn', tip: 'Waiting for asbplayer to connect' };
		if (s.server_state === 'error')
			return { kind: 'error', tip: `WebSocket server error: ${s.server_error ?? ''}` };
		if (s.server_state === 'starting') return { kind: 'busy', tip: 'WebSocket server starting...' };
		return { kind: 'off', tip: 'WebSocket server stopped' };
	});

	const ankiTip = $derived(
		$ankiStatus.fetching
			? 'Syncing with Anki…'
			: $ankiStatus.connected
				? 'Anki is connected'
				: "Anki isn't connected"
	);
</script>

{#snippet dot(kind: StatusKind)}
	<span class="dot" style:color={STATUS[kind].color} aria-hidden="true">{STATUS[kind].glyph}</span>
{/snippet}

<header class="topbar" class:narrow bind:clientWidth={width}>
	<span class="brand">Yomine</span>
	<nav aria-label="Views">
		<button
			class="tab"
			aria-current={$shownView === 'library' ? 'page' : undefined}
			title={insideLibrary ? 'Back to the whole Library' : undefined}
			onclick={showLibrary}
			>{#if insideLibrary}<Icon name="left" size={14} />{/if}Library</button
		>
		<button
			class="tab"
			aria-current={$shownView === 'history' ? 'page' : undefined}
			onclick={() => activeView.set('history')}>History</button
		>
		{#if $fileResult || (harvest && $shownView !== 'harvest')}
			<span class="nav-sep" aria-hidden="true"></span>
		{/if}
		{#if $fileResult}
			<span class="file" class:on={$shownView === 'file'}>
				<button
					class="name"
					aria-current={$shownView === 'file' ? 'page' : undefined}
					title={fileTitle}
					onclick={() => activeView.set('file')}
					><Icon name={fileIcon} size={14} />{#if $autoReview}<span
							class="spark"
							title="Auto mode's picks are waiting for you">✦</span
						>{/if}<span class="truncate">{fileTitle}</span></button
				>
				{#if $queuedCount > 0}
					<ConfirmButton
						class="close"
						armedClass="close sure"
						aria-label="Close {fileTitle}"
						title="Close open file"
						disabled={$playerBusy && !$poolRunning}
						confirm="Lose {plural($queuedCount, 'selected term')}?"
						onconfirm={() => void closeFile()}><Icon name="x" size={13} /></ConfirmButton
					>
				{:else}
					<button
						class="close"
						aria-label="Close {fileTitle}"
						title="Close open file"
						disabled={$playerBusy && !$poolRunning}
						onclick={() => void closeFile()}><Icon name="x" size={13} /></button
					>
				{/if}
			</span>
		{/if}
		{#if harvest && $shownView !== 'harvest'}
			<button class="tab harvest" onclick={() => activeView.set('harvest')}
				><span class="status-dot"></span><span class="wide">Harvest:</span> {harvest}</button
			>
		{/if}
	</nav>

	<span class="spacer"></span>

	{#if $updateInfo}
		{@const u = $updateInfo}
		<button
			class="badge-soft update"
			title={u.installable
				? `Yomine ${u.latest} is available (you have v${u.current}). Click to install it from About.`
				: `Yomine ${u.latest} is available (you have v${u.current}). Click to open its release page.`}
			onclick={() => (u.installable ? openAboutModal() : openExternal(u.url))}
		>
			<Icon name="up" size={12} />{u.latest}
		</button>
	{/if}

	<Popover label="File" menu>
		{#snippet children(close)}
			{@const run = (action: () => unknown) => (close(), void action())}
			<button class="pop-item" onclick={() => run(openAndProcessFile)} disabled={toolsError}
				>Open file…</button
			>
			<button class="pop-item" onclick={() => run(openFolder)}
				>Open a folder without saving it…</button
			>
			<button
				class="pop-item"
				onclick={() => run(openBrowserPanel)}
				disabled={toolsError || $playerStatus.ws_clients === 0}
				title={$playerStatus.ws_clients === 0 ? 'asbplayer is not connected' : undefined}
				>Open from asbplayer…</button
			>
			<div class="pop-sep"></div>
			<button class="pop-item" onclick={() => run(openAnalyzerModal)} disabled={!toolsReady}
				>Frequency Analyzer…</button
			>
			<button class="pop-item" onclick={() => run(openDataFolder)}>Open data folder</button>
		{/snippet}
	</Popover>
	<button class="btn-ghost" onclick={() => openSettings()}>Settings</button>

	<div class="status">
		<span class="indicator" title={ankiTip}>
			<span>A<span class="wide">nki</span></span>
			{#if $ankiStatus.fetching}
				<span class="spinner" aria-label="Syncing with Anki"></span>
			{:else}
				{@render dot($ankiStatus.connected ? 'ok' : 'error')}
			{/if}
		</span>
		<span
			class="indicator"
			title={$yomitanReachable
				? 'Yomitan is connected'
				: "Yomitan's API isn't connected, so cards can't be mined"}
		>
			<span>Y<span class="wide">omitan</span></span>
			{@render dot($yomitanReachable ? 'ok' : 'off')}
		</span>
		<Popover
			label="asbplayer"
			title={asbplayer.tip}
			kind="btn-ghost btn-sm"
			bind:this={browserMenu}
		>
			{#snippet trigger()}
				<span>asb<span class="wide">player</span></span>
				{@render dot(asbplayer.kind)}
				<Icon name="down" size={13} />
			{/snippet}
			{#snippet children(close)}
				{#if asbplayer.background}<p class="warn">{asbplayer.tip}</p>{/if}
				<BrowserPanel onclose={close} />
			{/snippet}
		</Popover>
	</div>

	<Popover label="Help" title="Help" kind="btn-icon" menu>
		{#snippet trigger()}<Icon name="help" size={16} />{/snippet}
		{#snippet children(close)}
			<button class="pop-item" onclick={() => (close(), openSetupModal())}>Setup checklist…</button>
			<button class="pop-item" onclick={() => (close(), openAboutModal())}>About Yomine…</button>
		{/snippet}
	</Popover>
	<ThemeMenu />

	<Popover
		label="Profile: {activeProfile}"
		title="Profile: {activeProfile}. Switch or manage profiles."
		menu
	>
		{#snippet trigger()}
			<Icon name="person" />
			<span class="profile-kind">Profile</span>
			<span class="profile-name truncate">{activeProfile}</span>
			<Icon name="down" size={13} />
		{/snippet}
		{#snippet children(close)}
			{#each profiles as profile (profile.slug)}
				{#if profile.active}
					<button class="pop-item" title="The active profile" onclick={close}>
						<span class="pop-mark"><Icon name="check" size={14} /></span>
						<span class="profile-label truncate">{profile.display_name}</span>
					</button>
				{:else}
					<ConfirmButton
						class="pop-item"
						armedClass="pop-item btn-danger"
						disabled={switching || $playerBusy}
						title={$playerBusy
							? 'Wait for mining to finish, or stop it, first'
							: 'Yomine restarts to switch profiles; the loaded file and any queued mining are lost.'}
						confirm={unsaved > 0 ? `Restart, losing ${unsaved} unmined?` : 'Restart Yomine?'}
						onconfirm={() => void restartInto(profile)}
					>
						<span class="pop-mark"></span>
						<span class="profile-label truncate">{profile.display_name}</span>
					</ConfirmButton>
				{/if}
			{/each}
			<div class="pop-sep"></div>
			<button class="pop-item" onclick={() => (close(), openProfilesModal())}
				><span class="pop-mark"></span>Manage profiles…</button
			>
		{/snippet}
	</Popover>
</header>

<style>
	.topbar {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		padding: 0.3rem 0.75rem;
		white-space: nowrap;
		background: var(--bg-panel);
		border-bottom: 1px solid var(--hairline);
	}
	.brand {
		margin-right: 0.5rem;
		font-weight: 700;
		font-size: 1.05rem;
	}
	nav {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		min-width: 0;
	}
	.tab {
		display: inline-flex;
		flex-shrink: 0;
		align-items: center;
		gap: 0.25rem;
		min-height: 2rem;
		padding: 0.25rem 0.75rem;
		font-size: 0.875rem;
		color: var(--quiet);
		background: none;
		border: none;
		border-radius: var(--radius-soft);
	}
	.tab:hover:not(:disabled) {
		color: var(--text);
		background: var(--hover);
	}
	.tab[aria-current] {
		font-weight: 600;
		color: var(--text);
		background: var(--hover);
	}
	.nav-sep {
		flex-shrink: 0;
		width: 1px;
		height: 1.1rem;
		margin: 0 0.4rem;
		background: var(--border);
	}
	.file {
		display: inline-flex;
		align-items: center;
		min-width: 5rem;
		font-size: 0.8rem;
		color: var(--quiet);
		background: var(--bg-deep);
		border: 1px solid var(--hairline);
		border-radius: var(--radius-pill);
		transition:
			background-color 0.12s,
			border-color 0.12s;
	}
	.file:hover {
		color: var(--text);
		border-color: var(--border);
	}
	.file.on {
		color: var(--text);
		background: color-mix(in srgb, var(--accent) 10%, var(--bg-deep));
		border-color: color-mix(in srgb, var(--accent) 60%, transparent);
	}
	.file .name {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
		max-width: 22rem;
		padding: 0.2rem 0.1rem 0.2rem 0.65rem;
		color: inherit;
		background: none;
		border: none;
		border-radius: var(--radius-pill);
	}
	.file.on .name > :global(svg) {
		color: var(--accent-text);
	}
	.file :global(.close) {
		display: grid;
		margin-right: 0.2rem;
		padding: 0.25rem;
		color: inherit;
		background: none;
		border: none;
		border-radius: 50%;
		opacity: 0.55;
	}
	.file :global(.close:hover:not(:disabled)),
	.file :global(.close:focus-visible) {
		background: var(--hover);
		opacity: 1;
	}
	.file :global(.close.sure) {
		padding-inline: 0.5rem;
		line-height: 1;
		color: color-mix(in srgb, var(--danger) 70%, var(--text));
		border-radius: var(--radius-pill);
		opacity: 1;
	}
	.spark {
		color: var(--accent-text);
	}
	.tab.harvest {
		gap: 0.4rem;
		padding: 0.1rem 0.65rem;
		color: var(--accent-text);
		background: color-mix(in srgb, var(--accent) 12%, transparent);
		border-radius: var(--radius-pill);
		font-variant-numeric: tabular-nums;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		margin: 0 0.25rem 0 0.75rem;
		font-size: 0.8rem;
		color: var(--quiet);
	}
	.narrow .wide,
	.narrow .profile-kind {
		display: none;
	}
	.warn {
		max-width: 21rem;
		margin: 0 0 0.6rem;
		font-size: 0.8rem;
		color: var(--warning);
	}
	.profile-kind {
		font-size: 0.8rem;
	}
	.profile-label {
		max-width: 18rem;
	}
	.profile-name {
		max-width: 8rem;
	}
	.narrow .profile-name {
		max-width: 6rem;
	}
	.update {
		--tone: var(--success);
	}
	.spacer {
		flex: 1;
	}
	.indicator {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
	}
	.dot {
		display: inline-block;
		width: 1.1em;
		text-align: center;
		font-size: 0.7rem;
		line-height: 1;
	}
	.spinner {
		width: 10px;
		height: 10px;
		border: 2px solid var(--text-muted);
		border-top-color: var(--accent);
		border-radius: 50%;
		animation: spin 0.7s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
