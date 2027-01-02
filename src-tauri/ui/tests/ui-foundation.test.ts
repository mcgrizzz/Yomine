import { get } from 'svelte/store';
import { expect, test, vi } from 'vitest';
import { dismissTop, onEscape } from '../src/lib/dismiss';
import { dismissMessage, reportError, shownMessages, showMessage } from '../src/lib/stores/ui';
import { BUILTIN_THEMES, contrast, statusColor, textOn, type TokenName } from '../src/lib/themes';

test('text on an accent fill is whichever of black and white reads better', () => {
	expect(textOn('#ffd000')).toBe('#000000');
	expect(textOn('#1e3a8a')).toBe('#ffffff');
	expect(contrast('#ffffff', '#000000')).toBeCloseTo(21);
});

test.each(BUILTIN_THEMES)('the status dots of $label can be read on the top bar', ({ colors }) => {
	for (const name of ['ok', 'warn', 'error', 'busy', 'off']) {
		const shown = statusColor(colors[`status-${name}` as TokenName], colors);
		expect(contrast(shown, colors['bg-panel']), name).toBeGreaterThanOrEqual(4.5);
	}
});

const escape = { key: 'Escape', isComposing: false, keyCode: 27, defaultPrevented: false };

test('Escape closes the popover before the modal under it', () => {
	const modal = vi.fn();
	const popover = vi.fn();
	const removeModal = onEscape(modal);
	const removePopover = onEscape(popover);

	dismissTop(escape);
	expect(popover).toHaveBeenCalledOnce();
	expect(modal).not.toHaveBeenCalled();

	removePopover();
	dismissTop(escape);
	expect(modal).toHaveBeenCalledOnce();
	removeModal();
});

test('Escape that cancels Japanese input closes nothing', () => {
	const close = vi.fn();
	const remove = onEscape(close);
	dismissTop({ ...escape, isComposing: true });
	dismissTop({ ...escape, keyCode: 229 });
	expect(close).not.toHaveBeenCalled();
	remove();
});

test('a message is never lost, and open errors never hold up ordinary ones', () => {
	const shown = () => get(shownMessages).map((m) => m.title);
	const info = (title: string) => showMessage({ kind: 'info', title, text: '' });
	for (const title of ['error 1', 'error 2', 'error 3']) reportError(title, '');
	for (const title of ['info 1', 'info 2', 'info 2']) info(title);
	const seen = [];
	while (shown().length > 0) {
		seen.push(shown());
		dismissMessage(get(shownMessages).at(-1)!.id);
	}
	expect(seen).toEqual([
		['error 1', 'error 2', 'info 1'],
		['error 1', 'error 2', 'info 2'],
		['error 1', 'error 2'],
		['error 1', 'error 3'],
		['error 1']
	]);
});
