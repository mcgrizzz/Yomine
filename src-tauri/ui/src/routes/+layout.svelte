<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { get } from 'svelte/store';
	import { listen } from '@tauri-apps/api/event';
	import { dismissTop } from '$lib/dismiss';
	import * as ipc from '$lib/ipc';
	import type { SettingsData, UserTheme } from '$lib/ipc';
	import { settings, userThemes, zoomPreview } from '$lib/stores';
	import { applyTheme, resolveTheme, type Theme } from '$lib/themes';

	let { children } = $props();

	onMount(() => {
		void ipc.getUserThemes().then((t) => userThemes.set(t));
		const unlisteners = [
			listen<SettingsData>('settings-changed', (e) => settings.set(e.payload)),
			listen<UserTheme[]>('user-themes-changed', (e) => userThemes.set(e.payload)),
			listen<Theme | null>('theme-preview', (e) =>
				applyTheme(e.payload ?? resolveTheme(get(settings), get(userThemes)))
			)
		];
		return () => unlisteners.forEach((p) => p.then((un) => un()));
	});

	$effect(() => {
		const s = $settings;
		if ($userThemes !== null) applyTheme(resolveTheme(s, $userThemes));
		document.body.classList.toggle('font-serif', s?.use_serif_font ?? false);
	});

	$effect(() => {
		const scale = $zoomPreview ?? $settings?.font_scale ?? 1;
		document.documentElement.style.setProperty('zoom', String(scale));
	});
</script>

<svelte:window onkeydown={dismissTop} />

{@render children()}
