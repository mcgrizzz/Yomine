import { untrack } from 'svelte';
import { fromStore } from 'svelte/store';
import { dirtyGuard } from './dirtyGuard.svelte';
import { settingsPage, type SettingsPage } from './stores/modals';

const shown = fromStore(settingsPage);

function canonical(value: unknown): string {
	return JSON.stringify(value, (_, v) =>
		v && typeof v === 'object' && !Array.isArray(v)
			? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
			: v
	);
}

export function settingsDraft<T>(options: {
	page: SettingsPage;
	initial: T;
	load?: () => T | undefined | Promise<T | undefined>;
	compared?: (value: T) => unknown;
}) {
	const { page, load, compared = (v: T) => v } = options;
	let value = $state($state.snapshot(options.initial) as T);
	let saved = $state($state.snapshot(options.initial) as T);
	const savedKey = $derived(canonical(compared(saved)));
	const dirty = $derived(canonical(compared(value)) !== savedKey);
	const open = $derived(shown.current === page);
	const close = () => settingsPage.update((now) => (now === page ? null : now));
	const guard = dirtyGuard(() => dirty, close);

	function reset(next: T) {
		value = $state.snapshot(next) as T;
		saved = $state.snapshot(next) as T;
		guard.disarm();
	}

	async function reload() {
		const next = await load?.();
		if (next !== undefined) reset(next);
	}

	if (load) {
		$effect(() => {
			if (open) untrack(() => void reload());
		});
	}

	return {
		get open() {
			return open;
		},
		close,
		get value() {
			return value;
		},
		set value(next: T) {
			value = $state.snapshot(next) as T;
		},
		get saved() {
			return saved;
		},
		get dirty() {
			return dirty;
		},
		get armed() {
			return guard.armed;
		},
		disarm: guard.disarm,
		request: guard.request,
		reset,
		reload,
		revert: () => (value = $state.snapshot(saved) as T),
		commit: () => (saved = $state.snapshot(value) as T)
	};
}

export type SettingsForm = Pick<
	ReturnType<typeof settingsDraft<unknown>>,
	'open' | 'dirty' | 'armed' | 'disarm' | 'request' | 'revert'
>;
