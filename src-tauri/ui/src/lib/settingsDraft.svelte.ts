import { untrack } from 'svelte';
import { fromStore, type Writable } from 'svelte/store';
import { dirtyGuard } from './dirtyGuard.svelte';

function canonical(value: unknown): string {
	return JSON.stringify(value, (_, v) =>
		v && typeof v === 'object' && !Array.isArray(v)
			? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
			: v
	);
}

export function settingsDraft<T>(options: {
	open: Writable<boolean>;
	initial: T;
	load?: () => T | undefined | Promise<T | undefined>;
	close?: () => void;
	compared?: (value: T) => unknown;
}) {
	const { open, load, compared = (v: T) => v } = options;
	let value = $state($state.snapshot(options.initial) as T);
	let saved = $state($state.snapshot(options.initial) as T);
	const savedKey = $derived(canonical(compared(saved)));
	const dirty = $derived(canonical(compared(value)) !== savedKey);
	const guard = dirtyGuard(() => dirty, options.close ?? (() => open.set(false)));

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
		const isOpen = fromStore(open);
		$effect(() => {
			if (isOpen.current) untrack(() => void reload());
		});
	}

	return {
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

export type SettingsDraft<T> = ReturnType<typeof settingsDraft<T>>;
