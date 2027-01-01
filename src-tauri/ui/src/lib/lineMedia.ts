import { getLineMedia, prepareMedia, type TimeStampDto } from './ipc';

type Kind = 'frame' | 'audio';

export interface Line {
	video: string;
	cue: TimeStampDto | null;
}

const cut = { frame: new Map<string, string | null>(), audio: new Map<string, string | null>() };
const cutting = new Map<string, Promise<string | null>>();

const lineKey = (video: string, cue: TimeStampDto) => `${video}:${cue.start_secs}:${cue.end_secs}`;

export const cachedLineMedia = (
	kind: Kind,
	video: string,
	cue: TimeStampDto
): string | null | undefined => cut[kind].get(lineKey(video, cue));

export function lineMedia(kind: Kind, video: string, cue: TimeStampDto): Promise<string | null> {
	const cached = cachedLineMedia(kind, video, cue);
	if (cached !== undefined) return Promise.resolve(cached);
	const key = lineKey(video, cue);
	const id = `${kind}:${key}`;
	let started = cutting.get(id);
	if (!started) {
		const kept = cut[kind];
		started = getLineMedia(cue, kind, video)
			.then((media) => {
				kept.set(key, media);
				return media;
			})
			.catch(() => null)
			.finally(() => cutting.get(id) === started && cutting.delete(id));
		cutting.set(id, started);
	}
	return started;
}

/** Gets a line ready to show and play. Only the last one asked for is kept ready. */
export const prepareLine = (video: string, cue: TimeStampDto): Promise<void> =>
	prepareMedia([cue], video).catch(() => {});

let prefetches = 0;

export async function prefetchLineFrames(lines: Line[]): Promise<void> {
	const run = ++prefetches;
	for (const { video, cue } of lines) {
		if (run !== prefetches) return;
		if (cue) await lineMedia('frame', video, cue);
	}
}

export function forgetLineMedia(): void {
	prefetches++;
	cut.frame = new Map();
	cut.audio = new Map();
	cutting.clear();
}
