const layers: (() => void)[] = [];

/** Makes Escape call `close` while this layer is the newest one open. Returns how to remove it. */
export function onEscape(close: () => void): () => void {
	const layer = () => close();
	layers.push(layer);
	return () => {
		layers.splice(layers.indexOf(layer), 1);
	};
}

export const hasOpenLayer = (): boolean => layers.length > 0;

export function dismissTop(
	e: Pick<KeyboardEvent, 'key' | 'isComposing' | 'keyCode' | 'defaultPrevented'>
): void {
	// WebKit ends an IME composition before the keydown that cancelled it, so `isComposing`
	// is already false there. That key still has code 229.
	if (e.key !== 'Escape' || e.isComposing || e.keyCode === 229 || e.defaultPrevented) return;
	layers.at(-1)?.();
}
