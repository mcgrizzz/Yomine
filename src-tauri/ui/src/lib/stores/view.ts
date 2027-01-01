import { derived } from 'svelte/store';
import { fileResult } from './file';
import { harvestStage } from './pool';
import { activeView, type View } from './ui';

export const shownView = derived(
	[activeView, fileResult, harvestStage],
	([$view, $file, $stage]): View =>
		($view === 'file' && !$file) || ($view === 'harvest' && $stage === 'idle') ? 'library' : $view
);
