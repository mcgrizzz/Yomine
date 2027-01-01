import { get, writable } from 'svelte/store';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import * as ipc from '$lib/ipc';
import { playerBusy } from './mining';
import { lastError, overlay, showNotice } from './ui';

export interface UpdateState {
	current: string;
	latest: string;
	url: string;
	installable: boolean;
}

export const updateInfo = writable<UpdateState | null>(null);

const RELEASES_PAGE = 'https://github.com/mcgrizzz/Yomine/releases/latest';

let pending: Update | null = null;

export type UpdateCheckResult = 'update-found' | 'up-to-date' | 'unavailable';

export async function checkForUpdate(): Promise<UpdateCheckResult> {
	try {
		const update = await check();
		if (update) {
			pending = update;
			updateInfo.set({
				current: update.currentVersion,
				latest: `v${update.version}`,
				url: RELEASES_PAGE,
				installable: true
			});
			showNotice(`Yomine v${update.version} is available`);
			return 'update-found';
		}
		return 'up-to-date';
	} catch {}
	try {
		const u = await ipc.checkForUpdate();
		if (u) {
			updateInfo.set({ ...u, installable: false });
			showNotice(`Yomine ${u.latest} is available`);
			return 'update-found';
		}
		return 'up-to-date';
	} catch {
		return 'unavailable';
	}
}

export async function installUpdate(): Promise<void> {
	if (!pending) return;
	if (get(playerBusy)) return showNotice('Wait for mining to finish, or stop it, first');
	try {
		let total = 0;
		let done = 0;
		overlay.set('Downloading update…');
		await pending.downloadAndInstall((e) => {
			if (e.event === 'Started') {
				total = e.data.contentLength ?? 0;
			} else if (e.event === 'Progress') {
				done += e.data.chunkLength;
				overlay.set(
					total > 0
						? `Downloading update… ${Math.round((done / total) * 100)}%`
						: 'Downloading update…'
				);
			} else if (e.event === 'Finished') {
				overlay.set('Installing update…');
			}
		});
		await relaunch();
	} catch (err) {
		overlay.set(null);
		lastError.set({ title: 'Update failed', message: String(err), detail: null });
	}
}
