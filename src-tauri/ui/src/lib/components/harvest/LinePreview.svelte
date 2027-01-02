<script lang="ts">
	import type { TimeStampDto } from '$lib/ipc';
	import { cachedLineMedia, lineMedia, prepareLine } from '$lib/lineMedia';
	import Icon from '$lib/components/shared/Icon.svelte';

	let { video, cue }: { video: string; cue: TimeStampDto | null } = $props();

	let frame = $state<string | null | undefined>();
	let enlarged = $state(false);
	let audio = $state<HTMLAudioElement | null>(null);
	let noAudio = $state(false);

	// The parent rebuilds its row on every pick; only another line needs other media.
	const line = $derived(JSON.stringify([video, cue]));

	$effect.pre(() => {
		const [video, at] = JSON.parse(line) as [string, TimeStampDto | null];
		let current = true;
		frame = at ? cachedLineMedia('frame', video, at) : null;
		enlarged = false;
		noAudio = at !== null && cachedLineMedia('audio', video, at) === null;
		const wait = setTimeout(async () => {
			if (!at) return;
			await prepareLine(video, at);
			if (!current) return;
			const image = await lineMedia('frame', video, at);
			if (current) frame = image;
		}, 150);
		return () => {
			current = false;
			clearTimeout(wait);
			stop();
		};
	});

	function stop() {
		audio?.pause();
		audio = null;
	}

	async function play() {
		if (audio) return stop();
		if (!cue) return;
		const asked = line;
		const clip = await lineMedia('audio', video, cue);
		if (asked !== line) return;
		noAudio = clip === null;
		if (!clip) return;
		stop();
		const player = new Audio(clip);
		player.onended = () => audio === player && stop();
		audio = player;
		player.play().catch(() => {
			if (audio !== player) return;
			stop();
			noAudio = true;
		});
	}
</script>

<div class="preview" class:enlarged>
	{#if frame}
		<button
			class="frame"
			title={enlarged ? 'Shrink the picture' : 'Enlarge the picture'}
			onclick={() => (enlarged = !enlarged)}
			><img src={frame} alt="The video at this line" /></button
		>
	{:else}
		<div class="frame empty">
			{frame === undefined ? 'Loading the picture…' : 'No picture here'}
		</div>
	{/if}
	<button class="btn-secondary" disabled={!cue || noAudio} onclick={() => void play()}
		>{#if noAudio}No audio here{:else if audio}<Icon name="stop" size={13} />Stop{:else}<Icon
				name="play"
				size={13}
			/>Play line{/if}</button
	>
</div>

<style>
	.preview {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 0.6rem;
	}
	.frame {
		display: grid;
		width: 15rem;
		aspect-ratio: 16 / 9;
		overflow: hidden;
		padding: 0;
		place-items: center;
		background: var(--bg-deep);
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	button.frame {
		cursor: zoom-in;
	}
	.enlarged .frame {
		width: 100%;
		cursor: zoom-out;
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}
	.empty {
		font-size: 0.8rem;
		color: var(--text-muted);
	}
</style>
