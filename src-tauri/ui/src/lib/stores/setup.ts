import { derived, writable } from 'svelte/store';
import * as ipc from '$lib/ipc';
import { settings } from './settings';
import { reportError } from './ui';

export const setupStatus = writable<ipc.SetupStatus | null>(null);

export async function refreshSetupStatus(): Promise<void> {
	try {
		setupStatus.set(await ipc.getSetupStatus());
	} catch (err) {
		reportError('Setup status', 'Could not check setup status', err);
	}
}

export const showSetupBanner = derived([setupStatus, settings], ([$status, $settings]) => {
	if (!$settings) return false;
	if (Object.keys($settings.anki_model_mappings).length === 0) return true;
	return $status ? !$status.has_frequency_dict : false;
});
