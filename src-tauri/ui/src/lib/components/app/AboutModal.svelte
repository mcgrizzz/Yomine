<script lang="ts">
	import { untrack } from 'svelte';
	import { getVersion } from '@tauri-apps/api/app';
	import Modal from '$lib/components/shared/Modal.svelte';
	import ConfirmButton from '$lib/components/shared/ConfirmButton.svelte';
	import {
		aboutModalOpen,
		checkForUpdate,
		installUpdate,
		openExternal,
		playerBusy,
		updateInfo,
		type UpdateCheckResult
	} from '$lib/stores';

	const REPO = 'https://github.com/mcgrizzz/Yomine';

	let version = $state('…');
	let checking = $state(false);
	let checkResult = $state<UpdateCheckResult | null>(null);

	$effect(() => {
		if ($aboutModalOpen)
			untrack(() => {
				checkResult = null;
				void getVersion().then((v) => (version = v));
			});
	});

	async function runCheck() {
		checking = true;
		checkResult = await checkForUpdate();
		checking = false;
	}

	function openLink(event: MouseEvent) {
		event.preventDefault();
		void openExternal((event.currentTarget as HTMLAnchorElement).href);
	}

	function close() {
		aboutModalOpen.set(false);
	}
</script>

<Modal open={$aboutModalOpen} title="About Yomine" width="min(440px, 92%)" flush onclose={close}>
	<div class="body">
		<section class="intro" aria-label="Application information">
			<div class="identity">
				<p class="name">Yomine</p>
				<div class="version">
					<span>v{version}</span>
					{#if __BUILD_COMMIT__}
						<span aria-hidden="true">·</span>
						<a
							class="commit"
							href={`${REPO}/commit/${__BUILD_COMMIT__}`}
							title={`View commit ${__BUILD_COMMIT__} on GitHub`}
							onclick={openLink}>{__BUILD_COMMIT__.slice(0, 7)}</a
						>
					{/if}
				</div>
			</div>
			<p class="tagline">Japanese vocabulary mining — 読み + mine.</p>
			<nav class="links" aria-label="Yomine links">
				<a href={REPO} onclick={openLink}>GitHub</a>
				<a href={`${REPO}/releases`} onclick={openLink}>Releases</a>
				<a href={`${REPO}/issues`} onclick={openLink}>Report an issue</a>
			</nav>
		</section>

		<div class="update-row">
			<div class="update-copy">
				<h3>Updates</h3>
				<div role="status">
					{#if $updateInfo}
						<p class="update-found">{$updateInfo.latest} is available</p>
						{#if $updateInfo.installable && $playerBusy}
							<p class="wait">Wait for mining to finish, or stop it, first.</p>
						{/if}
					{:else if checkResult === 'up-to-date'}
						<p class="up-to-date">You're on the latest version</p>
					{:else if checkResult === 'unavailable'}
						<p class="unavailable">Couldn't reach GitHub — try again later</p>
					{/if}
				</div>
			</div>
			{#if $updateInfo}
				{@const u = $updateInfo}
				{#if u.installable}
					<ConfirmButton
						class="btn-primary"
						armedClass="btn-primary"
						disabled={$playerBusy}
						confirm="Restart & install now?"
						title="Yomine restarts to finish installing; the loaded file and any queued mining are lost."
						onconfirm={installUpdate}>Download &amp; install</ConfirmButton
					>
				{:else}
					<button class="btn-secondary" onclick={() => openExternal(u.url)}
						>Open release page</button
					>
				{/if}
			{:else}
				<button class="btn-secondary" disabled={checking} onclick={runCheck}>
					{checking ? 'Checking…' : 'Check for updates'}
				</button>
			{/if}
		</div>

		<footer class="credits">
			<p>
				Kana matching includes adapted
				<a href="https://www.edrdg.org/edrdg/licence.html" onclick={openLink}>JMdict</a>
				data (EDRDG / James William Breen) and
				<a href="https://jitendex.org/pages/legal.html" onclick={openLink}>Jitendex</a>
				data (Stephen Kraus and contributors), under
				<a href="https://creativecommons.org/licenses/by-sa/4.0/" onclick={openLink}>CC BY-SA 4.0</a
				>.
			</p>
			<div class="tmdb">
				<svg viewBox="0 0 273.42 35.52" role="img" aria-label="TMDB">
					<linearGradient id="tmdb-fill">
						<stop offset="0" stop-color="#90cea1" />
						<stop offset="0.56" stop-color="#3cbec9" />
						<stop offset="1" stop-color="#00b3e5" />
					</linearGradient>
					<path
						fill="url(#tmdb-fill)"
						d="M191.85,35.37h63.9A17.67,17.67,0,0,0,273.42,17.7h0A17.67,17.67,0,0,0,255.75,0h-63.9A17.67,17.67,0,0,0,174.18,17.7h0A17.67,17.67,0,0,0,191.85,35.37ZM10.1,35.42h7.8V6.92H28V0H0v6.9H10.1Zm28.1,0H46V8.25h.1L55.05,35.4h6L70.3,8.25h.1V35.4h7.8V0H66.45l-8.2,23.1h-.1L50,0H38.2ZM89.14.12h11.7a33.56,33.56,0,0,1,8.08,1,18.52,18.52,0,0,1,6.67,3.08,15.09,15.09,0,0,1,4.53,5.52,18.5,18.5,0,0,1,1.67,8.25,16.91,16.91,0,0,1-1.62,7.58,16.3,16.3,0,0,1-4.38,5.5,19.24,19.24,0,0,1-6.35,3.37,24.53,24.53,0,0,1-7.55,1.15H89.14Zm7.8,28.2h4a21.66,21.66,0,0,0,5-.55A10.58,10.58,0,0,0,110,26a8.73,8.73,0,0,0,2.68-3.35,11.9,11.9,0,0,0,1-5.08,9.87,9.87,0,0,0-1-4.52,9.17,9.17,0,0,0-2.63-3.18A11.61,11.61,0,0,0,106.22,8a17.06,17.06,0,0,0-4.68-.63h-4.6ZM133.09.12h13.2a32.87,32.87,0,0,1,4.63.33,12.66,12.66,0,0,1,4.17,1.3,7.94,7.94,0,0,1,3,2.72,8.34,8.34,0,0,1,1.15,4.65,7.48,7.48,0,0,1-1.67,5,9.13,9.13,0,0,1-4.43,2.82V17a10.28,10.28,0,0,1,3.18,1,8.51,8.51,0,0,1,2.45,1.85,7.79,7.79,0,0,1,1.57,2.62,9.16,9.16,0,0,1,.55,3.2,8.52,8.52,0,0,1-1.2,4.68,9.32,9.32,0,0,1-3.1,3A13.38,13.38,0,0,1,152.32,35a22.5,22.5,0,0,1-4.73.5h-14.5Zm7.8,14.15h5.65a7.65,7.65,0,0,0,1.78-.2,4.78,4.78,0,0,0,1.57-.65,3.43,3.43,0,0,0,1.13-1.2,3.63,3.63,0,0,0,.42-1.8A3.3,3.3,0,0,0,151,8.6a3.42,3.42,0,0,0-1.23-1.13A6.07,6.07,0,0,0,148,6.9a9.9,9.9,0,0,0-1.85-.18h-5.3Zm0,14.65h7a8.27,8.27,0,0,0,1.83-.2,4.67,4.67,0,0,0,1.67-.7,3.93,3.93,0,0,0,1.23-1.3,3.8,3.8,0,0,0,.47-1.95,3.16,3.16,0,0,0-.62-2,4,4,0,0,0-1.58-1.18,8.23,8.23,0,0,0-2-.55,15.12,15.12,0,0,0-2.05-.15h-5.9Z"
					/>
				</svg>
				<p>
					Show details and posters come from
					<a href="https://www.themoviedb.org" onclick={openLink}>TMDB</a>. This product uses the
					TMDB API but is not endorsed or certified by TMDB.
				</p>
			</div>
		</footer>
	</div>
</Modal>

<style>
	.body {
		display: flex;
		flex-direction: column;
		gap: 1.1rem;
		padding: 1.25rem;
	}
	p {
		margin: 0;
	}
	a {
		color: var(--link);
		text-underline-offset: 0.2em;
		text-decoration-thickness: 1px;
	}
	a:hover {
		color: var(--accent-text);
	}
	.identity {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem 1rem;
	}
	.name {
		font-size: 1.6rem;
		font-weight: 700;
		line-height: 1.2;
	}
	.version {
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
		font-size: 0.8rem;
		color: var(--text-muted);
		white-space: nowrap;
	}
	.commit {
		font-family: monospace;
		font-size: 0.75rem;
	}
	.tagline {
		margin-top: 0.6rem;
		font-size: 0.85rem;
		line-height: 1.5;
		color: var(--text-muted);
	}
	.links {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		margin-top: 1rem;
		font-size: 0.8rem;
	}
	.update-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.75rem;
		padding-top: 1rem;
		border-top: 1px solid var(--border);
	}
	.update-copy {
		flex: 1 1 9rem;
		min-width: 0;
	}
	.update-copy h3 {
		margin: 0;
		font-size: 0.85rem;
		font-weight: 600;
	}
	.update-copy p {
		margin-top: 0.3rem;
		font-size: 0.78rem;
		line-height: 1.5;
		overflow-wrap: anywhere;
	}
	.update-found,
	.up-to-date {
		color: var(--success);
	}
	.wait {
		color: var(--warning);
	}
	.unavailable {
		color: var(--text-muted);
	}
	.credits {
		padding-top: 1rem;
		border-top: 1px solid var(--border);
		font-size: 0.75rem;
		line-height: 1.6;
		color: var(--text-muted);
	}
	.credits a {
		color: inherit;
	}
	.credits a:hover {
		color: var(--text);
	}
	.tmdb {
		margin-top: 0.9rem;
	}
	.tmdb svg {
		display: block;
		height: 0.7rem;
		margin-bottom: 0.35rem;
	}
</style>
