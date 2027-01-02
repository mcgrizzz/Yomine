import { writable } from 'svelte/store';

const EDGE = 8;
const GAP = 6;

// The Appearance scale is a zoom on the root: rects and window sizes are in screen
// pixels, but a fixed panel's own position and size are in zoomed ones.
const rootZoom = () => Number(getComputedStyle(document.documentElement).zoom) || 1;

export interface Placement {
	left: number;
	width: number;
	maxHeight: number;
	top?: number;
	bottom?: number;
}

/** Where a `position: fixed` panel of `size` goes: under `anchor`, or over it when it doesn't
 * fit below and there is more room above. */
export function place(
	anchor: DOMRect,
	size: { width: number; height: number },
	align: 'left' | 'right' = 'left'
): Placement {
	const zoom = rootZoom();
	const viewWidth = window.innerWidth / zoom;
	const viewHeight = window.innerHeight / zoom;
	const above = anchor.top / zoom;
	const below = viewHeight - anchor.bottom / zoom;

	const width = Math.min(size.width, viewWidth - 2 * EDGE);
	const start = align === 'left' ? anchor.left / zoom : anchor.right / zoom - width;
	const left = Math.max(EDGE, Math.min(start, viewWidth - width - EDGE));

	const flip = below < size.height + GAP + EDGE && above > below;
	return {
		left,
		width,
		maxHeight: (flip ? above : below) - GAP - EDGE,
		...(flip ? { bottom: viewHeight - above + GAP } : { top: viewHeight - below + GAP })
	};
}

const MARGIN = 14;

export const keptClear = writable<HTMLElement[]>([]);

export function keepClear(bar: HTMLElement) {
	keptClear.update((bars) => [...bars, bar]);
	const observer = new ResizeObserver(() => keptClear.update((bars) => [...bars]));
	observer.observe(bar);
	observer.observe(bar.parentElement!);
	return {
		destroy() {
			observer.disconnect();
			keptClear.update((bars) => bars.filter((b) => b !== bar));
		}
	};
}

export function bottomAbove(
	bars: HTMLElement[],
	{ width, height }: { width: number; height: number }
): number {
	const zoom = rootZoom();
	const fromBottom = (y: number) => (window.innerHeight - y) / zoom;
	const spans = bars
		.map((bar) => bar.getBoundingClientRect())
		.filter((rect) => rect.left / zoom < MARGIN + width)
		.map((rect) => ({ low: fromBottom(rect.bottom), high: fromBottom(rect.top) }))
		.sort((a, b) => a.low - b.low);
	let bottom = MARGIN;
	for (const { low, high } of spans)
		if (low < bottom + height + MARGIN && high + MARGIN > bottom) bottom = high + MARGIN;
	return bottom;
}
