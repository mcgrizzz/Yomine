import type { Media } from './ipc';
import { posterOf } from './stores';

export function posterFor(work: () => Media['work'] | null) {
	const wanted = $derived(JSON.stringify(work()));
	const poster = $state<{ image: string | null }>({ image: null });
	$effect(() => {
		poster.image = null;
		const from: Media['work'] | null = JSON.parse(wanted);
		if (!from) return;
		let current = true;
		void posterOf(from).then((image) => current && (poster.image = image));
		return () => (current = false);
	});
	return poster;
}
