import { derived, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { settings } from './settings';
import { lastError } from './ui';

export const setupStatus = writable<ipc.SetupStatus | null>(null);

export async function refreshSetupStatus(): Promise<void> {
	try {
		setupStatus.set(await ipc.getSetupStatus());
	} catch (err) {
		lastError.set({
			title: 'Setup status',
			message: 'Could not check setup status',
			detail: String(err)
		});
	}
}

export const showSetupBanner = derived([setupStatus, settings], ([$status, $settings]) => {
	if (!$settings) return false;
	if (Object.keys($settings.anki_model_mappings).length === 0) return true;
	return $status ? !$status.has_frequency_dict : false;
});
