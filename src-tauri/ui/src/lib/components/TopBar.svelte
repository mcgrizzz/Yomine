<script lang="ts">
	import { tick, type Snippet } from 'svelte';
	import { relaunch } from '@tauri-apps/plugin-process';
	import {
		openExternal,
		settings,
		ankiStatus,
		asbContext,
		playerStatus,
		languageToolsStatus,
		updateInfo,
		fileResult,
		toggleDarkMode,
		toggleSerifFont,
		openAndProcessFile,
		openFolder,
		openRecentFile,
		openBrowseModal,
		recentFiles,
		openSettings,
		openIgnoreModal,
		openTextFiltersModal,
		openAsbplayerModal,
		openFrequencyModal,
		openPosModal,
		openSetupModal,
		openProfilesModal,
		profilesModalOpen,
		lastError,
		openAutoModal,
		openPoolModal,
		openAnalyzerModal,
		openAboutModal,
		openBatchHistory,
		lastBatch,
		openDataFolder,
		refreshTerms,
		setAsbplayerFollowNewMedia,
		setAsbplayerFollowActiveTab,
		launchMpvVideo,
		locateMpvAndRetry,
		mpvLocatePrompt,
		yomitanReachable,
		miningMode,
		switchMode,
		playerBusy,
		localVideo,
		currentQueue,
		queuedCount
	} from '$lib/stores';
	import { listProfiles, switchProfile, type Profile } from '$lib/ipc';
	import { filename, modeLabel, recentKey } from '$lib/recents';
	import { mediaTitle } from '$lib/media';
	import Icon from './Icon.svelte';
	import Segmented from './Segmented.svelte';

	type MenuName = 'file' | 'mining' | 'help' | 'profile' | 'asb' | 'mpv';
	let openMenu = $state<MenuName | null>(null);
	let recentsOpen = $state(false);
	$effect(() => {
		if (openMenu !== 'file') recentsOpen = false;
	});

	let profiles = $state<Profile[]>([]);
	const activeProfile = $derived(profiles.find((p) => p.active)?.display_name ?? '');
	let switchArmed = $state<string | null>(null);
	let switching = $state(false);
	$effect(() => {
		if (openMenu !== 'profile') switchArmed = null;
	});
	$effect(() => {
		if (!$profilesModalOpen) void listProfiles().then((list) => (profiles = list.profiles));
	});

	async function pickProfile(event: MouseEvent, profile: Profile) {
		if (profile.active) return void (openMenu = null);
		event.stopPropagation();
		if (switchArmed !== profile.slug) return void (switchArmed = profile.slug);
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
	const isDark = $derived($settings?.dark_mode ?? true);
	const isSerif = $derived($settings?.use_serif_font ?? false);

	function toggleMenu(menu: MenuName, event: MouseEvent) {
		event.stopPropagation();
		openMenu = openMenu === menu ? null : menu;
		// A click from Enter or Space has no mouse detail; the keyboard moves into the menu.
		if (openMenu && event.detail === 0) void focusFirst(event.currentTarget as HTMLElement);
	}

	async function focusFirst(trigger: HTMLElement) {
		await tick();
		const panel = trigger.closest('.menu')?.querySelector<HTMLElement>(':scope > .menu-panel');
		if (panel) items(panel)[0]?.focus();
	}

	function openWithArrow(menu: MenuName, event: KeyboardEvent) {
		if (event.key !== 'ArrowDown') return;
		event.preventDefault();
		openMenu = menu;
		void focusFirst(event.currentTarget as HTMLElement);
	}

	function items(panel: HTMLElement) {
		return [...panel.querySelectorAll<HTMLElement>('button, input')].filter(
			(el) => !(el as HTMLButtonElement).disabled && el.closest('.menu-panel') === panel
		);
	}

	async function menuKeys(event: KeyboardEvent) {
		const panel = event.currentTarget as HTMLElement;
		const submenu = panel.classList.contains('submenu');
		const list = items(panel);
		const at = list.indexOf(document.activeElement as HTMLElement);
		const move = (to: number) => list[(to + list.length) % list.length]?.focus();
		const target = event.target as HTMLElement;
		if (submenu) event.stopPropagation();
		switch (event.key) {
			case 'ArrowDown':
				move(at + 1);
				break;
			case 'ArrowUp':
				move(at < 0 ? -1 : at - 1);
				break;
			case 'Home':
				move(0);
				break;
			case 'End':
				move(-1);
				break;
			case 'ArrowRight':
				if (!target.classList.contains('submenu-row')) return;
				recentsOpen = true;
				await tick();
				if (target.nextElementSibling instanceof HTMLElement)
					items(target.nextElementSibling)[0]?.focus();
				break;
			case 'ArrowLeft':
			case 'Escape':
				if (submenu) {
					recentsOpen = false;
					(panel.previousElementSibling as HTMLElement | null)?.focus();
				} else if (event.key === 'Escape') {
					openMenu = null;
					panel.closest('.menu')?.querySelector<HTMLElement>(':scope > button')?.focus();
				} else return;
				break;
			default:
				return;
		}
		event.preventDefault();
	}

	function run(action: () => void) {
		action();
		openMenu = null;
	}

	type StatusKind = 'ok' | 'warn' | 'error' | 'busy' | 'off';

	const STATUS: Record<StatusKind, { glyph: string; color: string }> = {
		ok: { glyph: '●', color: 'var(--status-ok)' },
		warn: { glyph: '▲', color: 'var(--status-warn)' },
		error: { glyph: '✕', color: 'var(--status-error)' },
		busy: { glyph: '◐', color: 'var(--status-busy)' },
		off: { glyph: '○', color: 'var(--status-off)' }
	};

	const asbplayer = $derived.by((): { kind: StatusKind; tip: string } => {
		const s = $playerStatus;
		if (s.server_state === 'running' && s.ws_clients > 0) {
			if ($asbContext.loaded_from_asbplayer && !$asbContext.loaded_is_active)
				return {
					kind: 'warn',
					tip: 'asbplayer mode — the loaded video is in a background tab; switch to it before mining (cards get no audio or screenshot until then)'
				};
			const unboundSubs =
				!$asbContext.loaded_from_asbplayer &&
				($fileResult?.source_file.file_type === 'SRT' ||
					$fileResult?.source_file.file_type === 'SSA');
			return {
				kind: 'ok',
				tip: unboundSubs
					? 'asbplayer mode — mining captures from the active tab (subtitles not bound to a video)'
					: 'asbplayer mode — seeking and card media capture while mining'
			};
		}
		if (s.server_state === 'running')
			return { kind: 'warn', tip: 'WebSocket server running - waiting for asbplayer' };
		if (s.server_state === 'error')
			return { kind: 'error', tip: `WebSocket server error: ${s.server_error ?? ''}` };
		if (s.server_state === 'starting') return { kind: 'busy', tip: 'WebSocket server starting...' };
		return { kind: 'off', tip: 'WebSocket server stopped' };
	});

	const asbPolled = $derived(
		($settings?.asbplayer_follow_new_media ?? false) ||
			($settings?.asbplayer_follow_active_tab ?? true) ||
			$asbContext.loaded_from_asbplayer
	);

	const mpv: { kind: StatusKind; tip: string } = $derived(
		$playerStatus.mpv_connected
			? { kind: 'ok', tip: 'mpv is open — timestamps seek in it' }
			: $localVideo
				? { kind: 'off', tip: 'Open the video in mpv, with the loaded subtitles' }
				: { kind: 'off', tip: 'Open a video to watch it in mpv' }
	);

	const modeTip = $derived(
		$playerBusy
			? 'Wait for mining to finish before switching'
			: $miningMode === 'local'
				? $localVideo
					? 'Local: audio and screenshots are cut from the paired video'
					: 'Local: pair a video with the loaded file to add audio and screenshots'
				: 'asbplayer: audio and screenshots are recorded in the browser'
	);

	const ankiTip = $derived(
		$ankiStatus.fetching
			? 'Syncing with Anki...'
			: $ankiStatus.connected
				? 'Connected to Anki'
				: 'Not Connected to Anki'
	);
</script>

<svelte:window
	onclick={() => (openMenu = null)}
	onkeydown={(e) => e.key === 'Escape' && (openMenu = null)}
/>

{#snippet dropdown(name: MenuName, label: string, items: Snippet, marked = false)}
	<div class="menu" class:open={openMenu === name}>
		<button
			class="btn-ghost btn-sm"
			aria-expanded={openMenu === name}
			onclick={(e) => toggleMenu(name, e)}
			onkeydown={(e) => openWithArrow(name, e)}>{label}</button
		>
		{#if openMenu === name}
			<!-- svelte-ignore a11y_no_static_element_interactions -- keys move between its items. -->
			<div class="menu-panel pop-surface" class:marked onkeydown={menuKeys}>{@render items()}</div>
		{/if}
	</div>
{/snippet}

{#snippet fileItems()}
	<button class="pop-item" onclick={() => run(openAndProcessFile)} disabled={toolsError}
		>Open File…</button
	>
	<button class="pop-item" onclick={() => run(openFolder)} disabled={toolsError}
		>Open Folder…</button
	>
	<!-- svelte-ignore a11y_no_static_element_interactions -- hover-expand is a
	     mouse affordance; the row button below also toggles on click. -->
	<div
		class="submenu-wrap"
		onmouseenter={() => (recentsOpen = true)}
		onmouseleave={() => (recentsOpen = false)}
	>
		<button
			class="pop-item"
			disabled={$recentFiles.length === 0}
			onclick={(e) => {
				e.stopPropagation();
				recentsOpen = !recentsOpen;
			}}
		>
			Open Recent <Icon name="right" size={12} />
		</button>
		{#if recentsOpen && $recentFiles.length > 0}
			<div class="menu-panel pop-surface submenu" onkeydown={menuKeys}>
				{#each $recentFiles.slice(0, 10) as entry (recentKey(entry))}
					<button
						class="pop-item submenu-item"
						title={entry.file_path}
						disabled={toolsError}
						onclick={() => run(() => openRecentFile(entry))}
						>{entry.media
							? mediaTitle(entry.media)
							: entry.title.trim() || filename(entry.file_path)}{#if entry.mode}<span
								class="submenu-mode">{modeLabel(entry.mode)}</span
							>{/if}</button
					>
				{/each}
				<div class="pop-sep"></div>
				<button class="pop-item" onclick={() => run(openBrowseModal)}>Browse Files…</button>
			</div>
		{/if}
	</div>
	<button
		class="pop-item"
		onclick={() => run(openAsbplayerModal)}
		disabled={toolsError || $playerStatus.ws_clients === 0}
		title={$playerStatus.ws_clients === 0 ? 'asbplayer is not connected' : undefined}
		>Load from asbplayer…</button
	>
	<div class="pop-sep"></div>
	<button class="pop-item" onclick={() => run(openDataFolder)}>Open Data Folder</button>
{/snippet}

{#snippet miningItems()}
	<button class="pop-item" onclick={() => run(openFrequencyModal)}>Frequency Dictionaries…</button>
	<button class="pop-item" onclick={() => run(openIgnoreModal)} disabled={!toolsReady}
		>Ignore List…</button
	>
	<button class="pop-item" onclick={() => run(openPosModal)}>Part of Speech Filters…</button>
	<button class="pop-item" onclick={() => run(openTextFiltersModal)}>Text Filters…</button>
	<div class="pop-sep"></div>
	<button class="pop-item" onclick={() => run(openAutoModal)}
		><span class="mark" aria-hidden="true">✦</span>Auto Mode…</button
	>
	<button class="pop-item" onclick={() => run(openPoolModal)} disabled={!toolsReady}
		>Pool Mining…</button
	>
	<button class="pop-item" onclick={() => run(openBatchHistory)} disabled={!$lastBatch}
		>Batch History…</button
	>
	<div class="pop-sep"></div>
	<button class="pop-item" onclick={() => run(openAnalyzerModal)} disabled={!toolsReady}
		>Frequency Analyzer…</button
	>
{/snippet}

{#snippet helpItems()}
	<button class="pop-item" onclick={() => run(openSetupModal)}>Setup Checklist…</button>
	<button class="pop-item" onclick={() => run(openAboutModal)}>About Yomine…</button>
{/snippet}

{#snippet dot(kind: StatusKind)}
	<span class="dot" style:--status={STATUS[kind].color} aria-hidden="true"
		>{STATUS[kind].glyph}</span
	>
{/snippet}

<header class="topbar">
	<span class="brand">Yomine</span>

	<button
		class="btn-icon btn-sm"
		title={isDark ? 'Switch to light mode' : 'Switch to dark mode'}
		onclick={toggleDarkMode}
	>
		<Icon name={isDark ? 'moon' : 'sun'} />
	</button>
	<button
		class="btn-icon btn-sm"
		title={isSerif ? 'Switch to Sans' : 'Switch to Serif'}
		onclick={toggleSerifFont}>字</button
	>

	<span class="sep"></span>

	{@render dropdown('file', 'File', fileItems)}

	{@render dropdown('mining', 'Mining', miningItems, true)}

	<button class="btn-ghost btn-sm" onclick={() => openSettings()}>Settings</button>

	{@render dropdown('help', 'Help', helpItems)}

	{#if $fileResult}
		<button
			class="btn-icon btn-sm"
			title="Reapply ignorelist and Anki filters (F5 / Ctrl+R)"
			disabled={!toolsReady}
			onclick={refreshTerms}><Icon name="refresh" /></button
		>
	{/if}

	<span class="spacer"></span>

	<div class="menu" class:open={openMenu === 'profile'}>
		<button
			class="btn-ghost btn-sm profile-trigger"
			title={`Profile: ${activeProfile}. Switch or manage profiles.`}
			aria-expanded={openMenu === 'profile'}
			onclick={(e) => toggleMenu('profile', e)}
			onkeydown={(e) => openWithArrow('profile', e)}
		>
			<small>Profile</small>
			<span class="profile-name">{activeProfile}</span>
			<Icon name="down" size={12} />
		</button>
		{#if openMenu === 'profile'}
			<!-- svelte-ignore a11y_no_static_element_interactions -- keys move between its items. -->
			<div class="menu-panel pop-surface marked right" onkeydown={menuKeys}>
				{#each profiles as profile (profile.slug)}
					<button
						class="pop-item"
						disabled={switching}
						title={profile.active
							? 'The active profile'
							: 'Yomine restarts to switch profiles; the loaded file and any queued mining are lost.'}
						onclick={(e) => pickProfile(e, profile)}
					>
						{#if profile.active}<span class="mark"><Icon name="check" size={13} /></span>{/if}
						<span class="profile-label">{profile.display_name}</span>
						{#if switchArmed === profile.slug}<span class="hint"
								>{$queuedCount > 0
									? `Click to restart, losing ${$queuedCount} selected`
									: 'Click to restart'}</span
							>{/if}
					</button>
				{/each}
				<div class="pop-sep"></div>
				<button class="pop-item" onclick={() => run(openProfilesModal)}>Manage Profiles…</button>
			</div>
		{/if}
	</div>

	{#if $updateInfo}
		{@const u = $updateInfo}
		<button
			class="badge-soft update"
			title={u.installable
				? `Yomine ${u.latest} is available (you have v${u.current}) — click to install it from About`
				: `Yomine ${u.latest} is available (you have v${u.current}) — open the release page`}
			onclick={() => (u.installable ? openAboutModal() : openExternal(u.url))}
		>
			<Icon name="up" size={12} />{u.latest} available
		</button>
	{/if}

	<div class="status">
		<span title={modeTip}>
			<Segmented
				label="Card media from"
				options={[
					{ value: 'local', label: 'Local' },
					{
						value: 'asbplayer',
						label: 'asbplayer',
						disabled: $currentQueue !== null,
						title: $currentQueue
							? 'A queue of local videos is open. Close it (click the n/N count) to use asbplayer.'
							: undefined
					}
				]}
				value={$miningMode}
				disabled={$playerBusy}
				onchange={switchMode}
			/>
		</span>
		{#if $miningMode === 'asbplayer'}
			<div class="menu" class:open={openMenu === 'asb'}>
				<button
					class="btn-ghost btn-sm status-trigger"
					class:active-mode={$playerStatus.mode === 'asbplayer' && $playerStatus.ws_clients > 0}
					title={asbplayer.tip}
					aria-expanded={openMenu === 'asb'}
					onclick={(e) => toggleMenu('asb', e)}
					onkeydown={(e) => openWithArrow('asb', e)}
				>
					<small>asbplayer</small>
					{@render dot(asbplayer.kind)}
				</button>
				{#if openMenu === 'asb'}
					<div
						class="menu-panel pop-surface right"
						role="menu"
						tabindex="-1"
						onclick={(e) => e.stopPropagation()}
						onkeydown={menuKeys}
					>
						{#if $playerStatus.ws_clients > 0 && asbPolled}
							<span class="menu-note">
								{$asbContext.active_title
									? `Active tab: ${$asbContext.active_title}${$asbContext.active_has_subtitles ? '' : ' — no subtitles'}`
									: 'No active tab in asbplayer'}
							</span>
							{#if $asbContext.loaded_from_asbplayer && !$asbContext.loaded_is_active}
								<span class="menu-note warn"
									>Loaded video is in a background tab — switch to it before mining (screenshots
									capture the visible tab)</span
								>
							{/if}
						{/if}
						<button
							class="pop-item"
							onclick={() => run(openAsbplayerModal)}
							disabled={toolsError || $playerStatus.ws_clients === 0}>Load from asbplayer…</button
						>
						<label
							class="pop-item check"
							title="Automatically load new videos asbplayer picks up (e.g. the next episode)."
						>
							<input
								type="checkbox"
								checked={$settings?.asbplayer_follow_new_media ?? false}
								onchange={(e) => setAsbplayerFollowNewMedia(e.currentTarget.checked)}
							/>
							Follow new videos
						</label>
						<label
							class="pop-item check"
							title="Switch to the active tab's video (with subtitles) when it isn't the loaded one. Recommended: keeps mined screenshots correct — asbplayer captures the visible tab."
						>
							<input
								type="checkbox"
								checked={$settings?.asbplayer_follow_active_tab ?? true}
								onchange={(e) => setAsbplayerFollowActiveTab(e.currentTarget.checked)}
							/>
							Follow active tab <em>(recommended)</em>
						</label>
					</div>
				{/if}
			</div>
		{:else}
			<div class="menu" class:open={openMenu === 'mpv'}>
				<button
					class="btn-ghost btn-sm status-trigger"
					class:active-mode={$playerStatus.mpv_connected}
					class:idle={!$playerStatus.mpv_connected && !$localVideo}
					title={mpv.tip}
					aria-disabled={$playerStatus.mpv_connected || !$localVideo}
					onclick={async (e) => {
						e.stopPropagation();
						if ($playerStatus.mpv_connected || !$localVideo) return;
						await launchMpvVideo();
						openMenu = $mpvLocatePrompt ? 'mpv' : null;
					}}
				>
					<small>mpv</small>
					{@render dot(mpv.kind)}
				</button>
				{#if openMenu === 'mpv' && $mpvLocatePrompt}
					<div
						class="menu-panel pop-surface right"
						role="menu"
						tabindex="-1"
						onclick={(e) => e.stopPropagation()}
						onkeydown={(e) => e.key === 'Escape' && (openMenu = null)}
					>
						<span class="menu-note warn">mpv wasn't found (tried “{$settings?.mpv_path}”)</span>
						<button
							class="pop-item"
							onclick={async () => {
								if (await locateMpvAndRetry()) openMenu = null;
							}}>Locate mpv…</button
						>
					</div>
				{/if}
			</div>
		{/if}
		<span class="indicator" title={ankiTip}>
			<small>Anki</small>
			{#if $ankiStatus.fetching}
				<span class="spinner" aria-label="Syncing with Anki"></span>
			{:else}
				{@render dot($ankiStatus.connected ? 'ok' : 'error')}
			{/if}
		</span>
		<span
			class="indicator"
			title={$yomitanReachable
				? 'Yomitan API connected — one-click mining available'
				: 'Yomitan API not detected — one-click mining disabled'}
		>
			<small>Yomitan</small>
			{@render dot($yomitanReachable ? 'ok' : 'off')}
		</span>
	</div>
</header>

<style>
	.topbar {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.35rem 1rem;
		background: var(--bg-panel);
		border-bottom: 1px solid var(--border);
	}
	.brand {
		font-weight: 700;
		font-size: 1.05rem;
		margin-right: 0.4rem;
	}
	.sep {
		width: 1px;
		align-self: stretch;
		margin: 0.2rem 0.25rem;
		background: var(--border);
	}
	.menu {
		position: relative;
	}
	.menu-panel {
		position: absolute;
		top: 100%;
		left: 0;
		z-index: var(--z-menu);
		margin-top: 0.3rem;
		min-width: 10rem;
		display: flex;
		flex-direction: column;
	}
	.menu-panel button:disabled {
		color: var(--text-muted);
		opacity: 1;
		cursor: default;
	}
	.marked button {
		position: relative;
		padding-left: 1.7rem;
	}
	.mark {
		position: absolute;
		left: 0.5rem;
		font-size: 0.8rem;
		color: var(--accent-text);
	}
	.profile-label {
		max-width: 18rem;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.hint {
		margin-left: auto;
		padding-left: 1rem;
		font-size: 0.75rem;
		color: var(--accent-text);
	}
	.profile-trigger {
		display: inline-flex;
		max-width: 14rem;
		margin-right: 0.4rem;
	}
	.profile-trigger small {
		font-size: 0.7rem;
		color: var(--quiet);
	}
	.profile-name {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.submenu-wrap {
		position: relative;
		display: flex;
		flex-direction: column;
	}
	.menu-panel.submenu {
		top: -0.3rem;
		left: 100%;
		margin-top: 0;
		max-height: 60vh;
		overflow-y: auto;
	}
	.submenu-item {
		display: block;
		max-width: 320px;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.submenu-mode {
		margin-left: 0.5rem;
		font-size: 0.7rem;
		color: var(--text-muted);
	}
	.spacer {
		flex: 1;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.indicator {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
	}
	.menu-note {
		padding: 0.25rem 0.6rem;
		font-size: 0.8rem;
		color: var(--text-muted);
		max-width: 320px;
		overflow-wrap: anywhere;
	}
	.menu-note.warn {
		color: var(--warning);
	}
	.status-trigger.active-mode {
		background: color-mix(in srgb, var(--accent) 13%, transparent);
	}
	.status-trigger.active-mode small {
		color: var(--accent-text);
	}
	.status-trigger[aria-disabled='true'] {
		cursor: default;
	}
	.status-trigger.idle {
		opacity: 0.55;
	}
	.status-trigger.idle:hover {
		background: transparent;
	}
	.menu-panel.right {
		left: auto;
		right: 0;
	}
	.indicator small {
		font-size: 0.7rem;
		color: var(--text-muted);
	}
	.dot {
		color: color-mix(in srgb, var(--status) 65%, var(--text));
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
	.check {
		cursor: pointer;
	}
	.update {
		--tone: var(--success);
		margin-right: 0.4rem;
	}
	.pop-item > :global(svg:last-child) {
		margin-left: auto;
	}
</style>
