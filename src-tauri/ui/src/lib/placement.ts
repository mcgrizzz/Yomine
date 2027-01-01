const EDGE = 8;
const GAP = 6;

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
	// The Appearance scale is a zoom on the root: rects and window sizes are in screen
	// pixels, but a fixed panel's own position and size are in zoomed ones.
	const zoom = Number(getComputedStyle(document.documentElement).zoom) || 1;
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
